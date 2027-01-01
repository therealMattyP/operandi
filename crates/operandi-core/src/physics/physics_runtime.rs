//! The simulation runtime (physics handoff spec, stage 0 core side): one
//! `Simulation` per Dynamics Solver, kept in step with the scene, and the
//! poses the current frame shows.
//!
//! - Edits: after every document change (an undo step, undo, redo) the
//!   setups are built again and handed to `update_setup`, which marks the
//!   cache stale from the first frame the change touches.
//! - Live play steps the solver one frame at a time; scrubbing only reads
//!   the cache. A missing frame shows the setup pose, a stale one its old
//!   result until it is simulated again.
//! - Simulating never dirties the scene: the cache and the shown poses
//!   are not scene data (`Scene::physics_poses` is never saved). The
//!   cache goes into `<scene>.opsim` beside the scene file when the scene
//!   is saved (physics_files in this file).
//!
//! The runtime is shared by every copy of the editor (identity_editor.rs
//! stages each command on a copy), like the Mesh Stack's results.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use glam::{DMat4, DVec3};
use operandi_physics as op;

use crate::physics::physics_build::BuildThread;
use crate::physics::physics_event_scan::{EventScan, frame_events};
use crate::physics::physics_shown::{PhysicsShown, ShownKey};
use crate::physics_adapter::{self, BodyScales};
use crate::physics_forces::PhysicsEvent;
use crate::physics_items::{BodyRole, PhysicsPoses};
use crate::physics_motion::{BodySteps, MotionParts, PhysicsMotion};
use crate::physics_particles::{ParticlePoints, PointData};
use crate::{Editor, Result, Scene};

/// File extension of the simulation cache beside a scene.
pub const CACHE_EXTENSION: &str = "opsim";

/// The error a run ends with when its solver panicked while stepping
/// `frame`: the panic's own words, where it had any.
fn solver_panicked(frame: i32, panic: &Box<dyn std::any::Any + Send>) -> String {
    let said = (panic.downcast_ref::<&str>().map(|s| s.to_string()))
        .or_else(|| panic.downcast_ref::<String>().cloned());
    match said {
        Some(said) => format!(
            "The simulation stopped at frame {frame}: the solver failed ({said}). \
             The frames before it are kept"
        ),
        None => format!(
            "The simulation stopped at frame {frame}: the solver failed. \
             The frames before it are kept"
        ),
    }
}

/// A second Simulate was started while the first one runs.
const ALREADY_RUNNING: &str = "A simulation of this scene is running already; \
    wait for it or cancel it";

/// One solver's simulation and what is needed to show it.
struct SolverRun {
    sim: op::Simulation,
    scales: BodyScales,
    /// Bodies the solver moves (dynamic ones): only they are shown from
    /// the cache; kinematic bodies follow their own animation.
    moved: Vec<u64>,
    /// Constraint items that ride on a moved body A (adapter `followers`).
    followers: Vec<(u64, u64, DMat4)>,
    /// Particles items it simulates (stage 4), shown as points.
    systems: Vec<u64>,
    problems: Vec<String>,
}

#[derive(Default)]
struct State {
    runs: BTreeMap<u64, SolverRun>,
    /// The solvers in the order they step: the scene's item order. Each
    /// frame steps every solver in this order, so a later solver could
    /// read the same frame of an earlier one (Jason, 2026-12-05: several
    /// solvers in one scene, a fixed order, from stage 0 on).
    order: Vec<u64>,
    /// Problems of solvers whose setup couldn't be built at all.
    failed: BTreeMap<u64, String>,
    /// The document state the runs were last built from.
    seen: Option<Fingerprint>,
    /// The cache file the runs were loaded from, if any.
    loaded_from: Option<PathBuf>,
    /// The folder each Smoke Domain's frames are written to now
    /// (physics_smoke_output.rs); an older one is removed when it changes.
    smoke_dirs: BTreeMap<u64, PathBuf>,
    /// The last events read from the caches: for (impulse floor,
    /// revision), so the timeline doesn't scan every frame each redraw.
    events: Option<(f64, u64, Vec<PhysicsEvent>)>,
    /// The same events by frame: after a newly simulated frame only it is
    /// read from the cache (physics_event_scan.rs).
    event_scan: EventScan,
    /// Names the runs as they are (`ShownKey::epoch`): a new number
    /// whenever a run's setup, its items or its whole cache is replaced.
    /// 0 with no runs yet.
    epoch: u64,
}

/// A document state whose setups the build thread builds.
struct BuildJob {
    /// `Building::scene` when it was handed over: setups of a scene that
    /// was closed since are thrown away.
    scene_number: u64,
    fp: Fingerprint,
    /// The scene without what the simulation shows in it.
    scene: Box<Scene>,
}

/// Building the setups off the window's thread (physics_build.rs).
struct Building {
    thread: Arc<BuildThread<BuildJob>>,
    /// A build goes to the thread when the one before it took at least
    /// this many microseconds (`PhysicsRuntime::build_in_background`).
    /// `NEVER`, as scripts and tests need it, builds where it is asked
    /// for: they read the result in their next line.
    slow_micros: AtomicU64,
    /// Counts the scenes this runtime has held (`reset`).
    scene: AtomicU64,
    /// How long the last build took, in microseconds: 0 before a scene's
    /// first, `NEVER` while an opened scene's cache file waits to be read.
    last_micros: AtomicU64,
    /// The document state last handed to the thread.
    asked: Mutex<Option<Fingerprint>>,
}

const NEVER: u64 = u64::MAX;

impl Default for Building {
    fn default() -> Self {
        Building {
            thread: Arc::default(),
            slow_micros: AtomicU64::new(NEVER),
            scene: AtomicU64::new(0),
            last_micros: AtomicU64::new(0),
            asked: Mutex::new(None),
        }
    }
}

/// A number no runtime has used for its runs yet (`State::epoch`): a
/// scene's shown simulation never passes for another runtime's.
fn new_epoch() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// What tells a document change: the undo history's counters and the
/// scene's time settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fingerprint {
    mark: u64,
    undo: usize,
    redo: usize,
    rate: (i64, i64),
    range: (i64, i64),
    items: usize,
}

/// Simulations by solver item (never part of the scene or undo).
#[derive(Clone, Default)]
pub struct PhysicsRuntime {
    state: Arc<Mutex<State>>,
    /// Counts every change to any cache, so the app redraws and the
    /// shown poses are refreshed.
    revision: Arc<AtomicU64>,
    /// What the window last read while no Simulate was stepping: while a
    /// worker holds the state for a heavy frame, the timeline shows these
    /// instead of waiting for it (the window never freezes on a step).
    last_read: Arc<Mutex<LastRead>>,
    /// The window found a worker holding the state. The worker lets it
    /// in before its next frame: a std mutex isn't fair, and a worker
    /// stepping frame after frame took it back before the window ever
    /// got it, so live play held until the whole range was simulated.
    window_waiting: Arc<AtomicBool>,
    /// How many bytes of points, cloth and voxels all the caches
    /// together may hold in memory (`set_cache_budget`); 0 leaves each
    /// solver its own default.
    cache_budget: Arc<AtomicU64>,
    building: Arc<Building>,
    /// `save_in_background`.
    saves_in_background: Arc<AtomicBool>,
    /// Counts the times every Simulate was told to end (Clear Cache,
    /// another scene): a job made before the last of them stops at its
    /// next look, instead of simulating the cleared range again.
    ends: Arc<AtomicU64>,
    /// A Simulate is running (`claim_run`). One at a time steps a scene:
    /// a second is refused, and live play leaves the stepping to it.
    running: Arc<AtomicBool>,
    /// `operandi.physics.cancel` asked the running Simulate to stop;
    /// whoever runs it takes the word (`take_cancel`).
    cancel_asked: Arc<AtomicBool>,
}

/// A Simulate's claim on its runtime, given back when it ends, however
/// it ends.
struct RunSlot(Arc<AtomicBool>);

impl Drop for RunSlot {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// The longest a worker waits for the window between frames: about a
/// redraw at 60 Hz. A hidden window that stops redrawing costs no more.
const WINDOW_WAIT: std::time::Duration = std::time::Duration::from_millis(20);

/// The cache bars, events, domains and cache size last read, by
/// `PhysicsRuntime::last_read`.
#[derive(Default)]
struct LastRead {
    bars: Vec<CacheBar>,
    events: Vec<PhysicsEvent>,
    domains: BTreeMap<u64, [DVec3; 2]>,
    memory: op::CacheMemory,
}

impl PartialEq for PhysicsRuntime {
    /// The cache is not document state.
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for PhysicsRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PhysicsRuntime")
    }
}

/// One body's world matrix, frame by frame.
type WorldTrack = Vec<(i64, DMat4)>;

/// A frame's state in one solver's cache, for the cache bar.
pub use op::FrameStatus;

/// How fast a Simulate goes, for its progress row.
pub use crate::physics::physics_pace::JobPace;
use crate::physics::physics_save;
/// The cache files being written in the background.
pub use crate::physics::physics_save::{
    CacheSaveEnded, CacheSaveProgress, cache_save_progress, finish_cache_saves,
    take_cache_saves_ended,
};

/// Clears out the smoke frames written for showing, as the app quits.
pub use crate::physics::physics_smoke_output::remove_shown_smoke;

/// One solver's cache for the timeline's cache bar.
#[derive(Clone, Debug, PartialEq)]
pub struct CacheBar {
    pub solver: u64,
    pub start: i64,
    pub frames: Vec<FrameStatus>,
}

impl PhysicsRuntime {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// The state, or `None` while a worker is stepping a frame: what the
    /// window reads every redraw, so a heavy step doesn't freeze it.
    fn try_lock(&self) -> Option<MutexGuard<'_, State>> {
        let state = match self.state.try_lock() {
            Ok(state) => state,
            Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                self.window_waiting.store(true, Ordering::Relaxed);
                return None;
            }
        };
        self.window_waiting.store(false, Ordering::Relaxed);
        Some(state)
    }
    /// Between a worker's frames: waits (a short while at most) for a
    /// window that found the state busy to read it.
    fn let_window_read(&self) {
        let start = std::time::Instant::now();
        while self.window_waiting.load(Ordering::Relaxed) {
            if start.elapsed() >= WINDOW_WAIT {
                self.window_waiting.store(false, Ordering::Relaxed);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    /// Where the viewport reads simulated smoke frame `frame` of `domain`
    /// from while the cache holds it (volume_memory.rs), instead of the
    /// frame's `.vdb` file: reading the file back held playback at a few
    /// smoke frames a second. While a Simulate steps, the worker holds the
    /// cache for seconds at a time, so the file is read then.
    fn smoke_source(
        &self,
        hash: u64,
        domain: u64,
        frame: i32,
        origin: DVec3,
    ) -> crate::volume_memory::Source {
        let state = Arc::downgrade(&self.state);
        let running = self.running.clone();
        Arc::new(move || {
            if running.load(Ordering::Acquire) {
                return None;
            }
            let state = state.upgrade()?;
            let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
            let run = (state.runs.values_mut()).find(|r| r.sim.setup_hash() == hash)?;
            let volume = {
                let view = run.sim.frame(frame)?;
                let smoke = (view.state.smokes.iter()).find(|s| s.smoke.0 == domain)?;
                crate::physics_smoke_output::dense(smoke, origin)
            };
            // A frame read back from the spill file leaves memory again.
            run.sim.trim_cache();
            volume
        })
    }
    fn last_read(&self) -> MutexGuard<'_, LastRead> {
        self.last_read.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn bump(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
    }
    /// Changes whenever any cache changes.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }
    /// The simulated particles of `frame` from the caches, as
    /// `Editor::physics_show_current` would show them (each with its
    /// item's world matrix in `scene`); `None` while a worker holds the
    /// solvers or nothing is simulated. Particle Surface workers build
    /// frames ahead with it.
    pub fn points_at_frame(&self, scene: &Scene, frame: i64) -> Option<ParticlePoints> {
        let mut state = self.try_lock()?;
        if state.runs.is_empty() {
            return None;
        }
        let points = particles_at(&state, frame, &shown_kinds(scene), scene);
        state.trim();
        drop(state);
        Some(particle_points(scene, points))
    }
    /// Forgets every simulation (a new or opened scene). A Simulate
    /// that runs ends; the frame it is stepping is given up.
    pub fn reset(&self) {
        self.forget_builds();
        self.end_jobs();
        *self.lock() = State::default();
        self.bump();
    }
    /// Every Simulate made so far ends at its next look.
    fn end_jobs(&self) {
        self.ends.fetch_add(1, Ordering::Relaxed);
    }
    /// Claims the runtime for one Simulate; `None` while another runs.
    fn claim_run(&self) -> Option<RunSlot> {
        (self.running)
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| RunSlot(self.running.clone()))
    }
    /// Whether a Simulate is running.
    pub fn simulating(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }
    /// `operandi.physics.cancel`: asks the running Simulate to stop. The
    /// window holds the job and stops it at its next look.
    pub(crate) fn ask_cancel(&self) -> Result<()> {
        if !self.simulating() {
            return Err("No simulation is running".into());
        }
        self.cancel_asked.store(true, Ordering::Relaxed);
        Ok(())
    }
    /// Whether `ask_cancel` was called since the last time.
    pub fn take_cancel(&self) -> bool {
        self.cancel_asked.swap(false, Ordering::Relaxed)
    }
    /// Setups being built are of the scene that goes: they are thrown
    /// away, and the next scene's first build is timed anew.
    fn forget_builds(&self) {
        let b = &self.building;
        b.scene.fetch_add(1, Ordering::Relaxed);
        b.thread.forget();
        b.last_micros.store(0, Ordering::Relaxed);
        *b.asked.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    /// Lets `Editor::physics_sync` build the setups on a thread of their
    /// own once a build has taken `slower_than` or longer (a big
    /// collision mesh), and read an opened scene's cache file there. The
    /// window then shows such a change a moment later instead of
    /// standing still that long; quicker scenes build where they are
    /// asked for, and show the change in the same redraw. `None`, as it
    /// is unless the app says otherwise, always builds there: scripts
    /// and tests read the result in their next line.
    pub fn build_in_background(&self, slower_than: Option<std::time::Duration>) {
        let micros = slower_than.map_or(NEVER, |d| d.as_micros().min(u128::from(NEVER - 1)) as u64);
        self.building.slow_micros.store(micros, Ordering::Relaxed);
    }
    /// Lets `Editor::physics_save_cache` hand the cache file to a thread
    /// of its own (physics_save.rs) and return at once: the window
    /// doesn't stand still while a big cache is packed. How the save
    /// goes is read with `cache_save_progress` and
    /// `take_cache_saves_ended`, and the app calls `finish_cache_saves`
    /// before it ends. Off unless the app turns it on: scripts and
    /// tests find the file written in their next line.
    pub fn save_in_background(&self, on: bool) {
        self.saves_in_background.store(on, Ordering::Relaxed);
    }
    /// Whether setups are being built on the build thread now: what the
    /// caches show is of the document before its last change until it
    /// is through. The window asks again soon while this holds.
    pub fn building(&self) -> bool {
        self.building.thread.busy()
    }
    /// The state once no worker steps a frame: a worker lets go between
    /// two frames when it finds someone waiting (`let_window_read`).
    fn lock_between_frames(&self) -> MutexGuard<'_, State> {
        loop {
            if let Some(state) = self.try_lock() {
                return state;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    /// The build thread's work: builds the job's setups and puts them
    /// into the state, unless a newer job or another scene came since.
    fn build(&self, job: BuildJob) {
        let b = &self.building;
        let started = std::time::Instant::now();
        let built = build_all(&job.scene);
        if b.thread.superseded() {
            return;
        }
        let mut state = self.lock_between_frames();
        if b.scene.load(Ordering::Relaxed) != job.scene_number {
            return;
        }
        apply_all(&mut state, job.fp, built, self.budget());
        self.share_budget(&mut state);
        drop(state);
        let micros = started.elapsed().as_micros().min(u128::from(NEVER - 1));
        b.last_micros.store(micros as u64, Ordering::Relaxed);
        self.bump();
    }
    /// How much memory the cached frames' points, cloth and voxels may
    /// take, all solvers together. Past it the frames read longest ago
    /// keep them in a file in the system's temporary folder and read
    /// them back when they are shown (operandi-physics cache.rs).
    pub fn set_cache_budget(&self, bytes: u64) {
        self.cache_budget.store(bytes, Ordering::Relaxed);
        self.share_budget(&mut self.lock());
    }
    /// `set_cache_budget` where none is set yet, for the window to call
    /// every redraw: it never waits for a worker (the next sync shares
    /// the budget out when one holds the solvers now).
    pub fn default_cache_budget(&self, bytes: u64) {
        let unset =
            self.cache_budget
                .compare_exchange(0, bytes, Ordering::Relaxed, Ordering::Relaxed);
        if unset.is_ok()
            && let Some(mut state) = self.try_lock()
        {
            self.share_budget(&mut state);
        }
    }
    /// What all caches together may hold in memory; 0 when none is set.
    fn budget(&self) -> u64 {
        self.cache_budget.load(Ordering::Relaxed)
    }
    /// Gives every run its share of the budget.
    fn share_budget(&self, state: &mut State) {
        let total = self.budget();
        if total == 0 || state.runs.is_empty() {
            return;
        }
        let each = total / state.runs.len() as u64;
        for run in state.runs.values_mut() {
            run.sim.set_cache_budget(each);
        }
    }
    /// How much room the caches take, all solvers together. What was
    /// last read while a worker is stepping a frame: the window asks
    /// every redraw.
    pub fn cache_memory(&self) -> op::CacheMemory {
        let Some(state) = self.try_lock() else {
            return self.last_read().memory;
        };
        let mut all = op::CacheMemory::default();
        for run in state.runs.values() {
            let one = run.sim.cache_memory();
            all.in_memory += one.in_memory;
            all.on_disk += one.on_disk;
            all.checkpoints += one.checkpoints;
            all.budget += one.budget;
        }
        self.last_read().memory = all;
        all
    }
    /// The caches' size as the Dynamics Solver's tab shows it: "1.2 GB
    /// in memory, 3.4 GB on disk". `None` while nothing takes room.
    pub fn cache_size_text(&self) -> Option<String> {
        let size = crate::persistence::size_text;
        let memory = self.cache_memory();
        match (memory.in_memory + memory.checkpoints, memory.on_disk) {
            (0, 0) => None,
            (held, 0) => Some(format!("{} in memory", size(held))),
            (held, disk) => Some(format!("{} in memory, {} on disk", size(held), size(disk))),
        }
    }
}

impl State {
    /// After frames were read: every cache back under its budget (a
    /// read brings a frame's points into memory, nothing else takes
    /// them out).
    fn trim(&mut self) {
        for run in self.runs.values_mut() {
            run.sim.trim_cache();
        }
    }
}

fn fingerprint(e: &Editor) -> Fingerprint {
    let t = &e.scene.time;
    Fingerprint {
        mark: e.history.history_mark,
        undo: e.history.undo.len(),
        redo: e.history.redo.len(),
        rate: (t.rate.num, t.rate.den),
        range: (t.start.0, t.end.0),
        items: e.scene.items.len(),
    }
}

/// One solver's setup as a scene gives it, before it goes into the state.
enum BuiltSolver {
    /// Off, or not a solver.
    Off,
    /// The setup couldn't be built at all.
    Failed(String),
    Built(Box<BuiltRun>),
}

struct BuiltRun {
    built: physics_adapter::SolverSetup,
    /// `SolverRun::moved` and `SolverRun::systems`.
    moved: Vec<u64>,
    systems: Vec<u64>,
    hash: u64,
}

/// Builds `solver`'s setup from `scene`. Touches no state, so the build
/// thread does it with the state free.
fn build_solver(scene: &Scene, solver: u64) -> BuiltSolver {
    let built = match physics_adapter::build_setup(scene, solver) {
        Ok(Some(built)) => built,
        Ok(None) => return BuiltSolver::Off,
        Err(e) => return BuiltSolver::Failed(e),
    };
    let moved = built
        .setup
        .bodies
        .iter()
        .filter(|b| b.kind == op::BodyKind::Dynamic)
        .map(|b| b.id.0)
        .collect();
    let systems: Vec<u64> = built.setup.particles.iter().map(|p| p.id.0).collect();
    let hash = built.setup.setup_hash();
    BuiltSolver::Built(Box::new(BuiltRun {
        built,
        moved,
        systems,
        hash,
    }))
}

/// Every solver's setup from `scene`, in the scene's item order.
fn build_all(scene: &Scene) -> Vec<(u64, BuiltSolver)> {
    let solvers = scene.dynamics_solvers().map(|s| s.id);
    solvers.map(|id| (id, build_solver(scene, id))).collect()
}

/// Puts the setups built from the document state `fp` into `state`.
/// `budget` is what all caches together may hold in memory (0: none
/// set): a cache file read here keeps to its solver's share of it.
fn apply_all(state: &mut State, fp: Fingerprint, built: Vec<(u64, BuiltSolver)>, budget: u64) {
    state.seen = Some(fp);
    let solvers: Vec<u64> = built.iter().map(|(id, _)| *id).collect();
    state.runs.retain(|id, _| solvers.contains(id));
    state.failed.retain(|id, _| solvers.contains(id));
    let each = match budget {
        0 => op::DEFAULT_CACHE_BUDGET,
        total => total / solvers.len().max(1) as u64,
    };
    state.order = solvers;
    for (id, built) in built {
        apply_solver(state, id, built, each);
    }
}

/// Puts `solver`'s built setup into `state`, keeping (and marking stale)
/// what the cache already holds. A cache read from the scene's file
/// holds at most `budget` bytes in memory while it comes in.
fn apply_solver(state: &mut State, solver: u64, built: BuiltSolver, budget: u64) {
    let run = match built {
        BuiltSolver::Built(run) => *run,
        BuiltSolver::Off => {
            state.runs.remove(&solver);
            state.failed.remove(&solver);
            return;
        }
        BuiltSolver::Failed(e) => {
            state.failed.insert(solver, e);
            return;
        }
    };
    let BuiltRun {
        built,
        moved,
        systems,
        hash,
    } = run;
    let hook = shape_hook(&built);
    match state.runs.get_mut(&solver) {
        Some(run) if run.sim.setup_hash() == hash => {
            let shows_the_same = run.scales == built.scales
                && run.moved == moved
                && run.followers == built.followers
                && run.systems == systems;
            run.scales = built.scales;
            run.moved = moved;
            run.followers = built.followers;
            run.systems = systems;
            run.problems = built.problems;
            state.failed.remove(&solver);
            if !shows_the_same {
                state.epoch = new_epoch();
            }
        }
        Some(run) => {
            let old = run.sim.setup().clone();
            let from = physics_adapter::first_track_change(&old, &built.setup)
                .unwrap_or(built.setup.settings.frame_start);
            state.epoch = new_epoch();
            run.sim.set_shape_hook(hook);
            match run.sim.update_setup(built.setup, from) {
                Ok(()) => {
                    run.scales = built.scales;
                    run.moved = moved;
                    run.followers = built.followers;
                    run.systems = systems;
                    run.problems = built.problems;
                    state.failed.remove(&solver);
                }
                Err(e) => {
                    state.failed.insert(solver, e.to_string());
                }
            }
        }
        None => {
            if let Some(path) = &state.loaded_from {
                physics_save::wait_for(path);
            }
            let sim = match &state.loaded_from {
                Some(path) if path.exists() => {
                    op::Simulation::load_within(path, solver, built.setup.clone(), budget)
                        .or_else(|_| op::Simulation::new(built.setup))
                }
                _ => op::Simulation::new(built.setup),
            };
            match sim {
                Ok(mut sim) => {
                    sim.set_shape_hook(hook);
                    state.epoch = new_epoch();
                    state.runs.insert(
                        solver,
                        SolverRun {
                            sim,
                            scales: built.scales,
                            moved,
                            followers: built.followers,
                            systems,
                            problems: built.problems,
                        },
                    );
                    state.failed.remove(&solver);
                }
                Err(e) => {
                    state.failed.insert(solver, e.to_string());
                }
            }
        }
    }
}

/// The hook that runs the Mesh Stacks of `built`'s reshaping bodies.
fn shape_hook(built: &physics_adapter::SolverSetup) -> Option<Arc<dyn op::reshape::ShapeHook>> {
    (!built.reshapes.is_empty()).then(|| Arc::new(built.reshapes.clone()) as _)
}

/// Live play: steps every solver whose `frame` is missing or stale to
/// it. Tells whether any stepped.
fn step_to(state: &mut State, frame: i64) -> bool {
    let mut stepped = false;
    let order = state.order.clone();
    for id in &order {
        let Some(run) = state.runs.get_mut(id) else {
            continue;
        };
        let s = &run.sim.setup().settings;
        let (start, end) = (i64::from(s.frame_start), i64::from(s.frame_end));
        if frame <= start {
            continue;
        }
        let frame = frame.min(end) as i32;
        if run.sim.frame_status(frame) != FrameStatus::Valid && !run.sim.stepping() {
            // A failed step leaves the frame missing; it shows its setup.
            let _ = run.sim.advance_to(frame, &AtomicBool::new(false), |_| {});
            stepped = true;
        }
    }
    stepped
}

/// What the shown simulation at `frame` is built from, but for the
/// world matrices (`shown_worlds` reads them for the items returned).
fn shown_key(state: &State, frame: i64) -> (ShownKey, Vec<u64>) {
    let mut key = ShownKey {
        epoch: state.epoch,
        ..ShownKey::default()
    };
    let mut items = Vec::new();
    for id in &state.order {
        let Some(run) = state.runs.get(id) else {
            continue;
        };
        let setup = run.sim.setup();
        let s = &setup.settings;
        let (start, end) = (i64::from(s.frame_start), i64::from(s.frame_end));
        let at = frame.min(end);
        let shown = (frame > start).then(|| (at, run.sim.frame_status(at as i32)));
        key.frames.push((*id, shown));
        items.extend(&run.systems);
        items.extend(setup.mpms.iter().map(|m| m.id.0));
        items.extend(setup.flips.iter().map(|f| f.id.0));
        items.extend(setup.whitewaters.iter().map(|w| w.id.0));
        items.extend(setup.worlds.iter().map(|w| w.id));
        items.extend(setup.smokes.iter().map(|s| s.id.0));
    }
    (key, items)
}

/// Where each of `items` stands in `scene` now (`ShownKey::worlds`).
fn shown_worlds(scene: &Scene, items: &[u64]) -> Vec<(u64, DMat4)> {
    items
        .iter()
        .filter_map(|&id| Some((id, scene.world_matrix(id).ok()?)))
        .collect()
}

/// The poses `state`'s caches show at `frame`.
fn poses_at(state: &State, frame: i64) -> BTreeMap<u64, DMat4> {
    let mut out = BTreeMap::new();
    for id in &state.order {
        let Some(run) = state.runs.get(id) else {
            continue;
        };
        let s = &run.sim.setup().settings;
        let (start, end) = (i64::from(s.frame_start), i64::from(s.frame_end));
        if frame <= start {
            continue;
        }
        run_poses(run, frame.min(end), &mut out);
    }
    out
}

/// The world matrices of `run`'s moved bodies and the items riding on
/// them at `frame`, added to `out`; nothing where the frame isn't cached.
fn run_poses(run: &SolverRun, frame: i64, out: &mut BTreeMap<u64, DMat4>) {
    let Some(view) = run.sim.frame_bodies(frame as i32) else {
        return;
    };
    for &id in &run.moved {
        if let (Some(state), Some(scale)) = (view.state.body(op::BodyId(id)), run.scales.get(&id)) {
            out.insert(id, physics_adapter::world_from_pose(&state.pose, *scale));
        }
    }
    for &(item, body, local) in &run.followers {
        if !run.moved.contains(&body) {
            continue;
        }
        if let Some(state) = view.state.body(op::BodyId(body)) {
            let unscaled = physics_adapter::world_from_pose(&state.pose, DVec3::ONE);
            out.insert(item, unscaled * local);
        }
    }
}

/// How what `state` shows at `frame` moves around it (physics_motion.rs):
/// bodies' places a frame before and after, cloth velocities, and each
/// shown item's simulated seconds per frame. Nothing for a solver at or
/// before its start (nothing shown) or after its end (held still).
fn motion_at(state: &State, frame: i64) -> MotionParts {
    let mut parts = MotionParts {
        frame,
        ..Default::default()
    };
    for id in &state.order {
        let Some(run) = state.runs.get(id) else {
            continue;
        };
        let s = &run.sim.setup().settings;
        let (start, end) = (i64::from(s.frame_start), i64::from(s.frame_end));
        if frame <= start || frame > end {
            continue;
        }
        let (mut before, mut after) = (BTreeMap::new(), BTreeMap::new());
        run_poses(run, frame - 1, &mut before);
        if frame < end {
            run_poses(run, frame + 1, &mut after);
        }
        let posed = (run.moved.iter()).chain(run.followers.iter().map(|(item, _, _)| item));
        for &item in posed {
            let steps = BodySteps {
                before: before.get(&item).copied(),
                after: after.get(&item).copied(),
            };
            if steps.before.is_some() || steps.after.is_some() {
                parts.bodies.insert(item, steps);
            }
        }
        let seconds = s.frame_rate.frame_seconds();
        let Some(view) = run.sim.frame(frame as i32) else {
            continue;
        };
        let v3 = |v: &op::Vec3| DVec3::from_array(v.map(f64::from));
        for c in &view.state.cloths {
            let n = surface_points(run, c);
            let velocities = c.velocities[..n].iter().map(v3).collect();
            parts.cloth.insert(c.cloth.0, Arc::new(velocities));
            parts.seconds.insert(c.cloth.0, seconds);
        }
        let points = (run.systems.iter().copied())
            .chain(view.state.mpms.iter().map(|m| m.mpm.0))
            .chain(view.state.flips.iter().map(|f| f.flip.0))
            .chain(view.state.whitewaters.iter().map(|w| w.whitewater.0));
        for item in points {
            parts.seconds.insert(item, seconds);
        }
    }
    parts
}

/// Points by item: the shown ones and the held ones.
type PointsAt = (BTreeMap<u64, Arc<PointData>>, BTreeMap<u64, Arc<PointData>>);

/// Every system's particles at `frame` ([`points_at`], [`continua_at`]),
/// and, while `scene` has a Particle Surface, the start-frame particles
/// of the solvers that haven't started, which it wraps then (#2517).
fn particles_at(state: &State, frame: i64, kinds: &[(u64, [bool; 3])], scene: &Scene) -> PointsAt {
    let mut shown = points_at(state, frame, false);
    continua_at(state, (frame, false), kinds, &mut shown);
    let mut held = BTreeMap::new();
    if scene.particle_surfaces().next().is_some() {
        held = points_at(state, frame, true);
        continua_at(state, (frame, true), kinds, &mut held);
    }
    (shown, held)
}

/// [`particles_at`]'s points with each item's world matrix in `scene` now.
fn particle_points(scene: &Scene, (shown, held): PointsAt) -> ParticlePoints {
    let placed = |points: BTreeMap<u64, Arc<PointData>>| {
        (points.into_iter())
            .filter_map(|(id, data)| Some((id, (data, scene.world_matrix(id).ok()?))))
            .collect()
    };
    ParticlePoints::new(placed(shown)).with_held(placed(held))
}

/// Which cached frame of a solver from `start` to `end` shows `frame`:
/// the frame itself (at most `end`) after the start, none at or before
/// it. `held` asks the other way round: the start frame, kept for a
/// Particle Surface while the solver hasn't started
/// ([`ParticlePoints::held`]), none after it.
fn frame_to_read(frame: i64, (start, end): (i32, i32), held: bool) -> Option<i32> {
    let (from, to) = (i64::from(start), i64::from(end));
    match (held, frame > from) {
        (false, true) => Some(frame.min(to) as i32),
        (true, false) => Some(start),
        _ => None,
    }
}

/// The particles `state`'s caches hold at `frame`, by Particles item:
/// none (an empty list) at or before a solver's start or where the frame
/// isn't simulated yet. With `held`, only the solvers that haven't
/// started, with their start frame's particles ([`frame_to_read`]).
fn points_at(state: &State, frame: i64, held: bool) -> BTreeMap<u64, Arc<PointData>> {
    let mut out = BTreeMap::new();
    for id in &state.order {
        let Some(run) = state.runs.get(id) else {
            continue;
        };
        let s = &run.sim.setup().settings;
        let read = frame_to_read(frame, (s.frame_start, s.frame_end), held);
        if held && read.is_none() {
            continue;
        }
        let view = read.and_then(|f| run.sim.frame(f));
        for &system in &run.systems {
            let prototypes = run
                .sim
                .setup()
                .particles
                .iter()
                .find(|p| p.id.0 == system)
                .map_or(1, |p| p.prototypes);
            let data = view
                .and_then(|v| {
                    v.state
                        .particles
                        .iter()
                        .find(|p| p.system == op::ParticleSystemId(system))
                })
                .map_or_else(
                    || PointData {
                        prototypes,
                        ..PointData::default()
                    },
                    |p| point_data(p, prototypes),
                );
            out.insert(system, Arc::new(data));
        }
    }
    out
}

/// Every simulated cloth's points (world) at `frame`, by cloth item, and
/// where it is cut (burnt points, torn springs). Nothing before a
/// solver's first stepped frame: the mesh shows itself.
type ClothAt = (
    BTreeMap<u64, Arc<Vec<DVec3>>>,
    BTreeMap<u64, Arc<crate::physics_cloth::ClothCut>>,
);
/// Every reshaped body's simulated shape at `frame` from the caches, with
/// the body's scale.
fn shapes_at(state: &State, frame: i64) -> Vec<(u64, op::reshape::BodyShape, DVec3)> {
    let mut out = Vec::new();
    for id in &state.order {
        let Some(run) = state.runs.get(id) else {
            continue;
        };
        let s = &run.sim.setup().settings;
        let (start, end) = (i64::from(s.frame_start), i64::from(s.frame_end));
        if frame <= start {
            continue;
        }
        let Some(view) = run.sim.frame(frame.min(end) as i32) else {
            continue;
        };
        for shape in &view.state.shapes {
            let scale = run.scales.get(&shape.body.0).copied().unwrap_or(DVec3::ONE);
            out.push((shape.body.0, shape.shape.clone(), scale));
        }
    }
    out
}

/// The shapes from [`shapes_at`] as their items' meshes.
fn shown_shapes(
    scene: &Scene,
    shapes: Vec<(u64, op::reshape::BodyShape, DVec3)>,
    worlds: Vec<crate::physics::physics_world_shown::WorldMesh>,
) -> crate::physics::physics_shown::BodyShapes {
    // The worlds' first: a reshaped body's own shape wins.
    let mut meshes = crate::physics::physics_world_shown::shown_meshes(scene, worlds);
    let shapes = (shapes.into_iter()).filter_map(|(id, shape, scale)| {
        let item = scene.item(id)?;
        let mesh = crate::physics::physics_reshape::shown_mesh(&shape, scale, item);
        Some((id, Arc::new(mesh)))
    });
    meshes.extend(shapes);
    crate::physics::physics_shown::BodyShapes::new(meshes)
}

/// How many of cloth `c`'s points are its mesh's: all but a solid's
/// interior points, which the solver adds after them.
fn surface_points(run: &SolverRun, c: &op::ClothFrame) -> usize {
    let setup = run.sim.setup();
    let desc = setup.cloths.iter().find(|d| d.id == c.cloth);
    desc.map_or(c.positions.len(), |d| d.points.len())
        .min(c.positions.len())
        .min(c.velocities.len())
}

fn cloth_at(state: &State, frame: i64) -> ClothAt {
    let mut out: ClothAt = Default::default();
    for id in &state.order {
        let Some(run) = state.runs.get(id) else {
            continue;
        };
        let s = &run.sim.setup().settings;
        let (start, end) = (i64::from(s.frame_start), i64::from(s.frame_end));
        if frame <= start {
            continue;
        }
        let Some(view) = run.sim.frame(frame.min(end) as i32) else {
            continue;
        };
        for c in &view.state.cloths {
            // A solid's interior points come after the mesh's: not shown.
            let n = surface_points(run, c);
            let points = c.positions[..n]
                .iter()
                .map(|p| DVec3::from_array(p.map(f64::from)))
                .collect();
            out.0.insert(c.cloth.0, Arc::new(points));
            let mut burnt = c.removed();
            burnt.truncate(n);
            let torn: Vec<[u32; 2]> = (c.torn.iter())
                .filter(|t| (t[1] as usize) < n)
                .copied()
                .collect();
            if burnt.iter().any(|&b| b) || !torn.is_empty() {
                let cut = crate::physics_cloth::ClothCut { burnt, torn };
                out.1.insert(c.cloth.0, Arc::new(cut));
            }
        }
    }
    out
}

/// The kinds each whitewater of `scene` that hides one shows.
fn shown_kinds(scene: &Scene) -> Vec<(u64, [bool; 3])> {
    (scene.whitewaters())
        .filter_map(|i| Some((i.id, i.whitewater()?.shown)))
        .filter(|(_, shown)| *shown != [true; 3])
        .collect()
}

/// Every simulated material body's points (sand, snow, soil: MPM; liquid:
/// FLIP) and every whitewater's at `frame`, by item, added to `out`; a
/// whitewater in `kinds` only with the kinds it shows. Nothing before a
/// solver's first stepped frame: the mesh shows itself until then. With
/// `held`, only the solvers that haven't started, at their start frame
/// ([`frame_to_read`]).
fn continua_at(
    state: &State,
    (frame, held): (i64, bool),
    kinds: &[(u64, [bool; 3])],
    out: &mut BTreeMap<u64, Arc<PointData>>,
) {
    let v3 = |v: &op::Vec3| DVec3::from_array(v.map(f64::from));
    let data = |ids: Vec<u64>, positions: &[op::Vec3], velocities: &[op::Vec3]| {
        let n = positions.len();
        PointData {
            ids,
            positions: positions.iter().map(v3).collect(),
            orientations: Vec::new(),
            sizes: vec![1.0; n],
            members: vec![0; n],
            prototypes: 1,
            velocities: velocities.iter().map(v3).collect(),
            values: Vec::new(),
        }
    };
    for id in &state.order {
        let Some(run) = state.runs.get(id) else {
            continue;
        };
        let s = &run.sim.setup().settings;
        let read = frame_to_read(frame, (s.frame_start, s.frame_end), held);
        let Some(view) = read.and_then(|f| run.sim.frame(f)) else {
            continue;
        };
        for m in &view.state.mpms {
            let ids = m.ids.iter().map(|&i| u64::from(i)).collect();
            let mut points = data(ids, &m.positions, &m.velocities);
            crate::physics_point_values::apply(&mut points, &m.values);
            out.insert(m.mpm.0, Arc::new(points));
        }
        for f in &view.state.flips {
            let (ids, positions, velocities) = with_interior(f);
            let mut points = data(ids, &positions, &velocities);
            points.values = liquid_values(&f.values, points.len());
            out.insert(f.flip.0, Arc::new(points));
        }
        for w in &view.state.whitewaters {
            let mut points = data(w.ids.clone(), &w.positions, &w.velocities);
            // Which kind each is, for a Replicator: 0 spray, 1 foam,
            // 2 bubble (physics_whitewater.rs).
            let member = |k: &op::WhitewaterKind| match k {
                op::WhitewaterKind::Spray => 0,
                op::WhitewaterKind::Foam => 1,
                op::WhitewaterKind::Bubble => 2,
            };
            points.members = w.kinds.iter().map(member).collect();
            points.prototypes = crate::physics::physics_whitewater::KINDS;
            // Its simulation values as weight maps, like the particles'.
            crate::physics_point_values::apply(&mut points, &w.values);
            // `kind` on every point, so Only Where can pick a kind even
            // when nothing in the simulation read it.
            if !points
                .values
                .iter()
                .any(|(name, _)| name == op::WHITEWATER_KIND)
            {
                let kinds = points.members.iter().map(|&m| m as f32).collect();
                points.values.push((op::WHITEWATER_KIND.to_owned(), kinds));
                points.values.sort_by(|a, b| a.0.cmp(&b.0));
            }
            if let Some((_, shown)) = kinds.iter().find(|(id, _)| *id == w.whitewater.0) {
                // By the kind, whatever `member` a rule picked.
                let keep: Vec<bool> = w.kinds.iter().map(|k| shown[member(k) as usize]).collect();
                keep_points(&mut points, &keep);
            }
            out.insert(w.whitewater.0, Arc::new(points));
        }
        // A registered world's points, world space (physics_world.rs).
        for w in &view.state.worlds {
            let Some(p) = &w.points else {
                continue;
            };
            let mut points = data(p.ids.clone(), &p.positions, &p.velocities);
            crate::physics_point_values::apply(&mut points, &p.values);
            out.insert(w.id, Arc::new(points));
        }
    }
}

/// Every registered world's meshes at `frame`, by the item each shows on
/// (physics_world_shown.rs). Nothing before a solver's first stepped
/// frame.
fn world_meshes_at(
    state: &State,
    frame: i64,
) -> Vec<crate::physics::physics_world_shown::WorldMesh> {
    let mut out = Vec::new();
    for id in &state.order {
        let Some(run) = state.runs.get(id) else {
            continue;
        };
        let s = &run.sim.setup().settings;
        let (start, end) = (i64::from(s.frame_start), i64::from(s.frame_end));
        if frame <= start {
            continue;
        }
        if let Some(view) = run.sim.frame(frame.min(end) as i32) {
            out.extend(crate::physics::physics_world_shown::world_meshes(
                &view.state.worlds,
            ));
        }
    }
    out
}

/// Keeps the points of `data` that `keep` holds true for, in order.
fn keep_points(data: &mut PointData, keep: &[bool]) {
    fn of<T>(list: &mut Vec<T>, keep: &[bool]) {
        if list.len() != keep.len() {
            return;
        }
        let mut at = 0;
        list.retain(|_| {
            at += 1;
            keep[at - 1]
        });
    }
    of(&mut data.ids, keep);
    of(&mut data.positions, keep);
    of(&mut data.orientations, keep);
    of(&mut data.sizes, keep);
    of(&mut data.members, keep);
    of(&mut data.velocities, keep);
    for (_, v) in &mut data.values {
        of(v, keep);
    }
}

/// A liquid's values for its shown points, sorted by name: the
/// particles' own, then for each stand-in point of the deep liquid
/// (`with_interior`) the particles' mean, which the deep liquid holds on
/// average. Only for reading (Color By): a liquid's `scale` doesn't size
/// its points.
fn liquid_values(values: &op::values::Values, shown: usize) -> Vec<(String, Vec<f32>)> {
    let mut out: Vec<(String, Vec<f32>)> = (values.channels.iter())
        .filter(|c| !c.data.is_empty() && c.data.len() <= shown)
        .map(|c| {
            let mean = c.data.iter().map(|&v| f64::from(v)).sum::<f64>() / c.data.len() as f64;
            let mut data = c.data.clone();
            data.resize(shown, mean as f32);
            (c.name.clone(), data)
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Marks the stand-in points of a narrow band's deep liquid, whose ids
/// can't meet a particle's (those count up from 0).
const INTERIOR_ID: u64 = 1 << 63;

/// A liquid's particles and, under a narrow band, eight points in each deep
/// voxel (at the centres of its eighths, as a full voxel's particles sit
/// on average), so the display and the meshers see the liquid whole and
/// not hollow under the band. A deep voxel's points take the velocity
/// stored on its lower faces.
fn with_interior(f: &op::FlipFrame) -> (Vec<u64>, Vec<op::Vec3>, Vec<op::Vec3>) {
    let (mut ids, mut positions, mut velocities) =
        (f.ids.clone(), f.positions.clone(), f.velocities.clone());
    let quarter = 0.25 * f.voxel_size;
    for cell in &f.interior {
        let c = f.interior_centre(cell);
        for k in 0..8u64 {
            let side = |a: u64| if k >> a & 1 == 1 { quarter } else { -quarter };
            ids.push(INTERIOR_ID | u64::from(cell.cell) << 3 | k);
            positions.push([c[0] + side(0), c[1] + side(1), c[2] + side(2)]);
            velocities.push(cell.velocity);
        }
    }
    (ids, positions, velocities)
}

/// Where `smoke_at` writes frames simulated with an older setup, inside
/// the current setup's folder (#1931).
const STALE_FOLDER: &str = "stale";

/// Every simulated Smoke Domain's file at `frame`, by domain item: the
/// frame is written as a `.vdb` file the first time it is shown. Nothing
/// before a solver's first stepped frame.
fn smoke_at(
    runtime: &PhysicsRuntime,
    state: &mut State,
    scene: &Scene,
    frame: i64,
) -> BTreeMap<u64, PathBuf> {
    let mut out = BTreeMap::new();
    let mut dirs = Vec::new();
    for id in &state.order {
        let Some(run) = state.runs.get(id) else {
            continue;
        };
        let s = &run.sim.setup().settings;
        let (start, end) = (i64::from(s.frame_start), i64::from(s.frame_end));
        if frame <= start {
            continue;
        }
        let shown = frame.min(end) as i32;
        let Some(view) = run.sim.frame(shown) else {
            continue;
        };
        for smoke in &view.state.smokes {
            let domain = smoke.smoke.0;
            let Ok(world) = scene.world_matrix(domain) else {
                continue;
            };
            let folder = crate::physics_smoke_output::runtime_folder(run.sim.setup_hash(), domain);
            // A stale frame was simulated with an older setup: in the
            // current setup's folder its file would stand for that setup's
            // frame, and Simulate (which writes only missing files) kept
            // the old smoke there. So it goes in a folder of its own.
            let frames = if view.status == FrameStatus::Stale {
                folder.join(STALE_FOLDER)
            } else {
                folder.clone()
            };
            let path = crate::physics_smoke_output::frame_file(&frames, "smoke", shown);
            let origin = world.transform_point3(DVec3::ZERO);
            if path.exists()
                || crate::physics_smoke_output::write_frame(smoke, origin, &path).is_ok()
            {
                let source = runtime.smoke_source(run.sim.setup_hash(), domain, shown, origin);
                crate::volume_memory::serve(path.clone(), source);
                out.insert(domain, path);
            }
            dirs.push((domain, folder));
        }
    }
    for (domain, folder) in dirs {
        if let Some(old) = state.smoke_dirs.insert(domain, folder.clone())
            && old != folder
        {
            // A setup change made a new run: its old frames are stale.
            crate::volume_memory::forget_folder(&old);
            let _ = std::fs::remove_dir_all(old);
        }
    }
    out
}

fn point_data(p: &op::ParticleFrame, prototypes: u32) -> PointData {
    let v3 = |v: &op::Vec3| DVec3::from_array(v.map(f64::from));
    let mut data = PointData {
        ids: p.ids.clone(),
        positions: p.positions.iter().map(v3).collect(),
        orientations: p
            .orientations
            .iter()
            .map(|q| glam::DQuat::from_array(q.map(f64::from)).normalize())
            .collect(),
        sizes: p.scales.iter().map(|&s| f64::from(s)).collect(),
        members: p.prototypes.clone(),
        prototypes,
        velocities: p.velocities.iter().map(v3).collect(),
        values: Vec::new(),
    };
    crate::physics_point_values::apply(&mut data, &p.values);
    data
}

impl Editor {
    /// Builds every solver's setup again when the document changed since
    /// the last time; cheap when it didn't. With
    /// `PhysicsRuntime::build_in_background` on, a build that takes long
    /// goes to the build thread and this returns at once: the caches
    /// follow when it is through (`PhysicsRuntime::building`). What needs
    /// the setups of the document as it is now calls `physics_sync_now`.
    pub fn physics_sync(&mut self) {
        let runtime = self.physics.clone();
        let b = &runtime.building;
        let limit = b.slow_micros.load(Ordering::Relaxed);
        let slow = b.last_micros.load(Ordering::Relaxed) >= limit;
        if limit == NEVER || !(slow || b.thread.busy()) {
            return self.physics_sync_now();
        }
        let fp = fingerprint(self);
        let mut asked = b.asked.lock().unwrap_or_else(|e| e.into_inner());
        if *asked == Some(fp) {
            return;
        }
        if !b.thread.busy() && runtime.try_lock().is_some_and(|s| s.seen == Some(fp)) {
            return;
        }
        let mut scene = Box::new(self.scene.clone());
        // The setup is read without the shown simulation.
        scene.physics_poses = Default::default();
        surface_stacks(self, &mut scene);
        let job = BuildJob {
            scene_number: b.scene.load(Ordering::Relaxed),
            fp,
            scene,
        };
        let worker = runtime.clone();
        if b.thread
            .hand_over(job, move |job| worker.build(job))
            .is_ok()
        {
            *asked = Some(fp);
            return;
        }
        drop(asked);
        self.physics_sync_now();
    }

    /// `physics_sync` on this thread, whatever `build_in_background`
    /// says: a build on the build thread is waited for first, so on
    /// return the caches are of the document as it is now. Not while a
    /// Simulate's worker steps a frame; the next call looks again.
    pub fn physics_sync_now(&mut self) {
        let fp = fingerprint(self);
        let runtime = self.physics.clone();
        runtime.building.thread.wait_idle();
        // A worker is stepping: the next redraw looks again.
        let Some(mut state) = runtime.try_lock() else {
            return;
        };
        if state.seen == Some(fp) {
            return;
        }
        let started = std::time::Instant::now();
        let built = match surface_stack_meshes(self, &self.scene) {
            None => build_all(&self.scene),
            Some(meshes) => {
                let mut scene = self.scene.clone();
                put_meshes(&mut scene, meshes);
                build_all(&scene)
            }
        };
        apply_all(&mut state, fp, built, runtime.budget());
        runtime.share_budget(&mut state);
        drop(state);
        let b = &runtime.building;
        let micros = started.elapsed().as_micros().min(u128::from(NEVER - 1));
        b.last_micros.store(micros as u64, Ordering::Relaxed);
        *b.asked.lock().unwrap_or_else(|e| e.into_inner()) = None;
        runtime.bump();
    }

    /// Shows the simulated poses of the current frame (`Scene::physics_poses`).
    /// With `step` (live play), a frame not simulated yet is simulated
    /// first; otherwise only the cache is read. What is shown is built
    /// again only when what it is made from changed (physics_shown.rs):
    /// a Simulate's worker calls for this after every frame it steps.
    pub fn physics_show_current(&mut self, step: bool) {
        self.physics_sync();
        let frame = self.scene.time.current_frame();
        let runtime = self.physics.clone();
        // While a worker steps a frame, what is shown stays; the window
        // asks again once the frame is done (the revision moves).
        let Some(mut state) = runtime.try_lock() else {
            return;
        };
        if state.runs.is_empty()
            && self.scene.physics_poses.is_empty()
            && self.scene.particle_points.is_empty()
            && self.scene.cloth_points.is_empty()
            && self.scene.body_shapes.is_empty()
            && self.scene.water_wakes.is_empty()
            && self.scene.smoke_files.is_empty()
        {
            return;
        }
        // A Simulate that runs steps the frames; play waits for them.
        if step && !runtime.simulating() && step_to(&mut state, frame) {
            runtime.bump();
        }
        let (mut key, items) = shown_key(&state, frame);
        key.worlds = shown_worlds(&self.scene, &items);
        key.kinds = shown_kinds(&self.scene);
        if self.scene.physics_shown.shows(&key, &self.scene) {
            return;
        }
        let poses = poses_at(&state, frame);
        let points = particles_at(&state, frame, &key.kinds, &self.scene);
        let cloth = cloth_at(&state, frame);
        let motion = motion_at(&state, frame);
        let shapes = shapes_at(&state, frame);
        let world_meshes = world_meshes_at(&state, frame);
        let wakes = crate::physics::physics_water_adapter::wakes_at(
            state
                .order
                .iter()
                .filter_map(|id| state.runs.get(id))
                .map(|r| &r.sim),
            frame,
        );
        let smoke = smoke_at(&runtime, &mut state, &self.scene, frame);
        state.trim();
        drop(state);
        self.scene.physics_poses = PhysicsPoses::new(poses);
        self.scene.physics_motion = PhysicsMotion::new(motion);
        // Each system's points in its item's space, for the world matrix
        // it has now (bodies already in their simulated place).
        self.scene.particle_points = particle_points(&self.scene, points);
        self.scene.cloth_points = crate::physics_cloth::ClothPoints::with_cuts(cloth.0, cloth.1);
        self.scene.smoke_files = crate::physics_smoke::SmokeFiles::new(smoke);
        self.scene.body_shapes = shown_shapes(&self.scene, shapes, world_meshes);
        self.scene.water_wakes = wakes;
        // The items' places with the bodies where they were just put.
        key.worlds = shown_worlds(&self.scene, &items);
        self.scene.physics_shown = PhysicsShown::of(key, &self.scene);
        self.revision = self.revision.wrapping_add(1);
    }

    /// The simulated particles of `frame` from the caches, as
    /// `physics_show_current` would show them; see
    /// [`PhysicsRuntime::points_at_frame`].
    pub fn physics_points_at(&self, frame: i64) -> Option<ParticlePoints> {
        self.physics.points_at_frame(&self.scene, frame)
    }

    /// The constraint items broken by the current frame, from the caches
    /// (only frames already simulated count).
    pub fn physics_broken_constraints(&self) -> Vec<u64> {
        let frame = self.scene.time.current_frame();
        let Some(state) = self.physics.try_lock() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for run in state.runs.values() {
            let s = &run.sim.setup().settings;
            if frame <= i64::from(s.frame_start) {
                continue;
            }
            let at = frame.min(i64::from(s.frame_end)) as i32;
            if let Some(view) = run.sim.frame_bodies(at) {
                out.extend(view.state.broken.iter().map(|c| c.0));
            }
        }
        out.sort_unstable();
        out
    }

    /// The box each material body is simulated in (world space, min and
    /// max corner), by item: its Domain rows, with an automatic box
    /// reaching down to the ground below it.
    pub fn physics_material_domains(&self) -> BTreeMap<u64, [DVec3; 2]> {
        let Some(state) = self.physics.try_lock() else {
            return self.physics.last_read().domains.clone();
        };
        let corners =
            |lo: op::Vec3, hi: op::Vec3| [lo, hi].map(|p| glam::Vec3::from_array(p).as_dvec3());
        let mut out = BTreeMap::new();
        for run in state.runs.values() {
            let setup = run.sim.setup();
            let mpms = setup.mpms.iter();
            out.extend(mpms.map(|m| (m.id.0, corners(m.domain_min, m.domain_max))));
            let flips = setup.flips.iter();
            out.extend(flips.map(|f| (f.id.0, corners(f.domain_min, f.domain_max))));
        }
        self.physics.last_read().domains = out.clone();
        out
    }

    /// World item `item`'s frame `frame` from its solver's cache
    /// (physics_world.rs): what a panel or a tool reads of a world beyond
    /// what the item shows, such as its grids. `None` when the frame isn't
    /// cached or the runtime is busy stepping.
    pub fn physics_world_frame(
        &self,
        item: u64,
        frame: i64,
    ) -> Option<op::solver_world::WorldFrame> {
        let state = self.physics.try_lock()?;
        for run in state.runs.values() {
            let frame = i32::try_from(frame).ok()?;
            let Some(view) = run.sim.frame(frame) else {
                continue;
            };
            if let Some(w) = view.state.worlds.iter().find(|w| w.id == item) {
                return Some(w.clone());
            }
        }
        None
    }

    /// The physics runtime's revision: changes whenever a cache does.
    pub fn physics_revision(&self) -> u64 {
        self.physics.revision()
    }

    /// Each solver's cache for the timeline (solvers that simulate only).
    pub fn physics_cache_bars(&self) -> Vec<CacheBar> {
        let Some(state) = self.physics.try_lock() else {
            return self.physics.last_read().bars.clone();
        };
        let bars: Vec<CacheBar> = state
            .runs
            .iter()
            .map(|(&solver, run)| {
                let status = run.sim.cache_status();
                CacheBar {
                    solver,
                    start: i64::from(status.frame_start),
                    frames: status.frames,
                }
            })
            .collect();
        self.physics.last_read().bars = bars.clone();
        bars
    }

    /// Whether every solver has frame `frame` simulated (or doesn't reach
    /// it): live play waits for a worker until it is. `false` while the
    /// worker is stepping, and while the build thread builds the setups
    /// of a change: the caches are of the document before it until then.
    pub fn physics_ready_at(&self, frame: i64) -> bool {
        if self.physics.building() {
            return false;
        }
        let Some(state) = self.physics.try_lock() else {
            return false;
        };
        state.runs.values().all(|run| {
            let s = &run.sim.setup().settings;
            let (start, end) = (i64::from(s.frame_start), i64::from(s.frame_end));
            // One frame's status, not the whole range's: play asks every
            // frame, and building the range each time made it quadratic.
            frame <= start || run.sim.frame_status(frame.min(end) as i32) == FrameStatus::Valid
        })
    }

    /// Every event in the simulated frames of every solver (impacts of at
    /// least `min_impulse` N·s, broken constraints), by solver and frame.
    pub fn physics_events(&self, min_impulse: f64) -> Vec<PhysicsEvent> {
        let revision = self.physics.revision();
        let Some(mut state) = self.physics.try_lock() else {
            return self.physics.last_read().events.clone();
        };
        if let Some((min, rev, events)) = &state.events
            && *min == min_impulse
            && *rev == revision
        {
            return events.clone();
        }
        let mut out = Vec::new();
        let State {
            runs, event_scan, ..
        } = &mut *state;
        event_scan.keep(min_impulse, |solver| runs.contains_key(&solver));
        for (&solver, run) in runs.iter() {
            let s = &run.sim.setup().settings;
            event_scan.solver(
                solver,
                run.sim.setup_hash(),
                s.frame_start + 1..=s.frame_end,
                |frame| run.sim.frame_stamp(frame),
                |frame| frame_events(solver, &run.sim, frame, min_impulse),
                &mut out,
            );
        }
        state.events = Some((min_impulse, revision, out.clone()));
        self.physics.last_read().events = out.clone();
        out
    }

    /// What keeps bodies out of a solver (bad shapes, a setup the solver
    /// refused), for its panel.
    pub fn physics_problems(&self, solver: u64) -> Vec<String> {
        let Some(state) = self.physics.try_lock() else {
            return Vec::new();
        };
        let mut out: Vec<String> = state.failed.get(&solver).cloned().into_iter().collect();
        if let Some(run) = state.runs.get(&solver) {
            out.extend(run.problems.iter().cloned());
            let full = run
                .sim
                .cache_problem()
                .map(|why| format!("The cache can't move frames out of memory to its file: {why}"));
            out.extend(full);
        }
        out
    }

    /// `operandi.physics.query`'s cache part for one solver.
    pub(crate) fn physics_cache_summary(&self, solver: u64) -> serde_json::Value {
        // A script reads the caches as the last sync left them, also when
        // the build thread is still putting that sync's setups in.
        self.physics.building.thread.wait_idle();
        let state = self.physics.lock();
        match state.runs.get(&solver) {
            Some(run) => {
                let status = run.sim.cache_status();
                let count = |s: FrameStatus| status.frames.iter().filter(|&&f| f == s).count();
                serde_json::json!({
                    "valid": count(FrameStatus::Valid),
                    "stale": count(FrameStatus::Stale),
                    "missing": count(FrameStatus::Missing),
                    "bodies": run.sim.setup().bodies.len(),
                    "problems": run.problems,
                })
            }
            None => serde_json::json!({
                "problems": state.failed.get(&solver).cloned().into_iter().collect::<Vec<_>>(),
            }),
        }
    }

    /// `operandi.physics.simulate` without a window: every solver to
    /// `to` (default its last frame), on this thread.
    pub(crate) fn physics_simulate_headless(&mut self, to: Option<i64>) -> Result<()> {
        self.physics_sync_now();
        let job = self.physics_job(to)?;
        job.run(&AtomicBool::new(false), |_| {})?;
        self.physics_show_current(false);
        Ok(())
    }

    /// A job that simulates every solver to `to` (default each one's last
    /// frame): the app runs it on a worker thread, scripts on theirs.
    pub fn physics_job(&mut self, to: Option<i64>) -> Result<SimulateJob> {
        self.physics_sync_now();
        let state = self.physics.lock();
        if let Some(problem) = state.failed.values().next() {
            return Err(problem.clone());
        }
        if state.runs.is_empty() {
            return Err("Nothing to simulate: make some items dynamic first".into());
        }
        let targets = state
            .order
            .iter()
            .filter_map(|id| state.runs.get(id).map(|run| (*id, run)))
            .map(|(id, run)| {
                let s = &run.sim.setup().settings;
                let end = to.map_or(s.frame_end, |t| {
                    t.clamp(s.frame_start.into(), s.frame_end.into()) as i32
                });
                (id, end)
            })
            .collect();
        let smoke_origins = self
            .scene
            .smoke_domains()
            .filter_map(|d| {
                let world = self.scene.world_matrix(d.id).ok()?;
                Some((d.id, world.transform_point3(DVec3::ZERO)))
            })
            .collect();
        Ok(SimulateJob {
            ends: self.physics.ends.load(Ordering::Relaxed),
            runtime: self.physics.clone(),
            targets,
            smoke_origins,
        })
    }

    /// `operandi.physics.smoke.export`: every simulated frame of the
    /// Smoke Domains `items` (all when empty) as `.vdb` files in
    /// `folder/<domain name>/<domain name>.0042.vdb`. Returns how many
    /// files it wrote.
    pub fn physics_export_smoke(&mut self, folder: &Path, items: &[u64]) -> Result<usize> {
        self.physics_sync_now();
        let domains: Vec<(u64, String)> = self
            .scene
            .smoke_domains()
            .filter(|i| items.is_empty() || items.contains(&i.id))
            .map(|i| (i.id, i.name.clone()))
            .collect();
        if domains.is_empty() {
            return Err("Select a Smoke Domain".into());
        }
        let mut state = self.physics.lock();
        let mut written = 0;
        for id in state.order.clone() {
            let Some(run) = state.runs.get_mut(&id) else {
                continue;
            };
            let (first, last) = {
                let s = &run.sim.setup().settings;
                (s.frame_start + 1, s.frame_end)
            };
            for frame in first..=last {
                // Each frame's voxels leave memory again once written.
                run.sim.trim_cache();
                let Some(view) = run.sim.frame(frame) else {
                    continue;
                };
                for smoke in &view.state.smokes {
                    let Some((domain, name)) = domains.iter().find(|(d, _)| *d == smoke.smoke.0)
                    else {
                        continue;
                    };
                    let world = self.scene.world_matrix(*domain)?;
                    let stem = crate::render_passes::safe_file_part(name);
                    let path =
                        crate::physics_smoke_output::frame_file(&folder.join(&stem), &stem, frame);
                    let origin = world.transform_point3(DVec3::ZERO);
                    crate::physics_smoke_output::write_frame(smoke, origin, &path)?;
                    written += 1;
                }
            }
        }
        if written == 0 {
            return Err("Simulate the smoke first: no frame is simulated yet".into());
        }
        Ok(written)
    }

    /// `operandi.physics.clearCache`: every frame of every solver is
    /// missing again. A Simulate that runs ends, and the frame it is
    /// stepping is given up: it would only simulate the range again.
    pub(crate) fn physics_clear_cache(&mut self) -> Result<()> {
        self.physics_sync_now();
        let runtime = self.physics.clone();
        runtime.end_jobs();
        let mut state = runtime.lock();
        state.epoch = new_epoch();
        for run in state.runs.values_mut() {
            let hook = run.sim.shape_hook();
            run.sim = op::Simulation::new(run.sim.setup().clone()).map_err(|e| e.to_string())?;
            run.sim.set_shape_hook(hook);
        }
        state.loaded_from = None;
        drop(state);
        runtime.bump();
        self.physics_show_current(false);
        Ok(())
    }

    /// Writes every solver's cache to `<scene>.opsim` beside `scene_path`
    /// (or removes a stale file when nothing is cached). Returns a warning
    /// when the file is very large. With `save_in_background` the file
    /// is written on the save thread and this returns `None` at once.
    pub fn physics_save_cache(&self, scene_path: &Path) -> Result<Option<String>> {
        let path = cache_path(scene_path);
        let state = self.physics.lock();
        // The start frame is the setup itself, always there; only simulated
        // frames are worth a file.
        let has_frames = state.runs.values().any(|r| {
            let status = r.sim.cache_status();
            status
                .frames
                .iter()
                .skip(1)
                .any(|&f| f != FrameStatus::Missing)
        });
        // Written from copies of the caches, a frame at a time, with the
        // state free: a worker steps on and the window reads meanwhile.
        // Without frames the file of an earlier save goes instead.
        let blocks: Vec<op::opsim::SolverBlock> = match has_frames {
            true => (state.runs.iter().map(|(&id, run)| run.sim.block(id))).collect(),
            false => Vec::new(),
        };
        drop(state);
        if self.physics.saves_in_background.load(Ordering::Relaxed) {
            physics_save::write_in_background(path, blocks);
            return Ok(None);
        }
        // An older save of this file still on its way must not write
        // into the same temporary file, or over this one afterwards.
        physics_save::call_off(&path);
        physics_save::write(&path, blocks, &mut |_| true).expect("nothing stops this save")
    }

    /// After opening `scene_path`: its `<scene>.opsim`, when there is one,
    /// fills the caches (stale where the setup changed since).
    pub fn physics_load_cache(&mut self, scene_path: &Path) {
        let runtime = self.physics.clone();
        runtime.forget_builds();
        {
            let mut state = runtime.lock();
            *state = State::default();
            let path = cache_path(scene_path);
            // A save of it still on its way counts: the file is there
            // by the time it is read (`apply_solver` waits).
            let there = path.exists() || physics_save::pending(&path);
            state.loaded_from = there.then_some(path);
            if state.loaded_from.is_some() {
                // Reading it can take long: on the build thread, if any.
                let slow = &runtime.building.last_micros;
                slow.store(NEVER, Ordering::Relaxed);
            }
        }
        runtime.bump();
        self.physics_show_current(false);
    }

    /// Bake to Keys (`PhysicsCommand::Bake`): the simulated motion of
    /// `items` (every dynamic body when empty) as transform keys, one undo
    /// step. The baked bodies turn kinematic, so they follow their keys
    /// and still push the others (*provisional*, PHYS-Q05).
    pub(crate) fn physics_bake(&mut self, items: &[u64]) -> Result<()> {
        self.physics_sync_now();
        let tracks = self.physics_tracks(items)?;
        let before = self.scene.clone();
        let mut shown = self.scene.clone();
        crate::physics::physics_shown::clear(&mut shown);
        for (id, track) in &tracks {
            crate::physics_bake::bake_track(&mut shown, *id, track)?;
            if let Some(body) = shown.item_mut(*id).and_then(|i| i.physics_body_mut()) {
                body.role = BodyRole::Kinematic;
            }
        }
        self.scene = shown;
        crate::animation::repose(&mut self.scene);
        self.record("Bake to Keys".into(), before);
        self.physics_show_current(false);
        Ok(())
    }

    /// Each body's cached world matrices, frame by frame, for baking.
    fn physics_tracks(&self, items: &[u64]) -> Result<Vec<(u64, WorldTrack)>> {
        let state = self.physics.lock();
        let mut out = Vec::new();
        for run in state.runs.values() {
            for &id in &run.moved {
                if !items.is_empty() && !items.contains(&id) {
                    continue;
                }
                // An Instancer's copies have no keys of their own: Freeze
                // Simulation writes them into the points instead.
                if crate::replicator::copy_replicator(id).is_some() {
                    continue;
                }
                let scale = run.scales.get(&id).copied().unwrap_or(DVec3::ONE);
                let (frames, poses) = run.sim.body_track(op::BodyId(id));
                let track = frames
                    .into_iter()
                    .zip(poses)
                    .map(|(f, p)| (i64::from(f), physics_adapter::world_from_pose(&p, scale)))
                    .collect::<Vec<_>>();
                out.push((id, track));
            }
        }
        if out.is_empty() {
            return Err("Nothing to bake: simulate the dynamic bodies first".into());
        }
        let missing = out.iter().any(|(_, t)| t.len() < 2);
        if missing {
            return Err("Simulate the range first: there is nothing cached to bake".into());
        }
        Ok(out)
    }
}

/// `<scene>.opsim` beside a scene file.
pub fn cache_path(scene_path: &Path) -> PathBuf {
    scene_path.with_extension(CACHE_EXTENSION)
}

/// A whole-range simulation that can run on another thread. It holds the
/// runtime only to take a frame's step out and to put the frame into the
/// cache; the step itself runs with the runtime free, so the viewport
/// reads the cache, and the document changes the setups, while a heavy
/// frame is on its way.
pub struct SimulateJob {
    runtime: PhysicsRuntime,
    /// (solver, last frame to reach).
    targets: Vec<(u64, i32)>,
    /// Each Smoke Domain's origin in the world: the worker writes the
    /// frames' `.vdb` files as it steps them, so showing a frame needn't.
    smoke_origins: BTreeMap<u64, DVec3>,
    /// `PhysicsRuntime::ends` when it was made.
    ends: u64,
}

/// How far a job has come: how many of the frames up to its targets are
/// simulated now. A setup changed under the run takes `done` back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JobProgress {
    pub done: u32,
    pub total: u32,
}

/// How a Simulate ended (`SimulateJob::run_until`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobEnd {
    /// Every solver reached its target.
    Finished,
    /// It was told to stop; the frames it finished are kept.
    Stopped,
    /// Clear Cache or another scene ended it.
    Ended,
}

/// What one turn of a job did.
enum Turn {
    /// Nothing is left to step, or it was told to stop.
    Done,
    /// It stepped on the way to a frame, or for a setup that changed
    /// meanwhile: the next turn looks again.
    Again,
    /// A frame is simulated.
    Stepped(SteppedFrame),
}

impl SimulateJob {
    /// How many frames it has to step at most.
    pub fn total(&self) -> u32 {
        self.total_in(&self.runtime.lock())
    }

    /// How far it is before it runs: the frames simulated already count.
    pub fn progress(&self) -> JobProgress {
        let state = self.runtime.lock();
        let total = self.total_in(&state);
        JobProgress {
            done: total.saturating_sub(self.frames_left(&state)),
            total,
        }
    }

    fn total_in(&self, state: &State) -> u32 {
        self.targets
            .iter()
            .filter_map(|(id, end)| {
                let run = state.runs.get(id)?;
                let s = &run.sim.setup().settings;
                Some((end.min(&s.frame_end) - s.frame_start).max(0) as u32)
            })
            .sum()
    }

    /// Steps every solver to its target, frame by frame and, within a
    /// frame, solver by solver in the scene's order; checks `cancel`
    /// between frames. A cancelled run keeps every frame it finished.
    ///
    /// Each turn steps the earliest frame that isn't simulated in one
    /// solver. So a setup changed under a long run starts again at its
    /// first stale frame, the window reads the cache at any time, and
    /// `cancel` stops it after the frame on its way.
    pub fn run(&self, cancel: &AtomicBool, progress: impl FnMut(JobProgress)) -> Result<()> {
        self.run_until(cancel, &AtomicBool::new(false), progress)?;
        Ok(())
    }

    /// `run` that `abort` stops at once: the frame on its way is given
    /// up between two steps of its solver (a substep of material points,
    /// liquid, smoke, cloth or particles) and made again by the next run.
    /// Clear Cache and another scene end it the same way. One job runs
    /// at a time: a second is refused while the first one runs.
    pub fn run_until(
        &self,
        cancel: &AtomicBool,
        abort: &AtomicBool,
        mut progress: impl FnMut(JobProgress),
    ) -> Result<JobEnd> {
        let Some(_slot) = self.runtime.claim_run() else {
            return Err(ALREADY_RUNNING.into());
        };
        let result = self.turns(cancel, abort, &mut progress);
        // Whatever a cancelled turn left behind is read once more.
        self.runtime.bump();
        result
    }

    fn turns(
        &self,
        cancel: &AtomicBool,
        abort: &AtomicBool,
        progress: &mut impl FnMut(JobProgress),
    ) -> Result<JobEnd> {
        let told = || cancel.load(Ordering::Relaxed) || abort.load(Ordering::Relaxed);
        loop {
            if self.ended() {
                return Ok(JobEnd::Ended);
            }
            if told() {
                return Ok(JobEnd::Stopped);
            }
            self.runtime.let_window_read();
            match self.step_next(cancel, abort)? {
                Turn::Done if self.ended() => return Ok(JobEnd::Ended),
                Turn::Done if told() => return Ok(JobEnd::Stopped),
                Turn::Done => return Ok(JobEnd::Finished),
                Turn::Again => {}
                Turn::Stepped(stepped) => {
                    // Written with the state free, so the window keeps drawing.
                    self.write_smoke(stepped.frame, stepped.smoke);
                    self.runtime.bump();
                    progress(stepped.progress);
                }
            }
        }
    }

    /// Whether Clear Cache or another scene ended it.
    fn ended(&self) -> bool {
        self.runtime.ends.load(Ordering::Relaxed) != self.ends
    }

    /// The earliest frame a solver still misses on the way to its target,
    /// and the first solver in the scene's order that misses it.
    fn next_in(&self, state: &State) -> Option<(u64, i32)> {
        let next = |run: &SolverRun, end: i32| {
            let s = &run.sim.setup().settings;
            let valid = |f: &i32| run.sim.frame_status(*f) == FrameStatus::Valid;
            // The setup may have changed under a long run: its range now.
            (s.frame_start + 1..=end.min(s.frame_end)).find(|f| !valid(f))
        };
        (self.targets.iter())
            .filter_map(|&(id, end)| Some((next(state.runs.get(&id)?, end)?, id)))
            .min_by_key(|&(frame, _)| frame)
            .map(|(frame, id)| (id, frame))
    }

    /// Steps one frame of one solver: the earliest frame any solver
    /// still misses, or a simulated frame on the way there (after a
    /// resume from a checkpoint). The runtime is held to take the step
    /// out and to put the frame back, not while it is stepped.
    fn step_next(&self, cancel: &AtomicBool, abort: &AtomicBool) -> Result<Turn> {
        let (solver, frame, step) = {
            let mut state = self.runtime.lock();
            let Some((solver, frame)) = self.next_in(&state) else {
                return Ok(Turn::Done);
            };
            let Some(run) = state.runs.get_mut(&solver) else {
                return Ok(Turn::Done);
            };
            match run.sim.begin_frame(frame).map_err(|e| e.to_string())? {
                Some(step) => (solver, frame, step),
                None => return Err(ALREADY_RUNNING.into()),
            }
        };
        // A solver that panics (a NaN reaching a bounds check, #2532)
        // ends this run with an error instead of taking the worker thread
        // down with it. The step is dropped on the way, so the
        // simulation makes a new stepper at the next run.
        let stepped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            #[cfg(test)]
            fail_tests::fail_here();
            step.run(cancel, abort)
        }))
        .map_err(|panic| solver_panicked(frame, &panic))?;
        let mut state = self.runtime.lock();
        // Clear Cache or another scene came while it stepped: the frame
        // belongs to the simulation that was thrown away, so it doesn't go
        // into the new one.
        if self.ended() {
            return Ok(Turn::Again);
        }
        // A solver that is gone, or has another setup now: its frame is
        // thrown away and the next turn looks again.
        let Some(run) = state.runs.get_mut(&solver) else {
            return Ok(Turn::Again);
        };
        match run.sim.end_frame(stepped).map_err(|e| e.to_string())? {
            op::FrameEnd::Stepped(done) if done == frame => {}
            op::FrameEnd::Stepped(_) | op::FrameEnd::Outdated => return Ok(Turn::Again),
            // `abort` gave it up; `turns` reads that and stops.
            op::FrameEnd::GaveUp if abort.load(Ordering::Relaxed) => return Ok(Turn::Done),
            op::FrameEnd::GaveUp => return Ok(Turn::Again),
        }
        let Some(view) = run
            .sim
            .frame(frame)
            .filter(|v| v.status == FrameStatus::Valid)
        else {
            return Err(format!("Frame {frame} could not be simulated"));
        };
        let hash = run.sim.setup_hash();
        let smoke = (view.state.smokes.iter())
            .map(|f| (hash, f.clone()))
            .collect();
        let left: u32 = self.frames_left(&state);
        let total = self.total_in(&state);
        Ok(Turn::Stepped(SteppedFrame {
            frame,
            smoke,
            progress: JobProgress {
                done: total.saturating_sub(left),
                total,
            },
        }))
    }

    /// How many frames up to the targets aren't simulated in `state`.
    fn frames_left(&self, state: &State) -> u32 {
        let left = |&(id, end): &(u64, i32)| {
            let run = state.runs.get(&id)?;
            let s = &run.sim.setup().settings;
            let frames = s.frame_start + 1..=end.min(s.frame_end);
            let valid = |f: &i32| run.sim.frame_status(*f) == FrameStatus::Valid;
            Some(frames.filter(|f| !valid(f)).count() as u32)
        };
        self.targets.iter().filter_map(left).sum()
    }

    /// The `.vdb` file of each smoke frame just stepped, for the viewport.
    fn write_smoke(&self, frame: i32, smoke: Vec<(u64, op::SmokeFrame)>) {
        for (hash, f) in smoke {
            let domain = f.smoke.0;
            let Some(&origin) = self.smoke_origins.get(&domain) else {
                continue;
            };
            let folder = crate::physics_smoke_output::runtime_folder(hash, domain);
            let path = crate::physics_smoke_output::frame_file(&folder, "smoke", frame);
            if path.exists() || crate::physics_smoke_output::write_frame(&f, origin, &path).is_ok()
            {
                let source = self.runtime.smoke_source(hash, domain, frame, origin);
                crate::volume_memory::serve(path, source);
            }
        }
    }
}

/// A frame a turn of `SimulateJob::run` simulated.
struct SteppedFrame {
    frame: i32,
    /// The smoke it stepped, each with its run's setup hash.
    smoke: Vec<(u64, op::SmokeFrame)>,
    progress: JobProgress,
}

/// The meshes Surface emitters emit from that have a Mesh Stack (live
/// text, a generator), as their stacks make them now; `None` when there
/// are none. The emitter then sees the evaluated mesh, as the viewport
/// does, without Freeze. The setup reads them when it is built.
fn surface_stack_meshes(e: &crate::Editor, scene: &Scene) -> Option<Vec<(u64, crate::MeshSlot)>> {
    use crate::physics_particles::EmitterShape;
    let mut ids: Vec<u64> = (scene.particle_emitters())
        .filter_map(|i| i.particle_emitter())
        .filter(|em| em.shape == EmitterShape::Surface)
        .filter_map(|em| em.surface)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let meshes: Vec<(u64, crate::MeshSlot)> = (ids.into_iter())
        .filter_map(|id| scene.item(id))
        .filter(|item| item.mesh_stack.is_some())
        .filter_map(|item| {
            let result = e.mesh_stack.current(scene, item)?;
            Some((item.id, result.mesh.into()))
        })
        .collect();
    (!meshes.is_empty()).then_some(meshes)
}

/// [`surface_stack_meshes`] put into `scene`.
fn surface_stacks(e: &crate::Editor, scene: &mut Scene) {
    if let Some(meshes) = surface_stack_meshes(e, scene) {
        put_meshes(scene, meshes);
    }
}

fn put_meshes(scene: &mut Scene, meshes: Vec<(u64, crate::MeshSlot)>) {
    for (id, mesh) in meshes {
        if let Some(item) = scene.item_mut(id) {
            item.mesh = mesh;
        }
    }
}

#[cfg(test)]
#[path = "physics_runtime_fail_tests.rs"]
mod fail_tests;
