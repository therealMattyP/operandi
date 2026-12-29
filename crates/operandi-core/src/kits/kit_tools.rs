//! Tools from kits while their kit is on: the table [`Tool::Kit`] points
//! into, and the calls to a kit's `evaluate` function.
//!
//! A [`KitTool`] is a small number, like the other [`Tool`]s: the live
//! tool, undo and presets hold it without knowing kits. It stands for one
//! declaration for as long as Operandi runs, so an undo step can still name
//! a tool whose kit has gone; only a kit that is on has a [`Binding`] that
//! can evaluate it.
//!
//! One evaluation is a [`Call`]: the mesh and what the tool works on
//! ([`Input`]), the values and the context. The binding remembers the last
//! results, so showing one again costs no trip to the kit.
use super::kit_manifest::KitInfo;
use super::kit_tool_decl::{ToolDecl, ToolLayer, ToolStart};
use super::kit_tool_events::{EventCall, EventRunner, Heard};
use super::mesh_packet::{self, Outgoing, Picked, Place, next_basis};
use crate::haul::Row;
use crate::kit_fields::check_value;
use crate::symmetry_support::SymmetrySupport;
use crate::tool_card::{self, ToolCard};
use crate::{ActiveFalloff, Mesh, Result, Scene, Shared, Symmetry, Tool};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, RwLock};

/// Every kit tool's name starts with this (`kit.loom.inset`).
pub const NAMESPACE: &str = "kit.";

/// A tool from a kit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KitTool(u32);

/// What a [`KitTool`] stands for.
#[derive(Debug)]
pub struct Info {
    /// `kit.<kit id>.<tool id>`.
    pub name: String,
    pub kit_id: String,
    pub kit_name: String,
    pub decl: ToolDecl,
    pub(crate) card: ToolCard,
    pub(crate) haul: Option<Row>,
}

/// Every declaration seen since launch. They are never freed: the names go
/// out as `&'static str`, and there are as many as kits were changed.
static KNOWN: RwLock<Vec<&'static Info>> = RwLock::new(Vec::new());

/// A tool whose kit is on, and how to ask the kit.
type Registered = (KitTool, Arc<Binding>);

/// The tools of the kits that are on, in the order kits came on.
static ON: LazyLock<RwLock<Vec<Registered>>> = LazyLock::new(Default::default);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The tool for this declaration, the same one every time.
fn intern(kit: &KitInfo, decl: &ToolDecl) -> KitTool {
    let mut known = KNOWN.write().unwrap_or_else(|e| e.into_inner());
    let same = known
        .iter()
        .position(|i| i.kit_id == kit.id && i.kit_name == kit.name && i.decl == *decl);
    let index = same.unwrap_or(known.len());
    let tool = KitTool(u32::try_from(index).expect("fewer than u32::MAX kit tools"));
    if same.is_none() {
        let name = name(&kit.id, &decl.id);
        known.push(Box::leak(Box::new(Info {
            haul: decl.haul_row(&name),
            name,
            kit_id: kit.id.clone(),
            kit_name: kit.name.clone(),
            card: card_of(tool, decl),
            decl: decl.clone(),
        })));
    }
    tool
}

fn card_of(tool: KitTool, decl: &ToolDecl) -> ToolCard {
    let symmetry = if decl.uses(ToolLayer::Symmetry) {
        SymmetrySupport::Built
    } else {
        SymmetrySupport::Ignores
    };
    tool_card::kit_card(
        Tool::Kit(tool),
        decl.card_modes(),
        decl.card_takes(),
        tool_card::KitLayers {
            action_centre: decl.uses(ToolLayer::ActionCenter),
            falloff: decl.uses(ToolLayer::Falloff),
            symmetry,
            snapping: decl.uses(ToolLayer::Snapping),
            handles: !decl.handles.is_empty(),
            // Its answer is about the scene, not about one mesh at a time.
            multi_mesh: decl.events.is_none(),
        },
    )
}

/// The tools of the kits that are on.
pub fn on() -> Vec<KitTool> {
    let on = ON.read().unwrap_or_else(|e| e.into_inner());
    on.iter().map(|(tool, _)| *tool).collect()
}

/// The command name of a kit's tool.
pub fn name(kit_id: &str, tool_id: &str) -> String {
    format!("{NAMESPACE}{kit_id}.{tool_id}")
}

/// Whether `name` can only be a kit's tool.
pub fn is_name(name: &str) -> bool {
    let start = name.trim().get(..NAMESPACE.len());
    start.is_some_and(|s| s.eq_ignore_ascii_case(NAMESPACE))
}

/// The tool `name` (`kit.loom.inset`) of a kit that is on.
pub fn named(name: &str) -> Option<KitTool> {
    on().into_iter()
        .find(|tool| tool.info().name.eq_ignore_ascii_case(name.trim()))
}

impl KitTool {
    pub fn info(self) -> &'static Info {
        KNOWN.read().unwrap_or_else(|e| e.into_inner())[self.0 as usize]
    }

    /// It shows a result as soon as it is picked.
    pub fn starts_live(self) -> bool {
        !self.hears_events() && self.info().decl.start == ToolStart::Live
    }

    /// Its values can be changed, but the scene waits for a click or Apply.
    pub(crate) fn waits_for_click(self) -> bool {
        !self.hears_events() && self.info().decl.start == ToolStart::Click
    }

    /// An event tool (`kit_tool_events.rs`).
    pub fn hears_events(self) -> bool {
        self.info().decl.events.is_some()
    }

    pub(crate) fn binding(self) -> Result<Arc<Binding>> {
        let on = ON.read().unwrap_or_else(|e| e.into_inner());
        on.iter()
            .find(|(tool, _)| *tool == self)
            .map(|(_, binding)| binding.clone())
            .ok_or_else(|| {
                let info = self.info();
                format!("{} needs the kit {} on", info.decl.label, info.kit_name)
            })
    }

    /// `values` complete and checked: what isn't given is at its default,
    /// and what the tool doesn't have is refused.
    pub fn checked(self, values: &Values) -> Result<Map<String, Value>> {
        let info = self.info();
        let mut all = info.decl.defaults();
        for (key, value) in values {
            let field = info.decl.field(key).ok_or_else(|| {
                let keys: Vec<_> = all.keys().map(String::as_str).collect();
                let label = &info.decl.label;
                format!("{label} has no value {key}; it has {}", keys.join(", "))
            })?;
            check_value(field, value)?;
            all.insert(key.clone(), value.clone());
        }
        Ok(all)
    }

    /// The values its next pick starts with: the last ones used, less the
    /// amounts and whatever the tool no longer has.
    pub fn start_values(self, last: &Values) -> Values {
        let decl = &self.info().decl;
        let amounts = decl.amounts();
        let mut values: Values = decl.defaults().into_iter().collect();
        for (key, value) in last {
            let fits = decl
                .field(key)
                .is_some_and(|f| check_value(f, value).is_ok());
            if fits && !amounts.contains(key.as_str()) {
                values.insert(key.clone(), value.clone());
            }
        }
        values
    }
}

/// A kit tool's values by key, as `Parameters::kit` keeps them.
pub type Values = BTreeMap<String, Value>;

/// The mesh and what the tool works on: everything that stays as it is
/// while the values change. A kit's worker gets it once.
pub struct Input {
    /// Names this input; no other one has it.
    pub basis: u64,
    mesh: Shared<Mesh>,
    /// The scene the tool started on, for falloffs that read other things
    /// than the mesh.
    scene: Scene,
    of: InputOf,
}

impl std::fmt::Debug for Input {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Input({})", self.basis)
    }
}

/// What makes two inputs the same. Quick to compare: what has to be worked
/// out for every point is left to [`Input::packet`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct InputOf {
    /// The mesh's content stamp.
    pub stamp: u64,
    /// `None` works on the whole mesh.
    pub selection: Option<Picked>,
    pub falloff: Option<ActiveFalloff>,
    pub symmetry: Option<Symmetry>,
    pub place: Place,
}

impl Input {
    /// A mesh with nothing of the scene around it but its place.
    pub(crate) fn of_mesh(mesh: Shared<Mesh>, selection: Option<Picked>, place: Place) -> Self {
        Self {
            basis: next_basis(),
            mesh,
            scene: Scene::default(),
            of: InputOf {
                stamp: 0,
                selection,
                falloff: None,
                symmetry: None,
                place,
            },
        }
    }

    /// The item whose mesh this is.
    pub(crate) fn item(&self) -> u64 {
        self.of.place.item
    }

    /// What a kit's packet makes of this mesh.
    pub(crate) fn made(&self, packet: &[u8]) -> Result<Made> {
        let applied = mesh_packet::apply(packet, &self.mesh, self.basis)?;
        applied.mesh.validate_explained()?;
        let selected = applied.selection(self.of.selection.as_ref())?;
        Ok(Made {
            same_elements: applied.same_elements,
            mesh: Shared::new(applied.mesh),
            selected,
            notes: applied.notes,
        })
    }

    /// The packet for the kit.
    pub fn packet(&self) -> Result<Vec<u8>> {
        let of = &self.of;
        let selection = of
            .selection
            .as_ref()
            .map(|picked| picked.numbers(&self.mesh));
        let falloff = of.falloff.as_ref();
        let falloff = falloff.map(|f| f.weights(&self.scene, of.place.item));
        let partners = of.symmetry.map(|symmetry| {
            let points: Vec<u32> = (0..self.mesh.vertices.len() as u32).collect();
            crate::symmetry::partners_of(&self.mesh, symmetry, &points)
        });
        Outgoing {
            selection: selection
                .as_ref()
                .map(|(element, picked)| (*element, &picked[..])),
            falloff: falloff.transpose()?,
            partners: partners.as_deref(),
            place: Some(&self.of.place),
            ..Outgoing::new(&self.mesh, self.basis)
        }
        .encode()
    }
}

/// One evaluation.
#[derive(Clone, Debug)]
pub struct Call {
    /// The kit's function.
    pub callback: String,
    pub input: Arc<Input>,
    pub values: Value,
    /// The action centre and the symmetry plane, in the mesh's own space.
    pub context: Value,
    /// Seconds, for a tool with `time = true`.
    pub time: Option<f64>,
}

impl PartialEq for Call {
    fn eq(&self, other: &Self) -> bool {
        self.input.basis == other.input.basis
            && self.callback == other.callback
            && self.values == other.values
            && self.context == other.context
            && self.time == other.time
    }
}

/// What a kit's function made, checked and ready to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub(crate) mesh: Shared<Mesh>,
    /// Points and polygons are still the input's.
    pub(crate) same_elements: bool,
    /// What is selected on it; `None` leaves the selection as it is.
    pub(crate) selected: Option<Picked>,
    pub(crate) notes: Vec<String>,
}

type Outcome = Result<Made>;

/// Runs a [`Call`] in the kit's worker and gives the reply's packet. It may
/// take as long as the kit does.
pub type ToolRunner = dyn Fn(&Call) -> Result<Box<dyn AsRef<[u8]>>> + Send + Sync;

/// How the tools of one kit are evaluated, from the kit coming on until it
/// goes off or restarts.
pub struct Binding {
    active: AtomicBool,
    runners: Runners,
    /// Previews don't wait for the kit: the app shows a result when it is
    /// there (`kit_tool_background.rs`).
    pub(crate) in_background: bool,
    memory: Mutex<Memory>,
    done: Condvar,
    /// Held while the kit answers an event.
    last_event: Mutex<Option<(EventCall, Result<Heard>)>>,
}

/// How to ask a kit, and what its answers may do.
pub struct Runners {
    pub evaluate: Box<ToolRunner>,
    pub event: Box<EventRunner>,
    /// The kit has the capability to change channels of the scene's items.
    pub edits_channels: bool,
}

/// Results of calls, kept while a preview still asked for them lately.
#[derive(Default)]
struct Memory {
    inputs: Vec<(Arc<Input>, u64)>,
    results: Vec<(Call, Outcome, u64)>,
    /// Calls the kit works on now.
    running: Vec<Call>,
    /// Counts previews.
    turn: u64,
}

/// How many previews a result is remembered for: the one that shows it and
/// the one that goes on to the newest values.
const REMEMBERED_TURNS: u64 = 2;

impl Binding {
    /// Starts a preview: forgets what the last ones didn't use.
    pub(crate) fn next_turn(&self) {
        let mut memory = lock(&self.memory);
        memory.turn += 1;
        let oldest = memory.turn.saturating_sub(REMEMBERED_TURNS);
        memory.inputs.retain(|(_, used)| *used >= oldest);
        memory.results.retain(|(_, _, used)| *used >= oldest);
    }

    /// Lets go of every mesh.
    pub(crate) fn forget(&self) {
        let mut memory = lock(&self.memory);
        memory.inputs.clear();
        memory.results.clear();
        drop(memory);
        *lock(&self.last_event) = None;
    }

    /// The input for this mesh and selection, made once.
    pub(crate) fn input(&self, scene: &Scene, mesh: &Shared<Mesh>, of: InputOf) -> Arc<Input> {
        let mut memory = lock(&self.memory);
        let turn = memory.turn;
        if let Some((input, used)) = memory.inputs.iter_mut().find(|(i, _)| i.of == of) {
            *used = turn;
            return input.clone();
        }
        let input = Arc::new(Input {
            basis: next_basis(),
            mesh: mesh.clone(),
            scene: scene.clone(),
            of,
        });
        memory.inputs.push((input.clone(), turn));
        input
    }

    /// The result of `call`, if it is remembered.
    pub(crate) fn remembered(&self, call: &Call) -> Option<Outcome> {
        let mut memory = lock(&self.memory);
        let turn = memory.turn;
        let (_, outcome, used) = memory.results.iter_mut().find(|(c, ..)| c == call)?;
        *used = turn;
        Some(outcome.clone())
    }

    /// Keeps a result that arrived in the background for the next preview.
    pub(crate) fn remember(&self, call: Call, outcome: Outcome) {
        let mut memory = lock(&self.memory);
        let turn = memory.turn;
        memory.results.retain(|(c, ..)| *c != call);
        memory.results.push((call, outcome, turn));
    }

    /// The result of `call`, waiting for the kit when it isn't remembered.
    /// Two askers for the same call share one run.
    pub(crate) fn evaluate(&self, call: &Call) -> Outcome {
        loop {
            if let Some(outcome) = self.remembered(call) {
                return outcome;
            }
            let mut memory = lock(&self.memory);
            if !memory.running.contains(call) {
                memory.running.push(call.clone());
                break;
            }
            drop(self.done.wait(memory).unwrap_or_else(|e| e.into_inner()));
        }
        // Lets the other askers go on, also when a run panics.
        let _running = Running {
            binding: self,
            call,
        };
        let outcome = self.run(call);
        self.remember(call.clone(), outcome.clone());
        outcome
    }

    fn check_on(&self) -> Result<()> {
        if self.active.load(Ordering::Acquire) {
            Ok(())
        } else {
            Err("The kit was turned off".into())
        }
    }

    fn run(&self, call: &Call) -> Outcome {
        self.check_on()?;
        let reply = (self.runners.evaluate)(call)?;
        self.check_on()?;
        call.input.made((*reply).as_ref())
    }

    /// The kit's answer to an event, waiting for it. Two askers for the
    /// same call share one run.
    pub(crate) fn hear(&self, call: &EventCall) -> Result<Heard> {
        let mut last = lock(&self.last_event);
        if let Some((_, outcome)) = last.as_ref().filter(|(known, _)| known == call) {
            return outcome.clone();
        }
        self.check_on()?;
        let answer = (self.runners.event)(call);
        self.check_on()?;
        let outcome = answer.and_then(|answer| call.heard(&answer));
        *last = Some((call.clone(), outcome.clone()));
        outcome
    }

    /// Whether the kit may change items it didn't make.
    pub(crate) fn edits_channels(&self) -> bool {
        self.runners.edits_channels
    }
}

struct Running<'a> {
    binding: &'a Binding,
    call: &'a Call,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let mut memory = lock(&self.binding.memory);
        memory.running.retain(|c| c != self.call);
        self.binding.done.notify_all();
    }
}

/// The registered tools of one kit; they go when this is dropped.
pub struct KitTools {
    binding: Arc<Binding>,
}

impl KitTools {
    /// Puts the kit's tools in the table. With `in_background`, previews
    /// leave the evaluation to [`super::kit_tool_background`].
    pub fn register(
        kit: &KitInfo,
        tools: &[ToolDecl],
        runner: Box<ToolRunner>,
        in_background: bool,
    ) -> Self {
        let runners = Runners {
            evaluate: runner,
            event: Box::new(|_| Err("This kit can't hear events".into())),
            edits_channels: false,
        };
        Self::register_all(kit, tools, runners, in_background)
    }

    /// [`Self::register`] for a kit that may have event tools too.
    pub fn register_all(
        kit: &KitInfo,
        tools: &[ToolDecl],
        runners: Runners,
        in_background: bool,
    ) -> Self {
        let binding = Arc::new(Binding {
            active: AtomicBool::new(true),
            runners,
            in_background,
            memory: Mutex::default(),
            done: Condvar::new(),
            last_event: Mutex::default(),
        });
        let tools: Vec<KitTool> = tools.iter().map(|decl| intern(kit, decl)).collect();
        let mut on = ON.write().unwrap_or_else(|e| e.into_inner());
        // A kit that restarts brings its tools again before the old ones go.
        on.retain(|(tool, _)| tool.info().kit_id != kit.id);
        on.extend(tools.into_iter().map(|tool| (tool, binding.clone())));
        CHANGES.fetch_add(1, Ordering::Release);
        Self { binding }
    }
}

impl Drop for KitTools {
    fn drop(&mut self) {
        self.binding.active.store(false, Ordering::Release);
        let mut on = ON.write().unwrap_or_else(|e| e.into_inner());
        on.retain(|(_, binding)| !Arc::ptr_eq(binding, &self.binding));
        CHANGES.fetch_add(1, Ordering::Release);
    }
}

static CHANGES: AtomicU64 = AtomicU64::new(0);

/// Goes up whenever the kit tools change, for lists made from them.
pub fn changes() -> u64 {
    CHANGES.load(Ordering::Acquire)
}
