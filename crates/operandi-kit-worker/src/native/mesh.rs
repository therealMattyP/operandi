//! Whole-mesh evaluators of a compiled kit: `op_mesh_evaluate_<name>` for a
//! `[[tool]]`'s `evaluate` and a `[[meshop]]` with `effect = "mesh"`
//! (operandi_kit_v4.h, "Since 4.1"). The packets both ways are the ones a
//! Python kit gets ([`operandi_kit_api::mesh_packet`]).
use super::NativeKit;
use operandi_kit_api::abi::{
    Buffer, Call, EvaluateMesh, Frame, MAJOR, MESH_EVALUATE_REVISION, MINOR, MeshCall, NamedValue,
    Plane, Span, Status, TableHeader, TaggedValue, Text, ValuePayload,
};
use operandi_kit_api::fixture::{EvaluationKind, Reply, Request, Target};
use operandi_kit_api::identity::ItemId;
use operandi_kit_api::interaction::Input;
use operandi_kit_api::mesh_packet::{self, ALIGN};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// How a field's value crosses to C, from its kind in the kit.toml.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValueKind {
    /// `distance`, `angle`, `percent`, `number`.
    Number,
    /// `count`, `choice`.
    Integer,
    /// `check`.
    Bool,
    Text,
    Item,
    Items,
}

/// One declared value of a tool or step.
#[derive(Clone, Debug)]
pub struct Field {
    pub key: String,
    pub kind: ValueKind,
}

#[derive(Default)]
pub(super) struct Evaluators {
    functions: BTreeMap<String, (EvaluateMesh, Vec<Field>)>,
    /// The meshes of tools that are on, by their basis: a tool's mesh comes
    /// once and its values many times.
    inputs: BTreeMap<u64, Aligned>,
    last_call: u64,
    /// The evaluators' revision the kit says it was built for; 0 when it
    /// says none.
    revision: u32,
}

impl Evaluators {
    pub(super) fn built_for(revision: u32) -> Self {
        Self {
            revision,
            ..Self::default()
        }
    }

    /// Whether the kit was built for the evaluators this Operandi has.
    /// While they are experimental their layout may change, and calling
    /// into a kit built for another one would read the wrong bytes.
    fn same_revision(&self) -> Result<(), String> {
        const REBUILD: &str = "Its maker needs to build it again with this Operandi's kit headers.";
        match self.revision {
            MESH_EVALUATE_REVISION => Ok(()),
            0 => Err(format!(
                "This kit's compiled tools don't say which version of the experimental \
                 compiled-tool interface they were built for. {REBUILD}"
            )),
            theirs => Err(format!(
                "This kit's compiled tools were built for version {theirs} of the experimental \
                 compiled-tool interface, and this Operandi has version \
                 {MESH_EVALUATE_REVISION}. {REBUILD}"
            )),
        }
    }
}

/// Bytes that start at a multiple of [`ALIGN`], as a kit reads and writes
/// packets in place.
struct Aligned {
    bytes: Vec<u8>,
    start: usize,
    length: usize,
}

impl Aligned {
    /// `length` zeroed bytes, or `None` when there is no memory for them.
    fn zeroed(length: usize) -> Option<Self> {
        let mut bytes = Vec::new();
        let room = length.checked_add(ALIGN)?;
        bytes.try_reserve_exact(room).ok()?;
        bytes.resize(room, 0);
        let start = bytes.as_ptr().align_offset(ALIGN);
        Some(Self {
            bytes,
            start,
            length,
        })
    }

    /// `bytes` where they are when they are aligned, as allocators give
    /// them; a copy otherwise.
    fn from(bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.as_ptr().align_offset(ALIGN) == 0 {
            let length = bytes.len();
            return Ok(Self {
                bytes,
                start: 0,
                length,
            });
        }
        let mut aligned = Self::zeroed(bytes.len()).ok_or("Out of memory for the mesh")?;
        aligned.as_mut().copy_from_slice(&bytes);
        Ok(aligned)
    }

    fn as_ref(&self) -> &[u8] {
        &self.bytes[self.start..self.start + self.length]
    }

    fn as_mut(&mut self) -> &mut [u8] {
        &mut self.bytes[self.start..self.start + self.length]
    }

    fn into_bytes(mut self) -> Vec<u8> {
        self.bytes.drain(..self.start);
        self.bytes.truncate(self.length);
        self.bytes
    }
}

/// What the evaluator that is running has asked of the host. The worker
/// runs one callback at a time, so there is one.
struct InFlight {
    call: u64,
    result: Option<Aligned>,
    explained: Option<String>,
}

static IN_FLIGHT: Mutex<Option<InFlight>> = Mutex::new(None);

fn in_flight() -> MutexGuard<'static, Option<InFlight>> {
    IN_FLIGHT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `OpHostV4.reserve_result`.
pub(super) unsafe extern "C" fn reserve_result(
    call: Call,
    bytes: u64,
    buffer: *mut Buffer<u8>,
) -> Status {
    let mut flight = in_flight();
    let Some(flight) = flight.as_mut().filter(|flight| flight.call == call.value) else {
        return Status::INVALID_INPUT;
    };
    if bytes == 0 || buffer.is_null() || !buffer.is_aligned() {
        return Status::INVALID_INPUT;
    }
    // The earlier buffer goes first, so asking again needs room for one.
    flight.result = None;
    let Some(mut result) = usize::try_from(bytes).ok().and_then(Aligned::zeroed) else {
        return Status::UNAVAILABLE;
    };
    let data = result.as_mut().as_mut_ptr();
    flight.result = Some(result);
    // SAFETY: the caller gave an aligned, writable place for the answer.
    unsafe {
        buffer.write(Buffer {
            data,
            capacity: bytes,
        });
    }
    Status::OK
}

/// `OpHostV4.explain`.
pub(super) unsafe extern "C" fn explain(call: Call, message: Text) -> Status {
    /// A sentence, not a log.
    const MAX_MESSAGE_BYTES: u64 = 4096;
    let mut flight = in_flight();
    let Some(flight) = flight.as_mut().filter(|flight| flight.call == call.value) else {
        return Status::INVALID_INPUT;
    };
    if message.data.is_null() || message.count == 0 {
        return Status::INVALID_INPUT;
    }
    let count = message.count.min(MAX_MESSAGE_BYTES) as usize;
    // SAFETY: the contract gives `count` readable bytes at `data`.
    let bytes = unsafe { std::slice::from_raw_parts(message.data, count) };
    flight.explained = Some(String::from_utf8_lossy(bytes).into_owned());
    Status::OK
}

/// A call's values as C sees them, with what their pointers point into.
struct Values {
    named: Vec<NamedValue>,
    _texts: Vec<String>,
    _items: Vec<Vec<ItemId>>,
}

fn text_of(text: &str) -> Text {
    Text {
        data: text.as_ptr(),
        count: text.len() as u64,
    }
}

impl Values {
    fn read(fields: &[Field], values: &Value) -> Result<Self, String> {
        let mut texts = Vec::new();
        let mut items = Vec::new();
        let mut named = Vec::with_capacity(fields.len());
        for field in fields {
            let value = &values[&field.key];
            // Nothing set (an item field with nothing picked): the kit's
            // lookup finds no value and takes its own fallback.
            if value.is_null() {
                continue;
            }
            let wrong = || format!("The value {} isn't what its field says", field.key);
            let (tag, payload) = match field.kind {
                ValueKind::Number => (
                    TaggedValue::NUMBER,
                    ValuePayload {
                        number: value.as_f64().ok_or_else(wrong)?,
                    },
                ),
                ValueKind::Integer => (
                    TaggedValue::INTEGER,
                    ValuePayload {
                        integer: value.as_i64().ok_or_else(wrong)?,
                    },
                ),
                ValueKind::Bool => (
                    TaggedValue::BOOL,
                    ValuePayload {
                        boolean: u8::from(value.as_bool().ok_or_else(wrong)?),
                    },
                ),
                ValueKind::Item => (
                    TaggedValue::ITEM,
                    ValuePayload {
                        item: ItemId(value.as_u64().ok_or_else(wrong)?),
                    },
                ),
                ValueKind::Text => {
                    texts.push(value.as_str().ok_or_else(wrong)?.to_owned());
                    // The String's bytes stay where they are when it moves.
                    let text = text_of(texts.last().expect("just pushed"));
                    (TaggedValue::TEXT, ValuePayload { text })
                }
                ValueKind::Items => {
                    let list = value.as_array().ok_or_else(wrong)?;
                    let list: Option<Vec<ItemId>> =
                        list.iter().map(|id| id.as_u64().map(ItemId)).collect();
                    items.push(list.ok_or_else(wrong)?);
                    let list = items.last().expect("just pushed");
                    let items = Span {
                        data: list.as_ptr(),
                        count: list.len() as u64,
                    };
                    (TaggedValue::ITEMS, ValuePayload { items })
                }
            };
            named.push(NamedValue {
                key: text_of(&field.key),
                value: TaggedValue { tag, payload },
            });
        }
        Ok(Self {
            named,
            _texts: texts,
            _items: items,
        })
    }
}

fn triple(value: &Value) -> Option<[f64; 3]> {
    let list = value.as_array().filter(|list| list.len() == 3)?;
    Some([list[0].as_f64()?, list[1].as_f64()?, list[2].as_f64()?])
}

/// The context a tool's call brings (`editor/preview_kit.rs`), as flags and
/// the two fields they stand for.
fn context(tool: Option<&Value>) -> (u32, Frame, Plane) {
    let mut flags = 0;
    let (mut frame, mut plane) = (Frame::default(), Plane::default());
    let Some(tool) = tool else {
        return (flags, frame, plane);
    };
    flags |= MeshCall::TOOL;
    let context = &tool["context"];
    let center = &context["action_center"];
    let axes = |i: usize| triple(&center["axes"][i]);
    if let (Some(position), Some(x), Some(y), Some(z)) =
        (triple(&center["position"]), axes(0), axes(1), axes(2))
    {
        flags |= MeshCall::ACTION_CENTER;
        frame = Frame {
            position,
            axes: [x, y, z],
        };
    }
    let symmetry = &context["symmetry"];
    if let (Some(normal), Some(offset)) = (triple(&symmetry["normal"]), symmetry["offset"].as_f64())
    {
        flags |= MeshCall::SYMMETRY;
        plane = Plane { normal, offset };
    }
    (flags, frame, plane)
}

impl NativeKit {
    /// Finds `op_mesh_evaluate_<name>` for each named evaluator, with the
    /// values its table declares.
    pub fn mesh_callbacks(
        &mut self,
        evaluators: impl IntoIterator<Item = (String, Vec<Field>)>,
    ) -> Result<(), String> {
        let mut functions = BTreeMap::new();
        let mut evaluators = evaluators.into_iter().peekable();
        if evaluators.peek().is_some() {
            self.meshes.same_revision()?;
        }
        for (name, fields) in evaluators {
            let symbol = format!("op_mesh_evaluate_{name}\0");
            // SAFETY: the trusted kit supplies the published ABI for this symbol.
            let function = unsafe { self.library.get::<EvaluateMesh>(symbol.as_bytes()) }
                .map_err(|error| format!("Missing evaluator op_mesh_evaluate_{name}: {error}"))?;
            functions.insert(name, (*function, fields));
        }
        self.meshes.functions = functions;
        Ok(())
    }

    /// Runs an evaluator on the packet `bytes` and gives its result packet.
    pub fn mesh_evaluate(
        &mut self,
        request: Request,
        bytes: Vec<u8>,
    ) -> Result<(Reply, Vec<u8>), String> {
        let Target::Evaluate {
            kind: EvaluationKind::Mesh,
            callback,
        } = &request.target
        else {
            return Err("Unexpected native evaluation callback".into());
        };
        let Input::Evaluate { arguments } = &request.input else {
            return Err("Invalid native evaluation input".into());
        };
        let reply = Reply::Evaluated {
            basis: request.basis,
            values: Vec::new(),
        };
        let tool = arguments.get("tool");
        if let Some(numbers) = tool.and_then(|tool| tool.get("forget")) {
            for number in numbers.as_array().into_iter().flatten() {
                self.meshes.inputs.remove(&number.as_u64().unwrap_or(0));
            }
            return Ok((reply, Vec::new()));
        }
        self.meshes.last_call += 1;
        let number = self.meshes.last_call;
        // A tool's mesh stays for its next values; a step's is used once.
        let kept = tool.and_then(|tool| tool["input"].as_u64());
        let once;
        let input = match kept {
            Some(number) => {
                if !bytes.is_empty() {
                    self.meshes.inputs.insert(number, Aligned::from(bytes)?);
                }
                let input = self.meshes.inputs.get(&number);
                input.ok_or("The tool's mesh never arrived")?.as_ref()
            }
            None => {
                once = Aligned::from(bytes)?;
                once.as_ref()
            }
        };
        let (function, fields) = self
            .meshes
            .functions
            .get(callback)
            .ok_or("Callback was not declared")?;
        let values = Values::read(fields, &arguments["values"])?;
        let (mut flags, action_center, symmetry) = context(tool);
        let seconds = arguments["seconds"].as_f64();
        flags |= if seconds.is_some() { MeshCall::TIME } else { 0 };
        let call = MeshCall {
            header: TableHeader {
                byte_size: size_of::<MeshCall>() as u32,
                api_major: MAJOR,
                api_minor: MINOR,
            },
            call: Call { value: number },
            mesh: Span {
                data: input.as_ptr(),
                count: input.len() as u64,
            },
            values: Span {
                data: values.named.as_ptr(),
                count: values.named.len() as u64,
            },
            flags,
            reserved: 0,
            seconds: seconds.unwrap_or(0.0),
            action_center,
            symmetry,
        };
        let made = run(*function, &self.host, &call, callback)?;
        let packet = match made {
            Some(result) => result.into_bytes(),
            None => mesh_packet::unchanged(input)?,
        };
        Ok((reply, packet))
    }
}

/// Calls the kit's function and gives the memory it filled, if it asked for
/// any.
fn run(
    function: EvaluateMesh,
    host: &operandi_kit_api::abi::HostV4,
    call: &MeshCall,
    name: &str,
) -> Result<Option<Aligned>, String> {
    *in_flight() = Some(InFlight {
        call: call.call.value,
        result: None,
        explained: None,
    });
    // SAFETY: the trusted kit exports the published signature. Both tables
    // and everything they point to live until it returns.
    let status = unsafe { function(host, call) };
    let flight = in_flight().take().expect("set before the call");
    match status {
        Status::OK => Ok(flight.result),
        Status::FAILED => Err(flight
            .explained
            .unwrap_or_else(|| format!("{name} failed without saying why"))),
        other => Err(format!("{name} returned status {}", other.0)),
    }
}
