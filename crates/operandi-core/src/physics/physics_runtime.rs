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

use crate::physics_adapter::{self, BodyScales};
use crate::physics_forces::{EventKind, PhysicsEvent};
use crate::physics_items::{BodyRole, PhysicsPoses};
use crate::physics_particles::{ParticlePoints, PointData};
use crate::{Editor, Result, Scene};

/// File extension of the simulation cache beside a scene.
pub const CACHE_EXTENSION: &str = "opsim";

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
}

/// The longest a worker waits for the window between frames: about a
/// redraw at 60 Hz. A hidden window that stops redrawing costs no more.
const WINDOW_WAIT: std::time::Duration = std::time::Duration::from_millis(20);

/// The cache bars, events and domains last read, by
/// `PhysicsRuntime::last_read`.
#[derive(Default)]
struct LastRead {
    bars: Vec<CacheBar>,
    events: Vec<PhysicsEvent>,
    domains: BTreeMap<u64, [DVec3; 2]>,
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
        let state = self.try_lock()?;
        if state.runs.is_empty() {
            return None;
        }
        let mut points = points_at(&state, frame);
        continua_at(&state, frame, &mut points);
        drop(state);
        let points = points
            .into_iter()
            .filter_map(|(id, data)| Some((id, (data, scene.world_matrix(id).ok()?))))
            .collect();
        Some(ParticlePoints::new(points))
    }
    /// Forgets every simulation (a new or opened scene).
    pub fn reset(&self) {
        *self.lock() = State::default();
        self.bump();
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

/// Builds `solver`'s setup into `state`, keeping (and marking stale) what
/// the cache already holds.
fn sync_solver(state: &mut State, scene: &Scene, solver: u64) {
    let built = match physics_adapter::build_setup(scene, solver) {
        Ok(Some(built)) => built,
        Ok(None) => {
            state.runs.remove(&solver);
            state.failed.remove(&solver);
            return;
        }
        Err(e) => {
            state.failed.insert(solver, e);
            return;
        }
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
    match state.runs.get_mut(&solver) {
        Some(run) if run.sim.setup_hash() == hash => {
            run.scales = built.scales;
            run.moved = moved;
            run.followers = built.followers;
            run.systems = systems;
            run.problems = built.problems;
            state.failed.remove(&solver);
        }
        Some(run) => {
            let old = run.sim.setup().clone();
            let from = physics_adapter::first_track_change(&old, &built.setup)
                .unwrap_or(built.setup.settings.frame_start);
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
            let sim = match &state.loaded_from {
                Some(path) if path.exists() => {
                    op::Simulation::load(path, solver, built.setup.clone())
                        .or_else(|_| op::Simulation::new(built.setup))
                }
                _ => op::Simulation::new(built.setup),
            };
            match sim {
                Ok(sim) => {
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

/// The poses `state`'s caches show at `frame`; steps a solver to it first
/// when `step` and it is missing or stale.
fn poses_at(state: &mut State, frame: i64, step: bool) -> BTreeMap<u64, DMat4> {
    let mut out = BTreeMap::new();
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
        if step
            && run
                .sim
                .frame(frame)
                .is_none_or(|f| f.status != FrameStatus::Valid)
        {
            // A failed step leaves the frame missing; it shows its setup.
            let _ = run.sim.advance_to(frame, &AtomicBool::new(false), |_| {});
        }
        let Some(view) = run.sim.frame(frame) else {
            continue;
        };
        for &id in &run.moved {
            if let (Some(state), Some(scale)) =
                (view.state.body(op::BodyId(id)), run.scales.get(&id))
            {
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
    out
}

/// The particles `state`'s caches hold at `frame`, by Particles item:
/// none (an empty list) at or before a solver's start or where the frame
/// isn't simulated yet.
fn points_at(state: &State, frame: i64) -> BTreeMap<u64, Arc<PointData>> {
    let mut out = BTreeMap::new();
    for id in &state.order {
        let Some(run) = state.runs.get(id) else {
            continue;
        };
        let s = &run.sim.setup().settings;
        let (start, end) = (i64::from(s.frame_start), i64::from(s.frame_end));
        let view = (frame > start)
            .then(|| run.sim.frame(frame.min(end) as i32))
            .flatten();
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

/// Every simulated cloth's points (world) at `frame`, by cloth item.
/// Nothing before a solver's first stepped frame: the mesh shows itself.
fn cloth_at(state: &State, frame: i64) -> BTreeMap<u64, Arc<Vec<DVec3>>> {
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
        let Some(view) = run.sim.frame(frame.min(end) as i32) else {
            continue;
        };
        for c in &view.state.cloths {
            let points = c
                .positions
                .iter()
                .map(|p| DVec3::from_array(p.map(f64::from)))
                .collect();
            out.insert(c.cloth.0, Arc::new(points));
        }
    }
    out
}

/// Every simulated material body's points (sand, snow, soil: MPM; liquid:
/// FLIP) at `frame`, by item, added to `out`. Nothing before a solver's
/// first stepped frame: the mesh shows itself until then.
fn continua_at(state: &State, frame: i64, out: &mut BTreeMap<u64, Arc<PointData>>) {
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
        }
    };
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
        for m in &view.state.mpms {
            let ids = m.ids.iter().map(|&i| u64::from(i)).collect();
            out.insert(m.mpm.0, Arc::new(data(ids, &m.positions, &m.velocities)));
        }
        for f in &view.state.flips {
            let (ids, positions, velocities) = with_interior(f);
            out.insert(f.flip.0, Arc::new(data(ids, &positions, &velocities)));
        }
    }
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

/// Every simulated Smoke Domain's file at `frame`, by domain item: the
/// frame is written as a `.vdb` file the first time it is shown. Nothing
/// before a solver's first stepped frame.
fn smoke_at(state: &mut State, scene: &Scene, frame: i64) -> BTreeMap<u64, PathBuf> {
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
            let path = crate::physics_smoke_output::frame_file(&folder, "smoke", shown);
            let origin = world.transform_point3(DVec3::ZERO);
            if path.exists()
                || crate::physics_smoke_output::write_frame(smoke, origin, &path).is_ok()
            {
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
            let _ = std::fs::remove_dir_all(old);
        }
    }
    out
}

fn point_data(p: &op::ParticleFrame, prototypes: u32) -> PointData {
    let v3 = |v: &op::Vec3| DVec3::from_array(v.map(f64::from));
    PointData {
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
    }
}

impl Editor {
    /// Builds every solver's setup again when the document changed since
    /// the last time; cheap when it didn't.
    pub fn physics_sync(&mut self) {
        let fp = fingerprint(self);
        let runtime = self.physics.clone();
        // A worker is stepping: the next redraw looks again.
        let Some(mut state) = runtime.try_lock() else {
            return;
        };
        if state.seen == Some(fp) {
            return;
        }
        state.seen = Some(fp);
        let solvers: Vec<u64> = self.scene.dynamics_solvers().map(|s| s.id).collect();
        state.runs.retain(|id, _| solvers.contains(id));
        state.order = solvers.clone();
        state.failed.retain(|id, _| solvers.contains(id));
        for &id in &solvers {
            sync_solver(&mut state, &self.scene, id);
        }
        drop(state);
        runtime.bump();
    }

    /// Shows the simulated poses of the current frame (`Scene::physics_poses`).
    /// With `step` (live play), a frame not simulated yet is simulated
    /// first; otherwise only the cache is read.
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
            && self.scene.smoke_files.is_empty()
        {
            return;
        }
        let poses = poses_at(&mut state, frame, step);
        let mut points = points_at(&state, frame);
        continua_at(&state, frame, &mut points);
        let cloth = cloth_at(&state, frame);
        let smoke = smoke_at(&mut state, &self.scene, frame);
        drop(state);
        if step {
            runtime.bump();
        }
        self.scene.physics_poses = PhysicsPoses::new(poses);
        // Each system's points in its item's space, for the world matrix
        // it has now (bodies already in their simulated place).
        let points = points
            .into_iter()
            .filter_map(|(id, data)| Some((id, (data, self.scene.world_matrix(id).ok()?))))
            .collect();
        self.scene.particle_points = ParticlePoints::new(points);
        self.scene.cloth_points = crate::physics_cloth::ClothPoints::new(cloth);
        self.scene.smoke_files = crate::physics_smoke::SmokeFiles::new(smoke);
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
            if let Some(view) = run.sim.frame(at) {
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
    /// worker is stepping.
    pub fn physics_ready_at(&self, frame: i64) -> bool {
        let Some(state) = self.physics.try_lock() else {
            return false;
        };
        state.runs.values().all(|run| {
            let s = &run.sim.setup().settings;
            let (start, end) = (i64::from(s.frame_start), i64::from(s.frame_end));
            // One frame's status, not the whole range's: play asks every
            // frame, and building the range each time made it quadratic.
            frame <= start
                || (run.sim.frame(frame.min(end) as i32))
                    .is_some_and(|f| f.status == FrameStatus::Valid)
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
        for (&solver, run) in &state.runs {
            let s = &run.sim.setup().settings;
            for frame in s.frame_start + 1..=s.frame_end {
                let Some(now) = run.sim.frame(frame) else {
                    continue;
                };
                let before = run.sim.frame(frame - 1);
                for ev in op::events_between(before, now, min_impulse as f32) {
                    let (kind, at) = match ev {
                        op::SimEvent::Impact {
                            bodies,
                            point,
                            impulse,
                        } => (
                            EventKind::Impact {
                                bodies: bodies.map(|b| b.0),
                                impulse: f64::from(impulse),
                            },
                            point.map(f64::from),
                        ),
                        op::SimEvent::Broke { constraint } => {
                            let at = run
                                .sim
                                .setup()
                                .constraints
                                .iter()
                                .find(|c| c.id == constraint)
                                .map_or([0.0; 3], |c| c.frame.position.map(f64::from));
                            (
                                EventKind::Broke {
                                    constraint: constraint.0,
                                },
                                at,
                            )
                        }
                        _ => continue,
                    };
                    out.push(PhysicsEvent {
                        solver,
                        frame: i64::from(frame),
                        kind,
                        at,
                    });
                }
            }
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
        }
        out
    }

    /// `operandi.physics.query`'s cache part for one solver.
    pub(crate) fn physics_cache_summary(&self, solver: u64) -> serde_json::Value {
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
        self.physics_sync();
        let job = self.physics_job(to)?;
        job.run(&AtomicBool::new(false), |_| {})?;
        self.physics_show_current(false);
        Ok(())
    }

    /// A job that simulates every solver to `to` (default each one's last
    /// frame): the app runs it on a worker thread, scripts on theirs.
    pub fn physics_job(&mut self, to: Option<i64>) -> Result<SimulateJob> {
        self.physics_sync();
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
        self.physics_sync();
        let domains: Vec<(u64, String)> = self
            .scene
            .smoke_domains()
            .filter(|i| items.is_empty() || items.contains(&i.id))
            .map(|i| (i.id, i.name.clone()))
            .collect();
        if domains.is_empty() {
            return Err("Select a Smoke Domain".into());
        }
        let state = self.physics.lock();
        let mut written = 0;
        for id in &state.order {
            let Some(run) = state.runs.get(id) else {
                continue;
            };
            let s = &run.sim.setup().settings;
            for frame in s.frame_start + 1..=s.frame_end {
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
    /// missing again.
    pub(crate) fn physics_clear_cache(&mut self) -> Result<()> {
        self.physics_sync();
        let runtime = self.physics.clone();
        let mut state = runtime.lock();
        for run in state.runs.values_mut() {
            run.sim = op::Simulation::new(run.sim.setup().clone()).map_err(|e| e.to_string())?;
        }
        state.loaded_from = None;
        drop(state);
        runtime.bump();
        self.physics_show_current(false);
        Ok(())
    }

    /// Writes every solver's cache to `<scene>.opsim` beside `scene_path`
    /// (or removes a stale file when nothing is cached). Returns a warning
    /// when the file is very large.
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
        if !has_frames {
            if path.exists() {
                let _ = std::fs::remove_file(&path);
            }
            return Ok(None);
        }
        let sims: Vec<(u64, &op::Simulation)> =
            state.runs.iter().map(|(&id, run)| (id, &run.sim)).collect();
        let report = op::opsim::write_all(&path, &sims).map_err(|e| e.to_string())?;
        Ok(report.size_warning.then(|| {
            format!(
                "The simulation cache {} is {} MB",
                path.display(),
                report.bytes / (1 << 20)
            )
        }))
    }

    /// After opening `scene_path`: its `<scene>.opsim`, when there is one,
    /// fills the caches (stale where the setup changed since).
    pub fn physics_load_cache(&mut self, scene_path: &Path) {
        let runtime = self.physics.clone();
        {
            let mut state = runtime.lock();
            *state = State::default();
            let path = cache_path(scene_path);
            state.loaded_from = path.exists().then_some(path);
        }
        runtime.bump();
        self.physics_show_current(false);
    }

    /// Bake to Keys (`PhysicsCommand::Bake`): the simulated motion of
    /// `items` (every dynamic body when empty) as transform keys, one undo
    /// step. The baked bodies turn kinematic, so they follow their keys
    /// and still push the others (*provisional*, PHYS-Q05).
    pub(crate) fn physics_bake(&mut self, items: &[u64]) -> Result<()> {
        self.physics_sync();
        let tracks = self.physics_tracks(items)?;
        let before = self.scene.clone();
        let mut shown = self.scene.clone();
        shown.physics_poses = Default::default();
        shown.particle_points = Default::default();
        shown.cloth_points = Default::default();
        shown.smoke_files = Default::default();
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

/// A whole-range simulation that can run on another thread: it locks the
/// runtime one frame at a time, so the viewport keeps reading the cache
/// while it runs.
pub struct SimulateJob {
    runtime: PhysicsRuntime,
    /// (solver, last frame to reach).
    targets: Vec<(u64, i32)>,
    /// Each Smoke Domain's origin in the world: the worker writes the
    /// frames' `.vdb` files as it steps them, so showing a frame needn't.
    smoke_origins: BTreeMap<u64, DVec3>,
}

/// How far a job has come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JobProgress {
    pub done: u32,
    pub total: u32,
}

impl SimulateJob {
    /// How many frames it has to step at most.
    pub fn total(&self) -> u32 {
        let state = self.runtime.lock();
        self.targets
            .iter()
            .filter_map(|(id, end)| {
                let run = state.runs.get(id)?;
                let s = &run.sim.setup().settings;
                Some((end - s.frame_start).max(0) as u32)
            })
            .sum()
    }

    /// Steps every solver to its target, frame by frame and, within a
    /// frame, solver by solver in the scene's order; checks `cancel`
    /// between frames. A cancelled run keeps every frame it finished.
    pub fn run(&self, cancel: &AtomicBool, mut progress: impl FnMut(JobProgress)) -> Result<()> {
        let total = self.total();
        let mut done = 0;
        let starts: Vec<Option<i32>> = {
            let state = self.runtime.lock();
            self.targets
                .iter()
                .map(|(id, _)| {
                    state
                        .runs
                        .get(id)
                        .map(|r| r.sim.setup().settings.frame_start)
                })
                .collect()
        };
        let Some(first) = starts.iter().flatten().min().map(|s| s + 1) else {
            return Ok(());
        };
        let last = self
            .targets
            .iter()
            .map(|&(_, end)| end)
            .max()
            .unwrap_or(first);
        for frame in first..=last {
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            let mut stepped = 0;
            let mut smoke = Vec::new();
            self.runtime.let_window_read();
            {
                let mut state = self.runtime.lock();
                for (&(solver, end), start) in self.targets.iter().zip(&starts) {
                    if start.is_none_or(|s| frame <= s) || frame > end {
                        continue;
                    }
                    let Some(run) = state.runs.get_mut(&solver) else {
                        continue;
                    };
                    // The setup may have changed under a long run; it then
                    // carries on with the new one.
                    if frame > run.sim.setup().settings.frame_end {
                        continue;
                    }
                    run.sim
                        .advance_to(frame, &AtomicBool::new(false), |_| {})
                        .map_err(|e| e.to_string())?;
                    stepped += 1;
                    if let Some(view) = run.sim.frame(frame) {
                        let hash = run.sim.setup_hash();
                        smoke.extend(view.state.smokes.iter().map(|f| (hash, f.clone())));
                    }
                }
            }
            // Written with the state free, so the window keeps drawing.
            for (hash, f) in smoke {
                let domain = f.smoke.0;
                let Some(&origin) = self.smoke_origins.get(&domain) else {
                    continue;
                };
                let folder = crate::physics_smoke_output::runtime_folder(hash, domain);
                let path = crate::physics_smoke_output::frame_file(&folder, "smoke", frame);
                if !path.exists() {
                    let _ = crate::physics_smoke_output::write_frame(&f, origin, &path);
                }
            }
            if stepped > 0 {
                self.runtime.bump();
                done += stepped;
                progress(JobProgress { done, total });
            }
        }
        Ok(())
    }
}
