//! `Simulation`: the one thing core talks to. It owns the setup, a solver
//! and the cache, steps frames on request, keeps checkpoints, marks frames
//! stale when the setup changes and resumes from the nearest checkpoint.
//!
//! A frame is stepped in three moves: `begin_frame` takes the step out,
//! `FrameStep::run` does the work without the simulation, `end_frame`
//! puts the frame into the cache (stepper.rs). `advance_to` does all
//! three in a row for whoever needn't read the cache meanwhile.
//!
//! The stepping loop is ported from aisPhysics (`live.py`, FrameStepper and
//! LiveSession's stop) under the MIT licence; its copyright and permission
//! notice is in LICENSES/MIT-aisPhysics.txt. Unlike the original it
//! never calls back into the scene: kinematic poses come in the setup.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use crate::abort::Abort;
use crate::cache::{CacheMemory, SimCache};
use crate::debug_draw::Segment;
use crate::error::{PhysicsError, Result};
use crate::results::{CacheStatus, Contact, FrameState, FrameStatus, Outcome, Progress};
use crate::setup::SimSetup;
use crate::setup::hash_json;
use crate::shape_cache::ShapeCache;
use crate::solver::{ComputePath, SolvedFrame};
use crate::stepper::{CheckpointPlan, FrameStep, Remade, Remake, Stepped, Stepper, bodies_of};
use crate::whitewater_world::WhitewaterRuns;

#[cfg(test)]
thread_local! {
    /// How many frames this thread's simulations stepped: how a test
    /// sees that a change to the whitewater alone steps none.
    pub(crate) static STEPPED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// A frame that took at least this long is worth a snapshot to go back
/// to when the next one is given up (stepper.rs); a quicker one is
/// stepped again sooner than its snapshot is written.
const SLOW_FRAME: Duration = Duration::from_millis(100);

/// What became of a frame's step ([`Simulation::end_frame`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameEnd {
    /// The frame is simulated and in the cache.
    Stepped(i32),
    /// The step gave the frame up part-way; nothing changed.
    GaveUp,
    /// The step was of a setup the simulation has left since; it is
    /// thrown away.
    Outdated,
}

/// A number no stepper has had yet (`Simulation::ticket`).
fn new_ticket() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A cached frame as core sees it.
#[derive(Clone, Copy, Debug)]
pub struct FrameView<'a> {
    pub state: &'a FrameState,
    pub contacts: &'a [Contact],
    /// Valid or stale (a missing frame has no view).
    pub status: FrameStatus,
}

fn view(solved: &SolvedFrame, stale: bool) -> FrameView<'_> {
    FrameView {
        state: &solved.state,
        contacts: &solved.contacts,
        status: if stale {
            FrameStatus::Stale
        } else {
            FrameStatus::Valid
        },
    }
}

pub struct Simulation {
    /// Normalised (`BodyId` order).
    pub(crate) setup: Arc<SimSetup>,
    pub(crate) hash: u64,
    pub(crate) cache: SimCache,
    /// The solver and the worlds stepped after it; `None` while a frame
    /// is stepped away from here (`begin_frame`).
    pub(crate) stepper: Option<Stepper>,
    /// Names `stepper` among every simulation's: what a step brings back
    /// is taken only when it left with this number.
    ticket: u64,
    /// The step that is out: set when its frame isn't wanted any more.
    /// Held by that step as well, so one that was dropped shows.
    out: Option<Arc<AtomicBool>>,
    /// The solver's name and the path that makes the frames, for when
    /// the stepper is out.
    solver_name: &'static str,
    path: ComputePath,
    /// The frame before took `SLOW_FRAME` or longer.
    pub(crate) slow: bool,
    /// Built hulls and decompositions, kept for the next solver start.
    shapes: ShapeCache,
    /// Each collider's debug outline in its own space, in collider order;
    /// filled on the first debug drawing after a setup change.
    pub(crate) outlines: OnceLock<Vec<Vec<Segment>>>,
    /// The user's step hook, handed to every solver this simulation
    /// starts.
    hook: Option<std::sync::Arc<dyn crate::hooks::StepHook>>,
    /// The shape hook (reshape.rs), handed to every stepper.
    shape_hook: Option<std::sync::Arc<dyn crate::reshape::ShapeHook>>,
}

impl Drop for Simulation {
    /// A frame being stepped for a simulation that is gone gives up.
    fn drop(&mut self) {
        if let Some(out) = &self.out {
            out.store(true, Ordering::Relaxed);
        }
    }
}

impl Simulation {
    /// A simulation at its first frame: that frame (the start poses) is
    /// cached and checkpointed, nothing is stepped yet.
    pub fn new(setup: SimSetup) -> Result<Simulation> {
        setup.validate()?;
        let setup = setup.normalized();
        let mut shapes = ShapeCache::default();
        let stepper = Stepper::new(&setup, &mut shapes)?;
        let mut sim = Simulation {
            hash: setup.setup_hash(),
            setup: Arc::new(setup),
            cache: SimCache::default(),
            solver_name: stepper.solver.name(),
            path: stepper.compute_path(),
            stepper: Some(stepper),
            ticket: new_ticket(),
            out: None,
            slow: false,
            shapes,
            outlines: OnceLock::new(),
            hook: None,
            shape_hook: None,
        };
        sim.cache_start_frame()?;
        Ok(sim)
    }

    /// How many built mesh shapes are kept for the next solver start.
    #[cfg(test)]
    pub(crate) fn kept_shapes(&self) -> usize {
        self.shapes.len()
    }

    /// The steps the next frame takes from where the solver is now: each
    /// smoke domain's, then each liquid's.
    #[cfg(test)]
    pub(crate) fn next_steps(&self) -> (Vec<u32>, Vec<u32>) {
        (self.stepper.as_ref()).map_or_else(Default::default, Stepper::next_steps)
    }

    pub fn setup(&self) -> &SimSetup {
        &self.setup
    }

    pub fn setup_hash(&self) -> u64 {
        self.hash
    }

    pub fn solver_name(&self) -> &'static str {
        self.solver_name
    }

    /// Which path makes this simulation's frames.
    pub fn compute_path(&self) -> ComputePath {
        (self.stepper.as_ref()).map_or_else(|| self.path.clone(), Stepper::compute_path)
    }

    fn start(&self) -> i32 {
        self.setup.settings.frame_start
    }

    fn end(&self) -> i32 {
        self.setup.settings.frame_end
    }

    /// Caches and checkpoints the stepper's untouched state as the start
    /// frame.
    fn cache_start_frame(&mut self) -> Result<()> {
        let start = self.start();
        let Some(stepper) = self.stepper.as_mut() else {
            return Err(stepping_elsewhere());
        };
        let solved = stepper.start_frame(start)?;
        let snapshot = stepper.snapshot()?;
        self.cache.store_frame(solved);
        self.cache.store_checkpoint(start, snapshot);
        Ok(())
    }

    /// A cached frame, valid or stale. Never steps. A frame whose points,
    /// cloth or voxels left memory (cache.rs) reads them back; whoever
    /// reads many frames this way calls `trim_cache` after.
    pub fn frame(&self, frame: i32) -> Option<FrameView<'_>> {
        let cached = self.cache.frames.get(&frame)?;
        Some(view(cached.solved(), cached.stale))
    }

    /// A cached frame's bodies, broken constraints and contacts, which
    /// are always in memory: for whoever looks through many frames (the
    /// events, a body's track). The view's particles, liquid, cloth,
    /// material points and smoke are empty when they aren't in memory.
    pub fn frame_bodies(&self, frame: i32) -> Option<FrameView<'_>> {
        let cached = self.cache.frames.get(&frame)?;
        Some(view(cached.small(), cached.stale))
    }

    /// A number for what the cache holds of `frame`, `None` when it holds
    /// nothing: the same number is the same frame, bodies, contacts and
    /// all, and a frame simulated again has a new one. Whoever keeps
    /// something worked out from the frames (the events) sees by it which
    /// frames to look at again. Reads nothing.
    pub fn frame_stamp(&self, frame: i32) -> Option<u64> {
        self.cache.frames.get(&frame).map(|cached| cached.stamp())
    }

    /// Whether `frame` is simulated with the current setup, simulated
    /// with an older one, or not at all. Reads nothing.
    pub fn frame_status(&self, frame: i32) -> FrameStatus {
        match self.cache.frames.get(&frame) {
            None => FrameStatus::Missing,
            Some(c) if c.stale => FrameStatus::Stale,
            Some(_) => FrameStatus::Valid,
        }
    }

    /// How much memory the cached frames' points, cloth and voxels may
    /// take; past it the least recently read frames keep them in a
    /// spill file. `DEFAULT_CACHE_BUDGET` unless set.
    pub fn set_cache_budget(&mut self, bytes: u64) {
        self.cache.set_budget(bytes);
    }

    /// Brings the cache back under its budget after frames were read.
    pub fn trim_cache(&mut self) {
        self.cache.trim();
    }

    /// How much room the cache takes in memory and in its spill file.
    pub fn cache_memory(&self) -> CacheMemory {
        self.cache.memory()
    }

    /// Why the cache can't keep to its budget (the spill file can't be
    /// written: a full disk, say), or `None`. The frames then stay in
    /// memory.
    pub fn cache_problem(&self) -> Option<&str> {
        self.cache.spill_error()
    }

    /// Valid, stale or missing for every frame of the range.
    pub fn cache_status(&self) -> CacheStatus {
        let frames = (self.start()..=self.end())
            .map(|f| match self.cache.frames.get(&f) {
                None => FrameStatus::Missing,
                Some(c) if c.stale => FrameStatus::Stale,
                Some(_) => FrameStatus::Valid,
            })
            .collect();
        CacheStatus {
            frame_start: self.start(),
            frames,
        }
    }

    /// Simulates until every frame up to `target` (clamped to the range) is
    /// valid. Checks `cancel` before each frame: a cancelled run keeps every
    /// frame it finished and leaves a checkpoint there, so the next run
    /// carries on without re-stepping. `on_progress` hears about every frame.
    /// The simulation is held all the while; whoever reads its cache
    /// meanwhile steps with `begin_frame` and `end_frame` instead.
    pub fn advance_to(
        &mut self,
        target: i32,
        cancel: &AtomicBool,
        mut on_progress: impl FnMut(Progress),
    ) -> Result<Progress> {
        let target = target.clamp(self.start(), self.end());
        let mut done = 0;
        loop {
            let Some(step) = self.begin_frame(target)? else {
                if self.stepping() {
                    return Err(stepping_elsewhere());
                }
                let p = progress(done, 0, Outcome::Finished);
                if done > 0 {
                    on_progress(p);
                }
                return Ok(p);
            };
            let left = u32::try_from(target - step.frame()).unwrap_or(0);
            if cancel.load(Ordering::Relaxed) {
                self.put_back(step);
                self.checkpoint_here()?;
                let p = progress(done, left + 1, Outcome::Cancelled);
                on_progress(p);
                return Ok(p);
            }
            let stepped = step.run_until(cancel, &Abort::never());
            if !matches!(self.end_frame(stepped)?, FrameEnd::Stepped(_)) {
                return Err(stepping_elsewhere());
            }
            done += 1;
            on_progress(progress(done, left, Outcome::Running));
        }
    }

    /// Takes the step of the next frame on the way to `target` out of the
    /// simulation: the earliest frame up to it that isn't simulated, or a
    /// simulated one before it that has to be stepped again to get there
    /// (after a resume from a checkpoint). A frame that is stale in its
    /// whitewater alone gets a step that makes only that again. Run the
    /// step wherever the simulation isn't held, and give what comes of it
    /// to `end_frame`. `None` when every frame up to `target` is
    /// simulated, and while a step is out already (`stepping`).
    pub fn begin_frame(&mut self, target: i32) -> Result<Option<FrameStep>> {
        let wanted = self.setup.hook_key;
        if wanted.is_some() && self.hook.as_ref().map(|h| h.key()) != wanted {
            return Err(PhysicsError::Solver(
                "the setup's step hook isn't attached (or it changed): attach it first".into(),
            ));
        }
        let wanted = self.setup.shape_hook_key;
        if wanted.is_some() && self.shape_hook.as_ref().map(|h| h.key()) != wanted {
            return Err(PhysicsError::Solver(
                "the setup's shape hook isn't attached (or it changed): attach it first".into(),
            ));
        }
        let target = target.clamp(self.start(), self.end());
        let Some(first_missing) = (self.start()..=target).find(|&f| !self.cache.is_valid(f)) else {
            return Ok(None);
        };
        if self.cache.read_error() {
            return Err(spill_lost());
        }
        if !self.stepper_here()? {
            return Ok(None);
        }
        // A frame stale in its whitewater alone is made valid where it
        // is; the solver needn't come to it.
        let remake = match self.cache.only_layers(first_missing) {
            true => Some(self.remake_of(first_missing)?),
            false => None,
        };
        let from = match remake {
            Some(_) => first_missing - 1,
            None => self.resume_solver_at(first_missing - 1)?,
        };
        let Some(stepper) = self.stepper.take() else {
            return Ok(None);
        };
        let unwanted = Arc::new(AtomicBool::new(false));
        self.out = Some(unwanted.clone());
        let last = (self.cache.nearest_checkpoint(from)).map(|(at, c)| (at, c.len()));
        let before = match remake {
            Some(_) => None,
            None => (self.cache.frames.get(&from)).map(|c| bodies_of(c.small())),
        };
        Ok(Some(FrameStep {
            stepper,
            setup: self.setup.clone(),
            frame: from + 1,
            before,
            ticket: self.ticket,
            unwanted,
            checkpoints: CheckpointPlan {
                start: self.start(),
                interval: self.setup.settings.checkpoint_interval,
                last,
            },
            rollback: self.slow && remake.is_none(),
            remake,
        }))
    }

    /// What frame `frame`, stale in its layers alone, is made valid
    /// from: the whitewater and world frames of the frame before, and its
    /// own liquid, bodies and the rest.
    fn remake_of(&mut self, frame: i32) -> Result<Remake> {
        let Some(stepper) = self.stepper.as_ref() else {
            return Err(stepping_elsewhere());
        };
        let before = self.cache.frames.get(&(frame - 1));
        let Some(cached) = self.cache.frames.get(&frame) else {
            return Err(PhysicsError::Solver(format!("frame {frame} isn't cached")));
        };
        let state = (cached.whitewater_stale)
            .then(|| stepper.whitewater_in(before.map(|c| &c.solved().state)));
        let mut remake = Remake::new(state, cached.solved());
        if stepper.has_kit_worlds() {
            remake.kits = Some(crate::stepper::KitRemake {
                before: before.map(|c| bodies_of(c.small()).state),
                prev: before.map_or_else(Vec::new, |c| c.solved().state.worlds.clone()),
                now: cached.solved().state.clone(),
            });
        }
        if self.cache.read_error() {
            return Err(spill_lost());
        }
        Ok(remake)
    }

    /// Takes back what came of a step: the frame goes into the cache (one
    /// that was simulated already stays as it is), with its checkpoint
    /// when one is due. A frame that was given up changes nothing; the
    /// next step makes it again. What a step of an older setup brings
    /// back is thrown away.
    pub fn end_frame(&mut self, stepped: Stepped) -> Result<FrameEnd> {
        if stepped.ticket != self.ticket || self.stepper.is_some() {
            return Ok(FrameEnd::Outdated);
        }
        self.out = None;
        if stepped.layers_only {
            return self.end_remake(stepped);
        }
        let Stepped {
            mut stepper,
            frame,
            result,
            checkpoint,
            rolled_back,
            took,
            ..
        } = stepped;
        stepper.at = None;
        let solved = match result {
            Ok(Some(solved)) => solved,
            Ok(None) => {
                self.stepper = Some(stepper);
                // The solver and the smoke are back at the frame before;
                // the rest comes from that frame in the cache.
                if rolled_back {
                    let _ = self.load_lists(frame - 1);
                }
                return Ok(FrameEnd::GaveUp);
            }
            Err(e) => {
                self.stepper = Some(stepper);
                return Err(e);
            }
        };
        stepper.at = Some(frame);
        self.path = stepper.compute_path();
        self.slow = took >= SLOW_FRAME;
        self.stepper = Some(stepper);
        if !self.cache.is_valid(frame) {
            self.cache.store_frame(solved);
        } else {
            // A catch-up over valid frames reads each one before it.
            self.cache.trim();
        }
        if let Some(snapshot) = checkpoint {
            self.cache.store_checkpoint(frame, snapshot);
        }
        Ok(FrameEnd::Stepped(frame))
    }

    /// Takes back a step that made a frame's whitewater again: the frame
    /// gets it and is valid. The stepper is as it left, but for its own
    /// whitewater when it stands at that frame.
    fn end_remake(&mut self, stepped: Stepped) -> Result<FrameEnd> {
        let Stepped {
            mut stepper,
            frame,
            remade,
            result,
            ..
        } = stepped;
        let Some(Remade {
            whitewaters,
            worlds,
        }) = remade
        else {
            self.stepper = Some(stepper);
            return result.map(|_| FrameEnd::GaveUp);
        };
        if let Some(w) = &whitewaters
            && stepper.at == Some(frame)
        {
            stepper.whitewater_state = w.clone();
        }
        self.stepper = Some(stepper);
        if let Some(cached) = self.cache.frames.get_mut(&frame) {
            if let Some(w) = whitewaters {
                cached.put_whitewaters(w);
            }
            if let Some(w) = worlds {
                cached.put_worlds(w);
            }
            cached.layers_made();
        }
        if self.cache.read_error() {
            return Err(spill_lost());
        }
        self.cache.trim();
        Ok(FrameEnd::Stepped(frame))
    }

    /// Whether a frame's step is out (`begin_frame`) and not back yet.
    pub fn stepping(&self) -> bool {
        self.stepper.is_none() && self.out.as_ref().is_some_and(|o| Arc::strong_count(o) > 1)
    }

    /// A step that wasn't run goes back as it came.
    fn put_back(&mut self, step: FrameStep) {
        if step.ticket == self.ticket && self.stepper.is_none() {
            self.out = None;
            self.stepper = Some(step.unrun());
        }
    }

    /// Whether the stepper is here to step with. One whose step never
    /// came back (it was dropped) is made anew.
    fn stepper_here(&mut self) -> Result<bool> {
        if self.stepper.is_some() {
            return Ok(true);
        }
        if self.stepping() {
            return Ok(false);
        }
        let mut stepper = Stepper::new(&self.setup, &mut self.shapes)?;
        self.arm(&mut stepper);
        self.replace_stepper(stepper);
        Ok(true)
    }

    /// Steps with `stepper` from now on.
    fn replace_stepper(&mut self, stepper: Stepper) {
        self.solver_name = stepper.solver.name();
        self.path = stepper.compute_path();
        self.stepper = Some(stepper);
        self.retire_step();
    }

    /// A step that is out is told that its frame isn't wanted any more,
    /// and what it brings back is thrown away.
    fn retire_step(&mut self) {
        if let Some(out) = self.out.take() {
            out.store(true, Ordering::Relaxed);
        }
        self.ticket = new_ticket();
        self.slow = false;
    }

    /// Brings the solver to a frame at or before `frame` from which stepping
    /// can go on: where it already is, or the nearest checkpoint. Returns
    /// that frame. Frames between it and `frame` are valid and get stepped
    /// again (to the same result) without being rewritten.
    fn resume_solver_at(&mut self, frame: i32) -> Result<i32> {
        let (checkpoint, _) = self.cache.nearest_checkpoint(frame).ok_or_else(|| {
            PhysicsError::Solver(format!("no checkpoint at or before frame {frame}"))
        })?;
        if let Some(at) = self.stepper.as_ref().and_then(|s| s.at)
            && (checkpoint..=frame).contains(&at)
            && (at + 1..=frame).all(|f| self.cache.is_valid(f))
        {
            return Ok(at);
        }
        let at = self.restore_nearest(frame)?;
        self.load_lists(at)?;
        Ok(at)
    }

    /// Brings the stepper's particles, cloth, material points, liquid
    /// and whitewater to cached frame `at`, which holds all of theirs, and says it is at
    /// that frame; its solver and smoke are there already (a checkpoint's
    /// or a step's own snapshot).
    fn load_lists(&mut self, at: i32) -> Result<()> {
        let Some(stepper) = self.stepper.as_mut() else {
            return Err(stepping_elsewhere());
        };
        stepper.at = None;
        let cached = self.cache.frames.get(&at).map(|c| &c.solved().state);
        // A cached frame holds the particles' whole state.
        stepper.particle_state = match cached {
            Some(state) if !state.particles.is_empty() => state.particles.clone(),
            _ => (stepper.particles.as_ref()).map_or_else(Vec::new, |w| w.start()),
        };
        let fresh_cloth = (stepper.cloths.as_ref()).map_or_else(Vec::new, |w| w.start());
        stepper.cloth_state = match cached {
            Some(state) if !state.cloths.is_empty() => state.cloths.clone(),
            _ => fresh_cloth.clone(),
        };
        // A damaged cache can hold cloth whose points don't match the
        // setup's (its pins index them): refuse it rather than panic
        // (review of #862).
        let fits = stepper.cloth_state.len() == fresh_cloth.len()
            && (stepper.cloth_state.iter().zip(&fresh_cloth)).all(|(c, f)| {
                c.cloth == f.cloth
                    && c.positions.len() == f.positions.len()
                    && c.velocities.len() == f.velocities.len()
            });
        if !fits {
            return Err(PhysicsError::Solver(format!(
                "the cloth of frame {at} doesn't match its setup; simulate from the start"
            )));
        }
        stepper.mpm_state = match cached {
            Some(state) if !state.mpms.is_empty() => state.mpms.clone(),
            _ => (stepper.mpms.as_ref()).map_or_else(Vec::new, |w| w.start()),
        };
        stepper.flip_state = cached.map_or_else(Vec::new, |state| state.flips.clone());
        if stepper.flips.as_ref().map_or(0, |w| w.runs.len()) != stepper.flip_state.len() {
            return Err(PhysicsError::Solver(format!(
                "the liquid of frame {at} isn't cached; simulate from the start"
            )));
        }
        stepper.whitewater_state = stepper.whitewater_in(cached);
        stepper.resume_worlds(cached, at)?;
        stepper.body_values = stepper.body_values_in(cached);
        stepper.constraint_values = stepper.constraint_values_in(cached, at);
        stepper.redrive(at);
        stepper.shape_state = stepper.shapes_in(cached);
        stepper.at = Some(at);
        Ok(())
    }

    /// Restores the solver from the latest checkpoint at or before `frame`
    /// that it can read, and returns that checkpoint's frame. A checkpoint
    /// it can't read (one a file written by an older build kept, whose
    /// snapshot holds less) is dropped and the one before it tried; the
    /// start frame's checkpoint is always fresh from the setup, so stepping
    /// can always go on from there. The cached frames stay: stepping again
    /// gives the same result. One the spill file no longer gives back is
    /// an error: the frames there are lost with it.
    fn restore_nearest(&mut self, frame: i32) -> Result<i32> {
        loop {
            let (at, checkpoint) = self.cache.nearest_checkpoint(frame).ok_or_else(|| {
                PhysicsError::Solver(format!("no checkpoint at or before frame {frame}"))
            })?;
            let snapshot = checkpoint.read().map_err(|_| spill_lost())?;
            let Some(stepper) = self.stepper.as_mut() else {
                return Err(stepping_elsewhere());
            };
            match stepper.restore(&snapshot) {
                Ok(()) => return Ok(at),
                Err(e) if at == self.setup.settings.frame_start => return Err(e),
                Err(_) => {
                    self.cache.checkpoints.remove(&at);
                }
            }
        }
    }

    /// A checkpoint where the stepper is now, unless one is there
    /// already: the next run carries on from here without stepping again.
    pub fn checkpoint_here(&mut self) -> Result<()> {
        if let Some(stepper) = &self.stepper
            && let Some(at) = stepper.at
            && !self.cache.checkpoints.contains_key(&at)
        {
            let snapshot = stepper.snapshot()?;
            self.cache.store_checkpoint(at, snapshot);
        }
        Ok(())
    }

    /// Hands a new stepper this simulation's hooks.
    fn arm(&self, stepper: &mut Stepper) {
        stepper.set_hook(self.hook.clone());
        stepper.shape_hook = self.shape_hook.clone();
    }

    /// Attaches the shape hook (reshape.rs). The setup's `shape_hook_key`
    /// must name it; stepping refuses while they differ.
    /// The attached shape hook, if any.
    pub fn shape_hook(&self) -> Option<std::sync::Arc<dyn crate::reshape::ShapeHook>> {
        self.shape_hook.clone()
    }

    /// Attaches the shape hook again (see [`Simulation::shape_hook`]).
    pub fn set_shape_hook(&mut self, hook: Option<std::sync::Arc<dyn crate::reshape::ShapeHook>>) {
        match self.stepper.as_mut() {
            Some(stepper) => stepper.shape_hook = hook.clone(),
            None => self.retire_step(),
        }
        self.shape_hook = hook;
    }

    /// Attaches the user's step hook. The setup's `hook_key` must name it
    /// (set it with [`Simulation::update_setup`]), so its frames are
    /// cached for this hook only; stepping refuses while they differ.
    pub fn set_hook(&mut self, hook: Option<std::sync::Arc<dyn crate::hooks::StepHook>>) {
        match self.stepper.as_mut() {
            Some(stepper) => stepper.set_hook(hook.clone()),
            // The step that is out has the hook before: its frame is
            // thrown away, and the next one's stepper is made with this.
            None => self.retire_step(),
        }
        self.hook = hook;
    }

    /// Takes a changed setup. Frames from `from_frame` on turn stale when
    /// only kinematic tracks (or the last frame) changed; any other change
    /// turns the whole range stale. Stale frames stay visible until they are
    /// simulated again. When only the whitewater changed, the frames keep
    /// everything else and only their whitewater is made again. A frame
    /// being stepped for the setup before gives up.
    pub fn update_setup(&mut self, new: SimSetup, from_frame: i32) -> Result<()> {
        new.validate()?;
        let new = new.normalized();
        let new_hash = new.setup_hash();
        if new_hash == self.hash {
            return Ok(());
        }
        if new.hash_without_layers() == self.setup.hash_without_layers() {
            return self.update_layers(new, new_hash);
        }
        let only_tracks_or_end = new.static_hash() == self.setup.static_hash();
        let mut stepper = Stepper::new(&new, &mut self.shapes)?;
        self.arm(&mut stepper);
        self.replace_stepper(stepper);
        self.setup = Arc::new(new);
        self.hash = new_hash;
        self.outlines = OnceLock::new();
        self.cache.keep_range(self.start(), self.end());
        if only_tracks_or_end {
            // The start frame never depends on a track.
            self.cache.mark_stale_from(from_frame.max(self.start() + 1));
            // The start checkpoint survives; the new stepper resumes
            // from the nearest one before the change with the new tracks.
        } else {
            self.cache.mark_stale_from(self.start());
            self.cache_start_frame()?;
        }
        Ok(())
    }
}

/// The whitewater and the rules, which may hold rules on it: when this
/// changes with nothing else, the whitewater is made again.
fn whitewater_hash(setup: &SimSetup) -> u64 {
    hash_json(&(&setup.whitewaters, &setup.rules))
}

impl Simulation {
    /// [`SimSetup::hash_without_layers`] and the whitewater's hash, as a
    /// file keeps them.
    pub(crate) fn layer_hashes(&self) -> [u64; 2] {
        [
            self.setup.hash_without_layers(),
            whitewater_hash(&self.setup),
        ]
    }

    /// Takes a setup that differs in its one-way layers alone: the
    /// whitewater, the kit worlds or both. The solver, its checkpoints and
    /// every frame's bodies and liquid are as they were: the frames after
    /// the start turn stale in their layers only, and `begin_frame` makes
    /// the whitewater (when it changed) and the kit worlds of an older key
    /// again without stepping.
    fn update_layers(&mut self, new: SimSetup, new_hash: u64) -> Result<()> {
        let whitewater = whitewater_hash(&new) != whitewater_hash(&self.setup);
        let kits_too =
            new.worlds.iter().any(|w| w.is_kit()) || self.setup.worlds.iter().any(|w| w.is_kit());
        match self.stepper.as_mut() {
            Some(stepper) if !kits_too => {
                stepper.whitewaters = WhitewaterRuns::new(&new, &mut self.shapes);
                // Only the rules on the whitewater differ, if any.
                let clock = crate::clock::Clock::new(&new.settings);
                stepper.rules = crate::rules::Rules::new(&new.rules, &clock)?;
            }
            // The step that is out has the layers before: what it brings
            // back is thrown away, and a new stepper carries on. Kit
            // worlds are made again whole, and brought to where the
            // stepper was by `load_lists` on its next step.
            _ => {
                let mut stepper = Stepper::new(&new, &mut self.shapes)?;
                self.arm(&mut stepper);
                self.replace_stepper(stepper);
            }
        }
        self.setup = Arc::new(new);
        self.hash = new_hash;
        self.fresh_start_layers(whitewater)?;
        self.cache
            .mark_layers_stale_from(self.start() + 1, whitewater);
        Ok(())
    }

    /// The start frame's layers for this setup: no whitewater whatever
    /// the setup, and each kit world's start where its key changed.
    fn fresh_start_layers(&mut self, whitewater: bool) -> Result<()> {
        let start = self.start();
        let Some(stepper) = self.stepper.as_mut() else {
            return Ok(());
        };
        let fresh = stepper.fresh_whitewater();
        let mut worlds = None;
        if let Some(cached) = self.cache.frames.get_mut(&start) {
            if whitewater {
                cached.put_whitewaters(fresh.clone());
            }
            if stepper.has_kit_worlds() {
                let now = cached.solved().state.clone();
                let made = stepper.start_kit_worlds(now, start)?;
                cached.put_worlds(made.clone());
                worlds = Some(made);
            }
        }
        if stepper.at == Some(start) {
            stepper.whitewater_state = fresh;
            if let Some(worlds) = worlds {
                stepper.world_state = worlds;
            }
        }
        Ok(())
    }
}

/// A frame of the simulation is out with its step (`begin_frame`): what
/// needs the stepper waits for `end_frame`.
fn stepping_elsewhere() -> PhysicsError {
    PhysicsError::Solver("a frame of this simulation is being stepped elsewhere".into())
}

pub(crate) fn spill_lost() -> PhysicsError {
    PhysicsError::Solver(
        "frames of the cache couldn't be read back from its spill file; \
         clear the cache and simulate again"
            .into(),
    )
}

fn progress(done: u32, left: u32, outcome: Outcome) -> Progress {
    Progress {
        done,
        left,
        outcome,
    }
}
