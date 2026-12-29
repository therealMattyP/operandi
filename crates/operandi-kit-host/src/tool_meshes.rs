//! The meshes a kit's tools and falloffs work on, as its worker has them.
//!
//! While a live tool's or a falloff's values change its mesh doesn't, so the worker gets
//! it once and keeps it until Operandi says it is done with it.
use crate::evaluation::EvaluationPort;
use operandi_core::kit_falloff_weights::WeightsCall;
use operandi_core::kit_tool_events::{EventAnswer, EventCall};
use operandi_core::kit_tools::{Call, Input};
use operandi_kit_api::fixture::EvaluationKind;
use operandi_kit_api::tool_event::{pack, unpack};
use operandi_kit_worker::pages::PageRead;
use serde_json::json;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

pub(crate) struct ToolMeshes {
    port: EvaluationPort,
    sent: Mutex<Vec<Sent>>,
}

/// A mesh the worker has.
struct Sent {
    basis: u64,
    /// Gone once no preview needs it any more.
    input: Weak<Input>,
    /// Its packet's size, which says how long the kit may take.
    size: usize,
    /// Any function of the kit, to say that the mesh can go.
    kind: EvaluationKind,
    callback: String,
}

/// An event's answer after its text.
struct Meshes {
    answer: PageRead,
    start: usize,
}

impl AsRef<[u8]> for Meshes {
    fn as_ref(&self) -> &[u8] {
        &self.answer.as_ref()[self.start..]
    }
}

impl ToolMeshes {
    pub(crate) fn new(port: EvaluationPort) -> Self {
        Self {
            port,
            sent: Mutex::default(),
        }
    }

    fn sent(&self) -> MutexGuard<'_, Vec<Sent>> {
        self.sent.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The packet to send for `input` and its size. Empty when the worker
    /// has it.
    fn packet(&self, input: &Input) -> Result<(Vec<u8>, usize), String> {
        let sent = self.sent();
        if let Some(sent) = sent.iter().find(|sent| sent.basis == input.basis) {
            return Ok((Vec::new(), sent.size));
        }
        drop(sent);
        let packet = input.packet()?;
        let size = packet.len();
        Ok((packet, size))
    }

    /// The worker has `input` now.
    fn arrived(&self, input: &Arc<Input>, size: usize, by: (EvaluationKind, &str)) {
        let mut sent = self.sent();
        if sent.iter().all(|sent| sent.basis != input.basis) {
            sent.push(Sent {
                basis: input.basis,
                input: Arc::downgrade(input),
                size,
                kind: by.0,
                callback: by.1.to_owned(),
            });
        }
    }

    /// Runs the tool's function and waits for its mesh.
    pub(crate) fn run(&self, call: &Call) -> Result<Box<dyn AsRef<[u8]>>, String> {
        const KIND: EvaluationKind = EvaluationKind::Mesh;
        let (packet, size) = self.packet(&call.input)?;
        let arguments = json!({
            "values": call.values,
            "seconds": call.time,
            "tool": { "input": call.input.basis, "context": call.context },
        });
        let made = self
            .port
            .run_mesh(KIND, &call.callback, arguments, packet, size)?;
        self.arrived(&call.input, size, (KIND, &call.callback));
        Ok(Box::new(made))
    }

    /// Runs the falloff's function and waits for its weights' bytes.
    pub(crate) fn run_weights(&self, call: &WeightsCall) -> Result<Vec<u8>, String> {
        const KIND: EvaluationKind = EvaluationKind::Falloff;
        let (packet, size) = self.packet(&call.input)?;
        let arguments = json!({
            "values": call.values,
            "tool": { "input": call.input.basis, "context": call.context },
        });
        let weights = self
            .port
            .run_mesh(KIND, &call.callback, arguments, packet, size)?;
        self.arrived(&call.input, size, (KIND, &call.callback));
        Ok(weights.as_ref().to_vec())
    }

    /// Tells an event tool's function about an event and waits for what it
    /// answers.
    pub(crate) fn run_event(&self, call: &EventCall) -> Result<EventAnswer, String> {
        const KIND: EvaluationKind = EvaluationKind::ToolEvent;
        let (mesh, size) = match &call.input {
            Some(input) => self.packet(input)?,
            None => (Vec::new(), 0),
        };
        let told = json!({
            "values": call.values,
            "seconds": call.time,
            "input": call.input.as_ref().map(|input| input.basis),
            "context": call.context,
            "event": call.event,
            "state": call.last.state,
        });
        let packet = pack(&told.to_string(), &mesh);
        let size = size.max(packet.len());
        let answer = self
            .port
            .run_mesh(KIND, &call.callback, json!({}), packet, size)?;
        if let Some(input) = &call.input {
            self.arrived(input, size, (KIND, &call.callback));
        }
        let (step, meshes) = unpack(answer.as_ref())?;
        let step =
            serde_json::from_str(step).map_err(|e| format!("its answer was refused: {e}"))?;
        let start = answer.as_ref().len() - meshes.len();
        Ok(EventAnswer {
            step,
            bytes: Box::new(Meshes { answer, start }),
        })
    }

    /// Lets the worker drop what no preview needs. Never waits.
    pub(crate) fn release(&self) {
        let mut sent = self.sent();
        let done: Vec<Sent> = sent
            .extract_if(.., |sent| sent.input.strong_count() == 0)
            .collect();
        drop(sent);
        if let Some(any) = done.first() {
            let numbers: Vec<u64> = done.iter().map(|sent| sent.basis).collect();
            self.port.tell(
                any.kind,
                &any.callback,
                json!({ "tool": { "forget": numbers } }),
            );
        }
    }
}
