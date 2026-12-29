//! What a kit's falloff weighs: one call to the kit for a whole mesh, and
//! the memory that keeps a drag from asking again.
//!
//! The kit gets the points in the falloff's own space, so its function does
//! plain geometry whatever Use World Transforms says, and answers with one
//! number a point. Everything that reads falloffs then works as with
//! Operandi's own: the stack, Mix Mode and the tools never know.
//!
//! In the app a preview and the view's tint don't wait for a kit
//! ([`sparing`]): they take the last weights it gave for this mesh, and
//! [`WeightsInBackground`] gets the ones that are missing and shows them.
//! Everything that is kept waits: Apply, Drop, a Mesh Stack step, a script.
use super::kit_falloff_decl::FalloffSpace;
use super::kit_falloffs::{KitFalloff, bindings};
use super::kit_tools::Input;
use super::mesh_packet::{Picked, Place};
use crate::falloff::own_space;
use crate::{Editor, Item, Mesh, Mode, Result, Selection, Shared};
use glam::DMat4;
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

/// Bytes of one weight in a kit's answer, a little-endian `f64`.
const WEIGHT_BYTES: usize = size_of::<f64>();

/// Runs a [`WeightsCall`] in the kit's worker and gives the weights' bytes.
/// It may take as long as the kit does.
pub type WeightsRunner = dyn Fn(&WeightsCall) -> Result<Vec<u8>> + Send + Sync;

type Weights = Arc<Vec<f64>>;

/// One call of a kit's `weights` function.
#[derive(Clone, Debug)]
pub struct WeightsCall {
    /// The kit's function.
    pub callback: String,
    pub input: Arc<Input>,
    pub values: Value,
    /// The selection mode, which says what "nothing selected" is about.
    pub context: Value,
    falloff: KitFalloff,
    points: usize,
}

impl PartialEq for WeightsCall {
    fn eq(&self, other: &Self) -> bool {
        self.input.basis == other.input.basis
            && self.falloff == other.falloff
            && self.context == other.context
    }
}

/// What makes two inputs the same.
#[derive(PartialEq)]
struct Of {
    /// The mesh's content stamp.
    stamp: u64,
    selection: Option<Picked>,
    /// The mesh's points to the falloff's space, and on to the world.
    space: DMat4,
    world: DMat4,
}

/// How the falloffs of one kit are weighed, from the kit coming on until it
/// goes off or restarts.
pub struct Binding {
    /// Tells this run of the kit from the one before a restart.
    generation: u64,
    active: AtomicBool,
    runner: Box<WeightsRunner>,
    memory: Mutex<Memory>,
    done: Condvar,
}

#[derive(Default)]
struct Memory {
    /// By item id.
    items: BTreeMap<u64, OfItem>,
    /// Calls the kit works on now.
    running: Vec<WeightsCall>,
}

/// What is remembered for one item, each with the turn that last used it.
#[derive(Default)]
struct OfItem {
    /// Counts the times its weights were asked for.
    turn: u64,
    inputs: Vec<(Of, Arc<Input>, u64)>,
    results: Vec<(WeightsCall, Result<Weights>, u64)>,
    wanted: Vec<(WeightsCall, u64)>,
}

/// How many askings something is remembered for. A frame of a drag asks for
/// the tool and for every view's tint, once per falloff in the stack.
const REMEMBERED_TURNS: u64 = 12;

impl OfItem {
    fn next_turn(&mut self) {
        self.turn += 1;
        let oldest = self.turn.saturating_sub(REMEMBERED_TURNS);
        self.inputs.retain(|(.., used)| *used >= oldest);
        self.results.retain(|(.., used)| *used >= oldest);
        self.wanted.retain(|(_, used)| *used >= oldest);
    }

    fn input(&mut self, of: Of, make: impl FnOnce() -> Input) -> Arc<Input> {
        if let Some((_, input, used)) = self.inputs.iter_mut().find(|(known, ..)| *known == of) {
            *used = self.turn;
            return input.clone();
        }
        let input = Arc::new(make());
        self.inputs.push((of, input.clone(), self.turn));
        input
    }

    fn result(&mut self, call: &WeightsCall) -> Option<Result<Weights>> {
        let (_, outcome, used) = self.results.iter_mut().find(|(c, ..)| c == call)?;
        *used = self.turn;
        Some(outcome.clone())
    }

    /// The last weights of the same falloff that fit the mesh.
    fn earlier(&mut self, call: &WeightsCall) -> Option<Weights> {
        let turn = self.turn;
        self.results
            .iter_mut()
            .rev()
            .find_map(|(c, outcome, used)| {
                let fits = c.falloff.same_kind(&call.falloff) && c.points == call.points;
                let weights = outcome.as_ref().ok().filter(|_| fits)?;
                *used = turn;
                Some(weights.clone())
            })
    }

    fn want(&mut self, call: &WeightsCall) {
        let turn = self.turn;
        match self.wanted.iter_mut().find(|(c, _)| c == call) {
            Some((_, used)) => *used = turn,
            None => self.wanted.push((call.clone(), turn)),
        }
    }

    fn remember(&mut self, call: WeightsCall, outcome: Result<Weights>) {
        self.wanted.retain(|(c, _)| *c != call);
        self.results.retain(|(c, ..)| *c != call);
        self.results.push((call, outcome, self.turn));
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Binding {
    pub(super) fn new(runner: Box<WeightsRunner>) -> Self {
        static GENERATIONS: AtomicU64 = AtomicU64::new(1);
        Self {
            generation: GENERATIONS.fetch_add(1, Ordering::Relaxed),
            active: AtomicBool::new(true),
            runner,
            memory: Mutex::default(),
            done: Condvar::new(),
        }
    }

    pub(super) fn turn_off(&self) {
        self.active.store(false, Ordering::Release);
    }

    fn check_on(&self) -> Result<()> {
        if self.active.load(Ordering::Acquire) {
            Ok(())
        } else {
            Err("The kit was turned off".into())
        }
    }

    /// The weights of `call`, waiting for the kit when they aren't
    /// remembered. Two askers for the same call share one run.
    fn wait_for(&self, call: &WeightsCall) -> Result<Weights> {
        let item = call.input.item();
        let mut memory = lock(&self.memory);
        loop {
            let known = memory.items.entry(item).or_default().result(call);
            if let Some(outcome) = known {
                return outcome;
            }
            if !memory.running.contains(call) {
                break;
            }
            memory = self.done.wait(memory).unwrap_or_else(|e| e.into_inner());
        }
        memory.running.push(call.clone());
        drop(memory);
        // Lets the other askers go on, also when a run panics.
        let _running = Running {
            binding: self,
            call,
        };
        let outcome = self.run(call).map(Arc::new);
        let mut memory = lock(&self.memory);
        let of_item = memory.items.entry(item).or_default();
        of_item.remember(call.clone(), outcome.clone());
        outcome
    }

    fn run(&self, call: &WeightsCall) -> Result<Vec<f64>> {
        self.check_on()?;
        if call.points == 0 {
            return Ok(Vec::new());
        }
        let answer = (self.runner)(call);
        self.check_on()?;
        answer
            .and_then(|bytes| checked(&bytes, call))
            .map_err(|e| format!("{}: {e}", call.falloff.label()))
    }

    fn wanted(&self) -> Vec<WeightsCall> {
        let memory = lock(&self.memory);
        let of_items = memory.items.values();
        of_items
            .flat_map(|item| item.wanted.iter().map(|(call, _)| call.clone()))
            .collect()
    }

    fn forget(&self) {
        lock(&self.memory).items.clear();
    }
}

struct Running<'a> {
    binding: &'a Binding,
    call: &'a WeightsCall,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let mut memory = lock(&self.binding.memory);
        memory.running.retain(|c| c != self.call);
        self.binding.done.notify_all();
    }
}

/// The kit's answer: one finite weight a point, from 0 to 1, or from -1
/// when the falloff says so.
fn checked(bytes: &[u8], call: &WeightsCall) -> Result<Vec<f64>> {
    let (weights, rest) = bytes.as_chunks::<WEIGHT_BYTES>();
    if weights.len() != call.points || !rest.is_empty() {
        return Err(format!(
            "its function gave {} weights for {} points",
            weights.len(),
            call.points
        ));
    }
    let least = if call.falloff.info().decl.signed {
        -1.
    } else {
        0.
    };
    let mut out = Vec::with_capacity(weights.len());
    for (point, weight) in weights.iter().enumerate() {
        let weight = f64::from_le_bytes(*weight);
        if !(least..=1.).contains(&weight) {
            return Err(format!(
                "its function gave point {point} the weight {weight}; weights go from {least} to 1"
            ));
        }
        out.push(weight);
    }
    Ok(out)
}

fn picked(selection: &Selection) -> Option<Picked> {
    let picked = match selection.mode {
        Mode::Vertex => Picked::Points(selection.vertices.to_vec()),
        Mode::Edge => Picked::Edges(selection.edges.to_vec()),
        Mode::Polygon => Picked::Polygons(selection.faces.to_vec()),
        Mode::Item | Mode::Center | Mode::Pivot => return None,
    };
    (!picked.is_empty()).then_some(picked)
}

const fn mode_word(mode: Mode) -> &'static str {
    match mode {
        Mode::Vertex => "point",
        Mode::Edge => "edge",
        Mode::Polygon => "polygon",
        Mode::Item | Mode::Center | Mode::Pivot => "item",
    }
}

/// The call for `falloff` on `input`.
fn call_of(falloff: KitFalloff, input: Arc<Input>, mode: Mode, points: usize) -> WeightsCall {
    WeightsCall {
        callback: falloff.info().decl.weights.clone(),
        input,
        values: Value::Object(falloff.values()),
        context: json!({ "mode": mode_word(mode) }),
        falloff,
        points,
    }
}

/// `mesh` with its points in the falloff's space.
fn placed(mesh: &Shared<Mesh>, space: DMat4) -> Shared<Mesh> {
    if space == DMat4::IDENTITY {
        return mesh.clone();
    }
    let mut placed = Mesh::clone(mesh);
    for point in placed.vertices.iter_mut() {
        *point = space.transform_point3(*point);
    }
    Shared::new(placed)
}

/// The tool falloff `falloff`'s weight at each point of `item`, which
/// stands at `world`. `None` while its kit is off: the falloff is then left
/// out of the stack.
pub(crate) fn tool_weights(
    falloff: KitFalloff,
    item: &Item,
    world: DMat4,
    selection: &Selection,
) -> Result<Option<Weights>> {
    let falloff = falloff.resolved();
    let Some(binding) = falloff.kind().binding() else {
        return Ok(None);
    };
    let (space, onward) = match falloff.space() {
        FalloffSpace::World => (world, DMat4::IDENTITY),
        FalloffSpace::Item => {
            let own = own_space(world);
            (own, world * own.inverse())
        }
        // Where the item is doesn't matter, so moving it asks nothing new.
        FalloffSpace::None => (DMat4::IDENTITY, DMat4::IDENTITY),
    };
    let of = Of {
        stamp: item.mesh.stamp(),
        selection: picked(selection),
        space,
        world: onward,
    };
    let mut memory = lock(&binding.memory);
    let of_item = memory.items.entry(item.id).or_default();
    of_item.next_turn();
    let input = of_item.input(of, || {
        let place = Place {
            item: item.id,
            name: item.name.clone(),
            world: onward,
        };
        Input::of_mesh(placed(item.mesh.shared(), space), picked(selection), place)
    });
    let call = call_of(falloff, input, selection.mode, item.mesh.vertices.len());
    if let Some(outcome) = of_item.result(&call) {
        return outcome.map(Some);
    }
    if !SPARING.get() {
        drop(memory);
        return binding.wait_for(&call).map(Some);
    }
    OWED.set(true);
    of_item.want(&call);
    // Nothing moves until the first weights are there.
    let earlier = of_item.earlier(&call);
    Ok(Some(
        earlier.unwrap_or_else(|| Arc::new(vec![0.; call.points])),
    ))
}

/// The weight of a Mesh Stack falloff at each point of `mesh`, whose points
/// `space` takes to the falloff's. Waits for the kit. `None` while it is
/// off.
pub(crate) fn step_weights(
    falloff: KitFalloff,
    item: u64,
    mesh: &Mesh,
    space: DMat4,
) -> Result<Option<Vec<f64>>> {
    let falloff = falloff.resolved();
    let Some(binding) = falloff.kind().binding() else {
        return Ok(None);
    };
    let place = Place {
        item,
        name: String::new(),
        world: DMat4::IDENTITY,
    };
    let points = mesh.vertices.len();
    let mesh = placed(&Shared::new(mesh.clone()), space);
    let input = Arc::new(Input::of_mesh(mesh, None, place));
    let call = call_of(falloff, input, Mode::Item, points);
    binding.run(&call).map(Some)
}

/// Tells one run of `falloff`'s kit from another; 0 while it is off. Results
/// made with it are out of date when this changes.
pub(crate) fn generation(falloff: KitFalloff) -> u64 {
    let binding = falloff.resolved().kind().binding();
    binding.map_or(0, |binding| binding.generation)
}

thread_local! {
    /// This thread polls [`WeightsInBackground`], so weights it doesn't wait
    /// for arrive.
    static POLLS: Cell<bool> = const { Cell::new(false) };
    /// What runs now doesn't wait for a kit.
    static SPARING: Cell<bool> = const { Cell::new(false) };
    /// It did without weights that a kit still has to work out.
    static OWED: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f`, in the app without waiting for a kit's weights when `spare`
/// is set. Also says whether some were missing.
pub fn sparing<T>(spare: bool, f: impl FnOnce() -> T) -> (T, bool) {
    /// Back to how it was, also when `f` panics.
    struct Before(bool, bool);
    impl Drop for Before {
        fn drop(&mut self) {
            SPARING.set(self.0);
            // What was missing inside is missing outside too.
            OWED.set(self.1 || OWED.get());
        }
    }
    let _before = Before(SPARING.replace(spare && POLLS.get()), OWED.replace(false));
    let out = f();
    (out, OWED.get())
}

/// Works out the weights that previews and the view did without, away from
/// the window's thread.
#[derive(Default)]
pub struct WeightsInBackground {
    running: Option<Receiver<Result<()>>>,
}

/// What [`WeightsInBackground::poll`] did.
#[derive(Clone, Debug, PartialEq)]
pub enum Weighed {
    /// No kit owes weights.
    Idle,
    /// A kit is at work; `wake` is called when it is done.
    Working,
    /// New weights are there, and the live tool uses them.
    Shown,
    /// The live tool can't work with them, or the kit's function failed.
    Failed(String),
}

/// Whether every weight somebody did without is there by now.
fn nothing_wanted() -> bool {
    bindings().iter().all(|binding| binding.wanted().is_empty())
}

impl WeightsInBackground {
    /// Takes over weights that arrived and asks for the ones still missing.
    /// Call it once a frame; it never waits. `wake` runs on another thread.
    pub fn poll(&mut self, editor: &mut Editor, wake: impl FnOnce() + Send + 'static) -> Weighed {
        POLLS.set(true);
        // Once the falloff is gone, nobody waits for what its kit still does.
        let used = editor.uses_kit_falloff();
        let arrived = match self.running.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) => return Weighed::Working,
            Some(Err(TryRecvError::Disconnected)) => Some(Ok(())),
            Some(Ok(outcome)) => Some(outcome),
            // Somebody who waited, like a Mesh Stack step, got them first.
            None if editor.owes_kit_weights() && nothing_wanted() => Some(Ok(())),
            None => None,
        };
        let shown = arrived.map(|outcome| {
            self.running = None;
            // The live tool says more about what went wrong.
            let shown = editor.show_kit_weights();
            if used { shown.and(outcome) } else { shown }
        });
        if used {
            self.start(wake);
        } else if self.running.is_none() {
            // Nothing needs the meshes any more, which may be big.
            bindings().iter().for_each(|binding| binding.forget());
        }
        match shown {
            Some(Err(e)) => Weighed::Failed(e),
            Some(Ok(())) => Weighed::Shown,
            None if self.running.is_some() => Weighed::Working,
            None => Weighed::Idle,
        }
    }

    fn start(&mut self, wake: impl FnOnce() + Send + 'static) {
        let work: Vec<_> = bindings()
            .into_iter()
            .map(|binding| (binding.wanted(), binding))
            .filter(|(wanted, _)| !wanted.is_empty())
            .collect();
        if work.is_empty() {
            return;
        }
        let (done, running) = channel();
        std::thread::spawn(move || {
            let mut outcome = Ok(());
            for (wanted, binding) in work {
                for call in wanted {
                    // Also remembered, for whoever asks again.
                    outcome = outcome.and(binding.wait_for(&call).map(drop));
                }
            }
            // Nobody listens any more once the window is gone.
            let _ = done.send(outcome);
            wake();
        });
        self.running = Some(running);
    }
}
