//! What steps a simulation's frames (`Stepper`), and one frame stepped
//! away from its simulation (`FrameStep`).
//!
//! A frame of material points, liquid or smoke can take many seconds.
//! Whoever holds the `Simulation` (core keeps it behind a lock the window
//! reads the cache through) holds it only to take a frame's step out
//! (`Simulation::begin_frame`) and to put what came of it back
//! (`Simulation::end_frame`). The step itself (`FrameStep::run`) needs
//! neither the simulation nor its cache, and gives the frame up between
//! two steps of its long loops when it is told to (abort.rs).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::abort::Abort;
use crate::cache::{checkpoint_due_after, list_bytes};
use crate::clock::Clock;
use crate::cloth::ClothFrame;
use crate::cloth_world::ClothWorld;
use crate::error::Result;
use crate::events::{SimEvent, events_between};
use crate::flip::FlipFrame;
use crate::flip_world::FlipWorld;
use crate::mpm::MpmFrame;
use crate::mpm_world::MpmWorld;
use crate::particle_world::{Impact, ParticleWorld, crack};
use crate::particles::ParticleFrame;
use crate::reshape::{ShapeFrame, ShapeHook, ShapeStep};
use crate::results::{FrameState, FrameStatus};
use crate::rule_fields::{FieldShapes, Fields};
use crate::rules::Rules;
use crate::setup::SimSetup;
use crate::shape_cache::ShapeCache;
use crate::simulation::FrameView;
use crate::smoke_world::{SmokeGrid, SmokeWorld};
use crate::solver::{ComputePath, SolvedFrame, Solver, new_solver_reusing};
use crate::solver_world::WorldFrame;
use crate::whitewater::WhitewaterFrame;
use crate::whitewater_world::WhitewaterRuns;

/// A snapshot this small is taken before a frame that can be given up,
/// to go back to: giving the frame up then costs nothing when the run
/// goes on. A bigger one (smoke's voxels, a collision mesh of many
/// triangles) isn't worth a copy every frame; the run then goes on from
/// the checkpoint before.
const ROLLBACK_ROOM: usize = 8 << 20;

/// The worlds on the common solver interface, as the stepper steps them.
#[path = "stepper_worlds.rs"]
mod worlds;

/// The solver and the worlds stepped after it, with their state.
pub(crate) struct Stepper {
    pub solver: Box<dyn Solver>,
    /// The frame the state belongs to; `None` when it must be restored
    /// from a checkpoint before it can step.
    pub at: Option<i32>,
    /// The particle systems (stage 4), stepped after the solver; `None`
    /// without any.
    pub particles: Option<ParticleWorld>,
    /// The particles where the solver is now (`at`).
    pub particle_state: Vec<ParticleFrame>,
    /// The cloth (stage 6), stepped after the particles; `None` without
    /// any.
    pub cloths: Option<ClothWorld>,
    /// The cloth where the solver is now (`at`).
    pub cloth_state: Vec<ClothFrame>,
    /// The liquids as the frame in hand began, while cloth meets them
    /// (`FlipWorld::resettle`); not kept between frames.
    flip_start: Option<Vec<crate::flip::FlipFrame>>,
    /// Where the matter fills the smoke at the start of the frame in
    /// hand, for Flow forces on points (`smoke_free_air.rs`); `None`
    /// without a Flow force or smoke. Made again every frame.
    pub(crate) free_air: Option<crate::smoke_free_air::FreeAir>,
    /// Whether the setup has a Smoke Flow force or a rule that reads a
    /// smoke domain: both read the air past the matter.
    reads_flow: bool,
    /// The liquids rules or Liquid Flow forces read as fields
    /// (liquid_field.rs).
    liquid_reads: Vec<(crate::flip::FlipId, crate::liquid_field::Walls)>,
    /// Those liquids as fields, made from `flip_state` at the start of
    /// each frame and again after the liquid steps; `None` when nothing
    /// reads one.
    liquid_fields: Option<crate::liquid_field::LiquidFields>,
    /// The materials likewise (`MpmWorld::resettle`).
    mpm_start: Option<Vec<crate::mpm::MpmFrame>>,
    /// The particles likewise (`ParticleWorld::resettle`).
    particle_start: Option<Vec<ParticleFrame>>,
    /// Sand, snow, soil and liquid (stage 8), stepped after the
    /// solver, whose bodies it may push; `None` without any.
    pub mpms: Option<MpmWorld>,
    /// The material points where the solver is now (`at`).
    pub mpm_state: Vec<MpmFrame>,
    /// Smoke and fire (stage 9), stepped after the cloth; `None` without
    /// any.
    pub smokes: Option<SmokeWorld>,
    /// The smoke where the solver is now (`at`); it goes into every
    /// checkpoint.
    pub smoke_state: Vec<Vec<SmokeGrid>>,
    /// FLIP liquid (stage 10), stepped after the smoke; `None` without
    /// any.
    pub flips: Option<FlipWorld>,
    /// The liquid where the solver is now (`at`); a cached frame holds
    /// all of it.
    pub flip_state: Vec<FlipFrame>,
    /// Whitewater, stepped after the liquid it is made from; `None`
    /// without any.
    pub whitewaters: Option<WhitewaterRuns>,
    /// The whitewater where the solver is now (`at`); a cached frame
    /// holds all of it.
    pub whitewater_state: Vec<WhitewaterFrame>,
    /// The worlds on the common solver interface (solver_world.rs), in
    /// the order they step, after every built-in world; kit worlds last.
    pub(crate) worlds: Vec<crate::solver_registry::Made>,
    /// Their frames where the solver is now (`at`), one per world.
    pub world_state: Vec<WorldFrame>,
    /// The setup's clock: how long each step is, for the worlds.
    pub(crate) clock: Clock,
    /// The user's step hook (hooks.rs); the solver gets it together with
    /// the worlds' own each frame.
    user_hook: Option<Arc<dyn crate::hooks::StepHook>>,
    /// The setup's rules, run on the particles and material points at the
    /// start frame and after each frame's step.
    pub rules: Rules,
    /// Contacts as values (hits.rs), for the targets whose rules read
    /// them; `None` when none does.
    hits: Option<crate::hits::HitRun>,
    /// The dynamic bodies rules run on (body_rules.rs); `None` when no
    /// rule does.
    bodies: Option<crate::body_rules::BodyRun>,
    /// The colliders of the bodies rules measure to (rule_fields.rs);
    /// `None` when no rule does.
    field_shapes: Option<FieldShapes>,
    /// Their values where the solver is now (`at`); a cached frame holds
    /// them.
    pub body_values: crate::values::Values,
    /// The constraints whose settings change during the run
    /// (constraint_drive.rs); `None` when none does.
    constraints: Option<crate::constraint_drive::ConstraintRun>,
    /// Their rule values where the solver is now (`at`).
    pub constraint_values: crate::values::Values,
    /// The shape hook (reshape.rs) that gives reshaping bodies their next
    /// shape; without it they keep theirs.
    pub shape_hook: Option<Arc<dyn ShapeHook>>,
    /// The reshaping bodies at the start frame.
    start_shapes: Vec<ShapeFrame>,
    /// The reshaping bodies where the solver is now (`at`).
    pub shape_state: Vec<ShapeFrame>,
}

impl Stepper {
    /// A stepper for `setup` that has to be brought to a frame first
    /// (`start_frame`, or a checkpoint's `restore`).
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Result<Stepper> {
        let rules = Rules::new(&setup.rules, &Clock::new(&setup.settings))?;
        let hits = crate::hits::HitRun::new(setup, shapes, &rules);
        let bodies = crate::body_rules::BodyRun::new(setup, &rules);
        let constraints = crate::constraint_drive::ConstraintRun::new(setup, &rules);
        let field_shapes = FieldShapes::new(setup, shapes);
        Ok(Stepper {
            solver: new_solver_reusing(setup, shapes)?,
            at: None,
            particles: ParticleWorld::new(setup, shapes)?,
            particle_state: Vec::new(),
            cloths: ClothWorld::new(setup, shapes)?,
            cloth_state: Vec::new(),
            flip_start: None,
            free_air: None,
            reads_flow: (setup.forces.iter())
                .any(|f| matches!(f.kind, crate::forces::ForceKind::Flow { .. }))
                || (setup.rules.iter().flat_map(|r| &r.fields))
                    .any(|f| matches!(f.source, crate::rule_fields::FieldSource::Smoke(_))),
            liquid_reads: liquid_reads(setup),
            liquid_fields: None,
            mpm_start: None,
            particle_start: None,
            mpms: MpmWorld::new(setup, shapes)?,
            mpm_state: Vec::new(),
            smokes: SmokeWorld::new(setup, shapes)?,
            smoke_state: Vec::new(),
            flips: FlipWorld::new(setup, shapes)?,
            flip_state: Vec::new(),
            whitewaters: WhitewaterRuns::new(setup, shapes),
            whitewater_state: Vec::new(),
            worlds: crate::solver_registry::make_all(setup, shapes)?,
            world_state: Vec::new(),
            clock: Clock::new(&setup.settings),
            user_hook: None,
            rules,
            hits,
            bodies,
            field_shapes,
            body_values: crate::values::Values::default(),
            constraints,
            constraint_values: crate::values::Values::default(),
            shape_hook: None,
            start_shapes: (setup.bodies.iter())
                .filter_map(|b| {
                    Some(ShapeFrame {
                        body: b.id,
                        shape: b.reshape.clone()?,
                        hit: Vec::new(),
                    })
                })
                .collect(),
            shape_state: Vec::new(),
        })
    }

    /// The whitewater of a setup's start frame: none yet.
    pub fn fresh_whitewater(&self) -> Vec<WhitewaterFrame> {
        (self.whitewaters.as_ref()).map_or_else(Vec::new, |w| w.start())
    }

    /// The whitewater a cached frame's `state` holds, when it is this
    /// setup's; else none yet (a file of a build before whitewater, or a
    /// whitewater added since).
    pub fn whitewater_in(&self, state: Option<&FrameState>) -> Vec<WhitewaterFrame> {
        match (&self.whitewaters, state) {
            (Some(runs), Some(state)) if runs.fits(&state.whitewaters) => state.whitewaters.clone(),
            _ => self.fresh_whitewater(),
        }
    }

    /// Puts everything at its untouched start and returns that as frame
    /// `start`.
    pub fn start_frame(&mut self, start: i32) -> Result<SolvedFrame> {
        let mut solved = self.solver.current(start);
        // First: the rules below read the smoke, empty at the start.
        self.smoke_state = self.smokes.as_ref().map_or_else(Vec::new, |w| w.start());
        if let Some(run) = &self.bodies {
            let fields = Fields::new(
                self.smokes.as_ref(),
                &self.smoke_state,
                self.field_shapes.as_ref(),
                &solved.state,
            )
            .with_liquids(self.liquid_fields.as_ref())
            .with_free_air(self.free_air.as_ref());
            self.body_values = run.start(&self.rules, &solved.state, (start, &fields));
            run.hold(&self.body_values, self.solver.as_mut());
            solved.state.body_values = self.body_values.clone();
        }
        if let Some(run) = &self.constraints {
            let fields = Fields::new(
                self.smokes.as_ref(),
                &self.smoke_state,
                self.field_shapes.as_ref(),
                &solved.state,
            )
            .with_liquids(self.liquid_fields.as_ref())
            .with_free_air(self.free_air.as_ref());
            self.constraint_values = run.start(&self.rules, &solved.state, (start, &fields));
            run.drive(
                &self.constraint_values,
                self.solver.as_mut(),
                start + 1,
                true,
            );
            solved.state.constraint_values = self.constraint_values.clone();
        }
        self.particle_state = self.particles.as_ref().map_or_else(Vec::new, |w| w.start());
        if let Some(h) = &self.hits {
            h.mark_particles(&mut self.particle_state, &solved.state, &self.cloth_state);
        }
        let fields = Fields::new(
            self.smokes.as_ref(),
            &self.smoke_state,
            self.field_shapes.as_ref(),
            &solved.state,
        )
        .with_liquids(self.liquid_fields.as_ref())
        .with_free_air(self.free_air.as_ref());
        self.rules
            .apply_particles(&mut self.particle_state, start, &fields);
        solved.state.particles = self.particle_state.clone();
        self.cloth_state = self.cloths.as_ref().map_or_else(Vec::new, |w| w.start());
        if let Some(h) = &self.hits {
            h.mark_cloths(&mut self.cloth_state, &solved.state);
        }
        let fields = Fields::new(
            self.smokes.as_ref(),
            &self.smoke_state,
            self.field_shapes.as_ref(),
            &solved.state,
        )
        .with_liquids(self.liquid_fields.as_ref())
        .with_free_air(self.free_air.as_ref());
        self.rules
            .apply_cloths(&mut self.cloth_state, start, &fields);
        solved.state.cloths = self.cloth_state.clone();
        self.mpm_state = self.mpms.as_ref().map_or_else(Vec::new, |w| w.start());
        if let Some(h) = &self.hits {
            h.mark_material(&mut self.mpm_state, &solved.state);
        }
        let fields = Fields::new(
            self.smokes.as_ref(),
            &self.smoke_state,
            self.field_shapes.as_ref(),
            &solved.state,
        )
        .with_liquids(self.liquid_fields.as_ref())
        .with_free_air(self.free_air.as_ref());
        self.rules
            .apply_material(&mut self.mpm_state, start, &fields);
        solved.state.mpms = self.mpm_state.clone();
        solved.state.smokes = self
            .smokes
            .as_ref()
            .map_or_else(Vec::new, |w| w.frames(&self.smoke_state));
        self.flip_state = self
            .flips
            .as_ref()
            .map_or_else(Vec::new, |w| w.start(&solved.state));
        if let Some(world) = &self.flips {
            for (f, run) in self.flip_state.iter_mut().zip(&world.runs) {
                crate::flip_values::follow(f, &[], Default::default(), &run.desc.values);
            }
        }
        self.see_liquids();
        self.rules_on_liquids(&solved.state, start);
        solved.state.flips = self.flip_state.clone();
        self.whitewater_state = self.fresh_whitewater();
        solved.state.whitewaters = self.whitewater_state.clone();
        self.shape_state = self.start_shapes.clone();
        solved.state.shapes = self.shape_state.clone();
        self.start_worlds(&mut solved, start)?;
        self.at = Some(start);
        Ok(solved)
    }

    /// The body values a cached frame's `state` holds, when they fit this
    /// setup's bodies; else none (the rules give them again).
    pub fn body_values_in(&self, state: Option<&FrameState>) -> crate::values::Values {
        let len = self.bodies.as_ref().map_or(0, |run| run.len());
        match state {
            Some(state) if state.body_values.is_consistent(len) => state.body_values.clone(),
            _ => crate::values::Values::default(),
        }
    }

    /// The constraint values a cached frame (`frame`) holds, when they fit
    /// this setup's constraints; else their settings at that frame.
    pub fn constraint_values_in(
        &self,
        state: Option<&FrameState>,
        frame: i32,
    ) -> crate::values::Values {
        match &self.constraints {
            Some(run) => run.values_in(state.map(|s| &s.constraint_values), frame),
            None => crate::values::Values::default(),
        }
    }

    /// Gives the solver the constraints' settings for the step after `at`
    /// again, after a restore: nothing wakes.
    pub fn redrive(&mut self, at: i32) {
        if let Some(run) = &self.constraints {
            run.drive(&self.constraint_values, self.solver.as_mut(), at + 1, false);
        }
    }

    /// The reshaping bodies a cached frame's `state` holds, when they are
    /// this setup's; else their start shapes.
    pub fn shapes_in(&self, state: Option<&FrameState>) -> Vec<ShapeFrame> {
        let fits = |shapes: &[ShapeFrame]| {
            shapes.len() == self.start_shapes.len()
                && (shapes.iter().zip(&self.start_shapes)).all(|(a, b)| a.body == b.body)
        };
        match state {
            Some(state) if fits(&state.shapes) => state.shapes.clone(),
            _ => self.start_shapes.clone(),
        }
    }

    /// After the solver stepped into `frame`: each reshaping body's hits,
    /// the next shape the hook gives for them, and that shape as the
    /// body's collider from now on. A shape the hook gets wrong stops the
    /// run, like any setup error.
    fn step_shapes(&mut self, solved: &mut SolvedFrame, frame: i32) -> Result<()> {
        if self.shape_state.is_empty() {
            return Ok(());
        }
        let mut next = Vec::with_capacity(self.shape_state.len());
        for now in &self.shape_state {
            let Some(body) = solved.state.body(now.body) else {
                next.push(now.clone());
                continue;
            };
            let hit = crate::reshape::hits(&now.shape, body.pose, now.body, &solved.contacts);
            let step = ShapeStep {
                frame,
                body: now.body,
                shape: &now.shape,
                hit: &hit,
                pose: body.pose,
            };
            let shape = match self.shape_hook.as_ref().and_then(|h| h.reshape(&step)) {
                Some(shape) => {
                    shape.check(&format!("the new shape of body {}", now.body.0))?;
                    self.solver.reshape(now.body, &shape.points)?;
                    shape
                }
                None => now.shape.clone(),
            };
            next.push(ShapeFrame {
                body: now.body,
                shape,
                hit,
            });
        }
        self.shape_state = next;
        solved.state.shapes = self.shape_state.clone();
        Ok(())
    }

    /// Which path makes the frames.
    pub fn compute_path(&self) -> ComputePath {
        #[cfg(feature = "gpu")]
        if let Some(path) = self.particles.as_ref().and_then(|w| w.compute_path()) {
            return path;
        }
        #[cfg(feature = "gpu")]
        if let Some(path) = self.smokes.as_ref().and_then(|w| w.compute_path()) {
            return path;
        }
        #[cfg(feature = "gpu")]
        if let Some(path) = self.mpms.as_ref().and_then(|w| w.compute_path()) {
            return path;
        }
        #[cfg(feature = "gpu")]
        if let Some(path) = self.cloths.as_ref().and_then(|w| w.compute_path()) {
            return path;
        }
        #[cfg(feature = "gpu")]
        if let Some(path) = self.flips.as_ref().and_then(|w| w.compute_path()) {
            return path;
        }
        if let Some(path) = self.worlds.iter().find_map(|w| w.world.compute_path()) {
            return path;
        }
        self.solver.compute_path()
    }

    /// The steps the next frame takes from where the stepper is now: each
    /// smoke domain's, then each liquid's.
    #[cfg(test)]
    pub fn next_steps(&self) -> (Vec<u32>, Vec<u32>) {
        let smokes = (self.smokes.as_ref()).map_or_else(Vec::new, |w| w.steps(&self.smoke_state));
        let flips = (self.flips.as_ref()).map_or_else(Vec::new, |w| w.steps(&self.flip_state));
        (smokes, flips)
    }

    /// Whether a frame's step has a loop that can be told to give up: a
    /// world stepped after the solver.
    fn can_give_up(&self) -> bool {
        self.particles.is_some()
            || self.cloths.is_some()
            || self.mpms.is_some()
            || self.smokes.is_some()
            || self.flips.is_some()
            || self.worlds.iter().any(|w| w.world.can_give_up())
    }

    /// The solver's snapshot, with the smoke's whole state after it.
    pub fn snapshot(&self) -> Result<Vec<u8>> {
        let mut bytes = self.solver.snapshot()?;
        if self.smokes.is_some() {
            crate::smoke_world::append_state(&mut bytes, &self.smoke_state)?;
        }
        // Kit worlds resume from their cached frames alone, so a
        // checkpoint holds the same with the kit there or missing.
        let built_in: Vec<_> = self.worlds.iter().filter(|w| !w.kit).collect();
        if !built_in.is_empty() {
            let worlds = (built_in.iter())
                .map(|w| w.world.snapshot())
                .collect::<Result<Vec<_>>>()?;
            crate::solver_world::append_snapshots(&mut bytes, &worlds)?;
        }
        Ok(bytes)
    }

    /// Goes back to a `snapshot` of this stepper's: the solver and the
    /// smoke. The particles, cloth, material points and liquid come from
    /// the cached frame (`Simulation::load_lists`).
    pub fn restore(&mut self, snapshot: &[u8]) -> Result<()> {
        let mut built_in: Vec<_> = self.worlds.iter_mut().filter(|w| !w.kit).collect();
        let (snapshot, worlds) = match built_in.len() {
            0 => (snapshot, Vec::new()),
            n => crate::solver_world::split_snapshots(snapshot, n)?,
        };
        for (made, bytes) in built_in.iter_mut().zip(&worlds) {
            made.world.restore(bytes)?;
        }
        let (snapshot, smoke) = match &self.smokes {
            Some(_) => crate::smoke_world::split_state(snapshot)?,
            None => (snapshot, Vec::new()),
        };
        self.solver.restore(snapshot)?;
        self.smoke_state = smoke;
        Ok(())
    }

    /// Steps everything from the frame before into `frame`. `before` is
    /// the frame before's bodies, broken constraints and contacts, when
    /// it is cached. `None` when `abort` told a loop to give up: the
    /// state is part-way then.
    fn step(
        &mut self,
        setup: &SimSetup,
        frame: i32,
        before: Option<&SolvedFrame>,
        abort: &Abort,
    ) -> Result<Option<SolvedFrame>> {
        #[cfg(test)]
        crate::simulation::STEPPED.with(|n| n.set(n.get() + 1));
        self.pace(frame);
        self.see_liquids();
        if let Some(run) = &self.bodies {
            run.hold(&self.body_values, self.solver.as_mut());
        }
        // Before anything moves: the elements that emit read the frame
        // before.
        let parents = self.element_parents(before, frame);
        let takes = self.liquid_takes(setup);
        self.give_bodies_air();
        self.give_bodies_lift(frame);
        self.give_points_air();
        self.give_bodies_hooks(frame);
        let mut solved = self.solver.step_frame(frame)?;
        self.step_shapes(&mut solved, frame)?;
        self.step_body_rules(&mut solved, frame);
        self.step_constraint_rules(&mut solved, frame);
        // First: it may push the bodies, and the others meet them where
        // they end up.
        self.step_mpms(&mut solved, before, frame, abort);
        self.step_flips(&mut solved, (before, &takes), frame, abort);
        self.step_particles(setup, &mut solved, (before, &parents), frame, abort);
        self.step_cloths(&mut solved, before, frame, abort);
        // Before the smoke: a source may follow it. It reads the smoke of
        // the frame before, like every rule.
        self.step_whitewaters(&mut solved, frame, abort);
        self.step_smokes(&mut solved, before, frame, abort);
        self.step_worlds(&mut solved, before, frame, abort)?;
        Ok((!abort.gave_up()).then_some(solved))
    }

    /// What each liquid takes in this frame (flip_take.rs): the lists as
    /// the frame before left them.
    fn liquid_takes(&self, setup: &SimSetup) -> Vec<crate::flip_take::Taken> {
        let Some(world) = &self.flips else {
            return Vec::new();
        };
        let sources = crate::flip_take::Sources {
            particles: &self.particle_state,
            cloths: &self.cloth_state,
            mpms: &self.mpm_state,
            setup,
        };
        crate::flip_take::gather(world.runs.iter().map(|r| &r.desc), sources)
    }

    /// Flow forces push cloth, particles, material points and liquid with
    /// the smoke of the frame before, read past the matter that fills it
    /// where that frame left it (`smoke_free_air.rs`).
    fn give_points_air(&mut self) {
        self.free_air = None;
        let Some(world) = self.smokes.as_ref().filter(|_| self.reads_flow) else {
            return;
        };
        // Lent to the frame state and given back: no copy.
        let now = FrameState {
            frame: self.at.unwrap_or_default(),
            bodies: Vec::new(),
            broken: Vec::new(),
            flips: std::mem::take(&mut self.flip_state),
            particles: std::mem::take(&mut self.particle_state),
            cloths: std::mem::take(&mut self.cloth_state),
            mpms: std::mem::take(&mut self.mpm_state),
            smokes: Vec::new(),
            whitewaters: Vec::new(),
            worlds: Vec::new(),
            shapes: Vec::new(),
            body_values: Default::default(),
            constraint_values: Default::default(),
        };
        self.free_air = Some(world.free_air(&self.smoke_state, &now));
        self.flip_state = now.flips;
        self.particle_state = now.particles;
        self.cloth_state = now.cloths;
        self.mpm_state = now.mpms;
    }

    /// Flow forces push bodies with the smoke of the frame before, read
    /// once a frame around each body where it is now, or with a liquid's
    /// flow at its centre of mass as the frame begins.
    fn give_bodies_air(&mut self) {
        use crate::forces::FlowFrom;
        let grids = &self.smoke_state;
        let smokes = self.smokes.as_ref();
        let liquids = self.liquid_fields.as_ref();
        let air = |from, at, reach| match from {
            FlowFrom::Smoke(id) => smokes.and_then(|w| w.air_around(grids, id, at, reach)),
            // The liquid's flow at the body's centre of mass.
            FlowFrom::Liquid(id) => liquids.and_then(|l| l.flow(id, at)),
        };
        self.solver.read_air(&air);
    }

    /// A liquid that pushes bodies gives the rigid solver Archimedes'
    /// share of its push ahead, worked out where the frame into `frame`
    /// starts (`flip_lift.rs`).
    fn give_bodies_lift(&mut self, frame: i32) {
        let lifts = match &self.flips {
            Some(world) if world.pushes_bodies() => {
                let state = self.solver.current(frame - 1).state;
                let movers = self.solver.movers();
                world.lifts(&self.flip_state, &state, &movers)
            }
            _ => Vec::new(),
        };
        let lifts: Vec<_> = (lifts.iter())
            .map(|l| (l.body, l.force, l.torque))
            .collect();
        self.solver.read_lift(&lifts);
    }

    /// Gives every world the length of the step into `frame` (slow
    /// motion, clock.rs). The solver and the whitewater ask their own
    /// clock.
    fn pace(&mut self, frame: i32) {
        if let Some(w) = &mut self.particles {
            w.pace(frame);
            // Where the cloth was left a frame ago (`particle_cloth.rs`).
            w.see_cloths(&self.cloth_state);
        }
        if let Some(w) = &mut self.cloths {
            w.pace(frame);
        }
        if let Some(w) = &mut self.mpms {
            w.pace(frame);
            // Where the cloth was left a frame ago (`mpm_cloth.rs`).
            w.see_cloths(&self.cloth_state);
            // And the liquid (`mpm_water.rs`).
            w.see_liquids(&self.flip_state);
        }
        if let Some(w) = &mut self.smokes {
            w.pace(frame);
        }
        if let Some(w) = &mut self.flips {
            w.pace(frame);
            // Where the cloth was left a frame ago (`flip_cloth.rs`).
            w.see_cloths(&self.cloth_state);
        }
    }

    /// Runs goals and rules on the bodies just stepped into `frame`; a
    /// body they move is taken from the solver again.
    fn step_body_rules(&mut self, solved: &mut SolvedFrame, frame: i32) {
        let Some(run) = &self.bodies else {
            return;
        };
        let solver = self.solver.as_mut();
        let values = &mut self.body_values;
        let centres = self.rules.cloth_centres(&self.cloth_state);
        let fields = Fields::new(
            self.smokes.as_ref(),
            &self.smoke_state,
            self.field_shapes.as_ref(),
            &solved.state,
        )
        .with_liquids(self.liquid_fields.as_ref())
        .with_free_air(self.free_air.as_ref())
        .with_centres(&centres);
        if run.after_step(&self.rules, &solved.state, values, solver, (frame, &fields)) {
            solved.state.bodies = self.solver.current(frame).state.bodies;
        }
        solved.state.body_values = self.body_values.clone();
    }

    /// Runs the rules on the constraints at the end of `frame` and gives
    /// the solver their settings for the next step.
    fn step_constraint_rules(&mut self, solved: &mut SolvedFrame, frame: i32) {
        let Some(run) = &self.constraints else {
            return;
        };
        let centres = self.rules.cloth_centres(&self.cloth_state);
        let fields = Fields::new(
            self.smokes.as_ref(),
            &self.smoke_state,
            self.field_shapes.as_ref(),
            &solved.state,
        )
        .with_liquids(self.liquid_fields.as_ref())
        .with_free_air(self.free_air.as_ref())
        .with_centres(&centres);
        run.after_step(
            &self.rules,
            &solved.state,
            &mut self.constraint_values,
            (frame, &fields),
        );
        run.drive(
            &self.constraint_values,
            self.solver.as_mut(),
            frame + 1,
            true,
        );
        solved.state.constraint_values = self.constraint_values.clone();
    }

    /// Steps the particles into `frame` against the bodies of the frame
    /// The elements Element Values emitters emit from in the step into
    /// `frame`: the lists where the stepper is now, the frame before's
    /// bodies.
    fn element_parents(
        &self,
        before: Option<&SolvedFrame>,
        frame: i32,
    ) -> crate::particle_world::element_emit::Parents {
        let Some(world) = &self.particles else {
            return Default::default();
        };
        let lists = crate::particle_world::element_emit::Lists {
            particles: &self.particle_state,
            cloths: &self.cloth_state,
            mpms: &self.mpm_state,
            flips: &self.flip_state,
            whitewaters: &self.whitewater_state,
            bodies: before.map(|b| &b.state),
            body_values: &self.body_values,
        };
        world.parents(lists, frame)
    }

    /// before and of `solved`, and puts them in `solved`, with the bodies
    /// where the particles pushed them.
    fn step_particles(
        &mut self,
        setup: &SimSetup,
        solved: &mut SolvedFrame,
        (before, parents): (
            Option<&SolvedFrame>,
            &crate::particle_world::element_emit::Parents,
        ),
        frame: i32,
        abort: &Abort,
    ) {
        let Some(world) = &self.particles else {
            return;
        };
        if abort.asked() {
            return;
        }
        let before = before.map(|b| FrameView {
            state: &b.state,
            contacts: &b.contacts,
            status: FrameStatus::Valid,
        });
        let now = FrameView {
            state: &solved.state,
            contacts: &solved.contacts,
            status: FrameStatus::Valid,
        };
        let impacts: Vec<Impact> = events_between(before, now, 0.0)
            .into_iter()
            .filter_map(|e| match e {
                SimEvent::Impact { point, impulse, .. } => Some(Impact {
                    point,
                    impulse,
                    velocity: [0.0; 3],
                    broke: false,
                }),
                SimEvent::Broke { constraint } => crack(setup, constraint, &solved.state),
            })
            .collect();
        let before_state = before.map_or(&solved.state, |b| b.state);
        let centres = self.rules.cloth_centres(&self.cloth_state);
        let fields = Fields::new(
            self.smokes.as_ref(),
            &self.smoke_state,
            self.field_shapes.as_ref(),
            &solved.state,
        )
        .with_liquids(self.liquid_fields.as_ref())
        .with_free_air(self.free_air.as_ref())
        .with_centres(&centres);
        let movers = if world.pushes_bodies() {
            self.solver.movers()
        } else {
            Vec::new()
        };
        self.particle_start =
            (self.cloths.is_some() && world.meets_cloth()).then(|| self.particle_state.clone());
        let pushes = world.step(
            &mut self.particle_state,
            (before_state, &solved.state),
            (&impacts, parents),
            movers,
            (frame, &self.rules, &fields),
            abort,
        );
        if abort.gave_up() {
            return;
        }
        if !pushes.is_empty() {
            self.solver.push(&pushes);
            solved.state.bodies = self.solver.current(frame).state.bodies;
        }
        if let Some(h) = &self.hits {
            h.mark_particles(&mut self.particle_state, &solved.state, &self.cloth_state);
        }
        // Made again: the particles may have pushed the bodies.
        let centres = self.rules.cloth_centres(&self.cloth_state);
        let fields = Fields::new(
            self.smokes.as_ref(),
            &self.smoke_state,
            self.field_shapes.as_ref(),
            &solved.state,
        )
        .with_liquids(self.liquid_fields.as_ref())
        .with_free_air(self.free_air.as_ref())
        .with_centres(&centres);
        self.rules
            .apply_particles(&mut self.particle_state, frame, &fields);
        solved.state.particles = self.particle_state.clone();
    }

    /// Steps the cloth into `frame` against the bodies of the frame before
    /// and of `solved`, and puts it in `solved`, with the bodies where the
    /// cloth pushed them.
    fn step_cloths(
        &mut self,
        solved: &mut SolvedFrame,
        before: Option<&SolvedFrame>,
        frame: i32,
        abort: &Abort,
    ) {
        if self.cloths.is_none() || abort.asked() {
            return;
        }
        // The first frame has no frame before: the bodies stand still.
        let still;
        let before = match before {
            Some(b) => &b.state,
            None => {
                still = solved.state.clone();
                &still
            }
        };
        let meet =
            self.flip_start.is_some() || self.mpm_start.is_some() || self.particle_start.is_some();
        let turns = self.takes_turns();
        let was = (meet || turns).then(|| self.cloth_state.clone());
        if turns {
            self.step_in_turns(solved, before, frame, abort);
        } else {
            self.step_cloth_world(solved, before, frame, abort);
        }
        if abort.gave_up() {
            return;
        }
        if self.material_takes_turns() {
            self.finish_mpms(solved, frame);
        }
        if let (Some(flips), Some(was), Some(start)) = (&self.flips, &was, self.flip_start.take()) {
            flips.resettle(&mut self.flip_state, &start, (was, &self.cloth_state));
            solved.state.flips = self.flip_state.clone();
        }
        if let (Some(particles), Some(was), Some(start)) =
            (&self.particles, &was, self.particle_start.take())
        {
            particles.resettle(&mut self.particle_state, &start, (was, &self.cloth_state));
            solved.state.particles = self.particle_state.clone();
        }
        if let (Some(mpms), Some(was), Some(start)) = (&self.mpms, &was, self.mpm_start.take()) {
            mpms.resettle(&mut self.mpm_state, &start, (was, &self.cloth_state));
            solved.state.mpms = self.mpm_state.clone();
        }
        if let Some(h) = &self.hits {
            h.mark_cloths(&mut self.cloth_state, &solved.state);
        }
        let centres = self.rules.cloth_centres(&self.cloth_state);
        let fields = Fields::new(
            self.smokes.as_ref(),
            &self.smoke_state,
            self.field_shapes.as_ref(),
            &solved.state,
        )
        .with_liquids(self.liquid_fields.as_ref())
        .with_free_air(self.free_air.as_ref())
        .with_centres(&centres);
        self.rules
            .apply_cloths(&mut self.cloth_state, frame, &fields);
        solved.state.cloths = self.cloth_state.clone();
    }

    /// The cloth's own step into `frame`, after the liquid and the
    /// material, with what they did to it.
    fn step_cloth_world(
        &mut self,
        solved: &mut SolvedFrame,
        before: &FrameState,
        frame: i32,
        abort: &Abort,
    ) {
        let movers = match &self.cloths {
            Some(w) if w.pushes_bodies() => self.solver.movers(),
            _ => Vec::new(),
        };
        if let (Some(flips), Some(cloths)) = (&self.flips, &mut self.cloths) {
            cloths.push_by_liquid(flips.take_cloth_push());
        }
        if let Some(cloths) = &mut self.cloths {
            // The material's and the particles' pushes (`cloth_grains.rs`).
            let mut grains = (self.mpms.as_ref()).map_or_else(Vec::new, |m| m.take_cloth_grains());
            if let Some(particles) = &self.particles {
                grains.extend(particles.take_cloth_pushes());
            }
            cloths.push_by_grains(grains);
            if let Some(mpms) = &self.mpms {
                cloths
                    .weigh_by_grains(mpms.take_cloth_grain_masses(), mpms.take_cloth_grain_flow());
            }
        }
        let Some(world) = &self.cloths else {
            return;
        };
        let air = Fields::new(self.smokes.as_ref(), &self.smoke_state, None, &solved.state)
            .with_liquids(self.liquid_fields.as_ref())
            .with_free_air(self.free_air.as_ref());
        let pushes = world.step(
            &mut self.cloth_state,
            (before, &solved.state),
            movers,
            (frame, &air),
            abort,
        );
        if abort.gave_up() {
            return;
        }
        if !pushes.is_empty() {
            self.solver.push(&pushes);
            solved.state.bodies = self.solver.current(frame).state.bodies;
        }
    }

    /// Steps the material bodies into `frame` against the bodies of the
    /// frame before and of `solved`, and puts them in `solved`, with the
    /// bodies where the material pushed them.
    fn step_mpms(
        &mut self,
        solved: &mut SolvedFrame,
        before: Option<&SolvedFrame>,
        frame: i32,
        abort: &Abort,
    ) {
        let Some(world) = &self.mpms else {
            return;
        };
        if abort.asked() {
            return;
        }
        if self.material_takes_turns() {
            // Stepped with the cloth (`stepper_slices.rs`).
            return;
        }
        let before = before.map_or(&solved.state, |b| &b.state);
        let movers = if world.pushes_bodies() {
            self.solver.movers()
        } else {
            Vec::new()
        };
        // Flow forces read the smoke of the frame before.
        let air = Fields::new(self.smokes.as_ref(), &self.smoke_state, None, &solved.state)
            .with_liquids(self.liquid_fields.as_ref())
            .with_free_air(self.free_air.as_ref());
        self.mpm_start =
            (self.cloths.is_some() && world.meets_cloth()).then(|| self.mpm_state.clone());
        let pushes = world.step(
            &mut self.mpm_state,
            (before, &solved.state),
            movers,
            (frame, &air),
            abort,
        );
        if abort.gave_up() {
            return;
        }
        if !pushes.is_empty() {
            self.solver.push(&pushes);
            solved.state.bodies = self.solver.current(frame).state.bodies;
        }
        self.finish_mpms(solved, frame);
    }

    /// The material's hits and rules after its step into `frame`, and the
    /// material in `solved`.
    fn finish_mpms(&mut self, solved: &mut SolvedFrame, frame: i32) {
        if let Some(h) = &self.hits {
            h.mark_material(&mut self.mpm_state, &solved.state);
        }
        let centres = self.rules.cloth_centres(&self.cloth_state);
        let fields = Fields::new(
            self.smokes.as_ref(),
            &self.smoke_state,
            self.field_shapes.as_ref(),
            &solved.state,
        )
        .with_liquids(self.liquid_fields.as_ref())
        .with_free_air(self.free_air.as_ref())
        .with_centres(&centres);
        if let Some(world) = &self.mpms {
            world.exchange_heat(&mut self.mpm_state, &fields);
        }
        self.rules
            .apply_material(&mut self.mpm_state, frame, &fields);
        solved.state.mpms = self.mpm_state.clone();
    }

    /// Steps the smoke into `frame` against the bodies of the frame before
    /// and of `solved`, and puts it in `solved`.
    fn step_smokes(
        &mut self,
        solved: &mut SolvedFrame,
        before: Option<&SolvedFrame>,
        frame: i32,
        abort: &Abort,
    ) {
        let Some(world) = &self.smokes else {
            return;
        };
        if abort.asked() {
            return;
        }
        let before = before.map_or(&solved.state, |b| &b.state);
        world.step(&mut self.smoke_state, before, &solved.state, frame, abort);
        if abort.gave_up() {
            return;
        }
        solved.state.smokes = world.frames(&self.smoke_state);
    }

    /// Steps the liquid into `frame` against the bodies of the frame before
    /// and of `solved`, and puts it in `solved`, with the bodies where the
    /// liquid pushed them.
    fn step_flips(
        &mut self,
        solved: &mut SolvedFrame,
        (before, takes): (Option<&SolvedFrame>, &[crate::flip_take::Taken]),
        frame: i32,
        abort: &Abort,
    ) {
        if let Some(w) = &mut self.flips {
            // The material as its step left it (`flip_matter.rs`).
            w.see_matter(&self.mpm_state);
        }
        let Some(world) = &self.flips else {
            return;
        };
        if abort.asked() {
            return;
        }
        let before = before.map_or(&solved.state, |b| &b.state);
        let movers = if world.pushes_bodies() {
            self.solver.movers()
        } else {
            Vec::new()
        };
        self.flip_start =
            (self.cloths.is_some() && world.meets_cloth()).then(|| self.flip_state.clone());
        world.wake_touched(&mut self.flip_state, (before, &solved.state));
        let taken: Vec<_> = (self.flip_state.iter_mut())
            .map(crate::flip_values::take)
            .collect();
        // After the values are put aside: what comes in starts at the
        // liquid's own.
        world.take_in(&mut self.flip_state, takes, frame);
        let air = Fields::new(self.smokes.as_ref(), &self.smoke_state, None, &solved.state)
            .with_liquids(self.liquid_fields.as_ref())
            .with_free_air(self.free_air.as_ref());
        let pushes = world.step_with_values(
            &mut self.flip_state,
            (before, &solved.state),
            movers,
            (frame, &air, &taken),
            abort,
        );
        if abort.gave_up() {
            return;
        }
        for ((f, (ids, values)), run) in (self.flip_state.iter_mut()).zip(taken).zip(&world.runs) {
            crate::flip_values::follow(f, &ids, values, &run.desc.values);
        }
        if !pushes.is_empty() {
            self.solver.push(&pushes);
            solved.state.bodies = self.solver.current(frame).state.bodies;
        }
        self.see_liquids();
        self.rules_on_liquids(&solved.state, frame);
        solved.state.flips = self.flip_state.clone();
    }

    /// Makes the liquids that rules or forces read into fields, as
    /// `flip_state` holds them.
    fn see_liquids(&mut self) {
        if !self.liquid_reads.is_empty() {
            let fields =
                crate::liquid_field::LiquidFields::of(&self.liquid_reads, &self.flip_state);
            self.liquid_fields = Some(fields);
        }
    }

    /// Contacts, then the rules, on the liquids just stepped into `frame`.
    fn rules_on_liquids(&mut self, state: &FrameState, frame: i32) {
        if let Some(h) = &self.hits {
            h.mark_liquids(&mut self.flip_state, state);
        }
        let centres = self.rules.cloth_centres(&self.cloth_state);
        let fields = Fields::new(
            self.smokes.as_ref(),
            &self.smoke_state,
            self.field_shapes.as_ref(),
            state,
        )
        .with_liquids(self.liquid_fields.as_ref())
        .with_free_air(self.free_air.as_ref())
        .with_centres(&centres);
        self.rules
            .apply_liquids(&mut self.flip_state, frame, &fields);
        for f in &mut self.flip_state {
            let Some(remove) = f.values.get(crate::values::REMOVE) else {
                continue;
            };
            let keep: Vec<bool> = remove.iter().map(|r| *r <= 0.5).collect();
            if keep.contains(&false) {
                f.retain(&keep);
            }
        }
    }

    /// Steps the whitewater into `frame` over the liquid and around the
    /// bodies of `solved`, and puts it in `solved`. One pass a frame:
    /// it looks at `abort` before, not within.
    fn step_whitewaters(&mut self, solved: &mut SolvedFrame, frame: i32, abort: &Abort) {
        let Some(runs) = &self.whitewaters else {
            return;
        };
        if abort.asked() {
            return;
        }
        let state = &solved.state;
        let centres = self.rules.cloth_centres(&self.cloth_state);
        let fields = Fields::new(
            self.smokes.as_ref(),
            &self.smoke_state,
            self.field_shapes.as_ref(),
            state,
        )
        .with_liquids(self.liquid_fields.as_ref())
        .with_free_air(self.free_air.as_ref())
        .with_centres(&centres);
        let around = (&self.rules, &fields);
        runs.step(
            &mut self.whitewater_state,
            &state.flips,
            state,
            frame,
            around,
        );
        solved.state.whitewaters = self.whitewater_state.clone();
    }
}

/// A cached frame's bodies, broken constraints and contacts: what a step
/// reads of the frame before.
pub(crate) fn bodies_of(frame: &SolvedFrame) -> SolvedFrame {
    SolvedFrame {
        state: FrameState {
            frame: frame.state.frame,
            bodies: frame.state.bodies.clone(),
            broken: frame.state.broken.clone(),
            flips: Vec::new(),
            particles: Vec::new(),
            cloths: Vec::new(),
            mpms: Vec::new(),
            smokes: Vec::new(),
            whitewaters: Vec::new(),
            worlds: Vec::new(),
            shapes: Vec::new(),
            body_values: Default::default(),
            constraint_values: Default::default(),
        },
        contacts: frame.contacts.clone(),
    }
}

/// What a frame that is stale in its whitewater alone is made valid
/// from: nothing of it is stepped (`Simulation::update_setup`).
pub(crate) struct Remake {
    /// The whitewater of the frame before, when the whitewater is to be
    /// made again.
    pub state: Option<Vec<WhitewaterFrame>>,
    /// The frame as it is cached, down to what its whitewater reads:
    /// the liquid and the bodies.
    pub held: FrameState,
    /// What the kit worlds read, when there are any.
    pub kits: Option<KitRemake>,
}

/// What a frame's kit worlds are made again from.
pub(crate) struct KitRemake {
    /// The frame before's bodies (`bodies_of`), as a step gets them.
    pub before: Option<FrameState>,
    /// The frame before's world frames, to resume from.
    pub prev: Vec<WorldFrame>,
    /// The whole frame as it is cached.
    pub now: FrameState,
}

impl Remake {
    /// `state` is the frame before's whitewater, `cached` the frame.
    pub fn new(state: Option<Vec<WhitewaterFrame>>, cached: &SolvedFrame) -> Remake {
        let mut held = bodies_of(cached).state;
        held.flips = cached.state.flips.clone();
        Remake {
            state,
            held,
            kits: None,
        }
    }
}

/// What a remake made: the whitewater and the frame's world frames, each
/// when it was made again.
pub(crate) struct Remade {
    pub whitewaters: Option<Vec<WhitewaterFrame>>,
    pub worlds: Option<Vec<WorldFrame>>,
}

/// Where a frame's checkpoint is decided without the cache: the place of
/// the checkpoint before, and how big it was.
pub(crate) struct CheckpointPlan {
    pub start: i32,
    pub interval: u32,
    /// The latest checkpoint before the frame: its frame and its size.
    pub last: Option<(i32, usize)>,
}

impl CheckpointPlan {
    /// Whether `solved`, stepped just now, gets a checkpoint.
    fn due(&self, solved: &SolvedFrame) -> bool {
        let frame = solved.state.frame;
        (frame - self.start) % self.interval as i32 == 0
            && checkpoint_due_after(self.last, list_bytes(&solved.state), frame, self.interval)
    }
}

/// One frame's step, taken out of its simulation
/// ([`crate::Simulation::begin_frame`]): run it wherever the simulation
/// isn't held, then hand what comes of it to
/// [`crate::Simulation::end_frame`].
pub struct FrameStep {
    pub(crate) stepper: Stepper,
    pub(crate) setup: Arc<SimSetup>,
    pub(crate) frame: i32,
    pub(crate) before: Option<SolvedFrame>,
    /// Names the stepper among every simulation's: a frame stepped with
    /// one the simulation has replaced since is thrown away.
    pub(crate) ticket: u64,
    /// Set by the simulation when it won't take the frame any more (its
    /// setup changed, or it is gone): the step gives up.
    pub(crate) unwanted: Arc<AtomicBool>,
    pub(crate) checkpoints: CheckpointPlan,
    /// Whether a snapshot to go back to is worth its while: the frame
    /// before was a slow one.
    pub(crate) rollback: bool,
    /// The frame is stale in its whitewater alone: that is made again
    /// and nothing is stepped. The stepper goes along untouched.
    pub(crate) remake: Option<Remake>,
}

/// What came of a [`FrameStep`].
pub struct Stepped {
    pub(crate) stepper: Stepper,
    pub(crate) frame: i32,
    pub(crate) ticket: u64,
    /// The frame; `None` when it was given up.
    pub(crate) result: Result<Option<SolvedFrame>>,
    /// The checkpoint to keep at the frame.
    pub(crate) checkpoint: Option<Vec<u8>>,
    /// Given up, and the solver and the smoke are back at the frame
    /// before.
    pub(crate) rolled_back: bool,
    /// How long the step took.
    pub(crate) took: Duration,
    /// The step was to make the frame's whitewater again, not to step
    /// it (`FrameStep::remake`).
    pub(crate) layers_only: bool,
    /// The layers made again; `None` when that was given up.
    pub(crate) remade: Option<Remade>,
    /// Kept until the simulation has it back, so it can tell a step that
    /// is still out from one that was dropped.
    pub(crate) _unwanted: Arc<AtomicBool>,
}

impl FrameStep {
    /// The frame it steps into.
    pub fn frame(&self) -> i32 {
        self.frame
    }

    /// Steps the frame. `abort` gives it up between two steps of a long
    /// loop (a substep of material points, liquid, smoke, cloth or
    /// particles); so does a change to the simulation's setup. With
    /// `last` the run stops after this frame, and a checkpoint is left at
    /// it so the next run carries on without stepping again.
    pub fn run(self, last: &AtomicBool, abort: &AtomicBool) -> Stepped {
        let unwanted = self.unwanted.clone();
        self.run_until(last, &Abort::when(abort, &unwanted))
    }

    pub(crate) fn run_until(mut self, last: &AtomicBool, abort: &Abort) -> Stepped {
        if let Some(remake) = self.remake.take() {
            return self.remade(remake, abort);
        }
        let small = (self.checkpoints.last).is_some_and(|(_, size)| size <= ROLLBACK_ROOM);
        let back = (self.rollback && small && self.stepper.can_give_up())
            .then(|| self.stepper.snapshot().ok())
            .flatten();
        let started = Instant::now();
        let result = (self.stepper).step(&self.setup, self.frame, self.before.as_ref(), abort);
        let took = started.elapsed();
        let mut checkpoint = None;
        let mut rolled_back = false;
        match &result {
            Ok(Some(solved)) => {
                if self.checkpoints.due(solved) || last.load(Ordering::Relaxed) {
                    checkpoint = self.stepper.snapshot().ok();
                }
            }
            Ok(None) => {
                rolled_back = back.is_some_and(|back| self.stepper.restore(&back).is_ok());
            }
            Err(_) => {}
        }
        Stepped {
            stepper: self.stepper,
            frame: self.frame,
            ticket: self.ticket,
            result,
            checkpoint,
            rolled_back,
            took,
            layers_only: false,
            remade: None,
            _unwanted: self.unwanted,
        }
    }

    /// Makes the frame's layers again: its whitewater from the liquid and
    /// the bodies the frame holds (a setup that has none any more leaves
    /// the frame without), then its kit worlds from the cached frames.
    fn remade(mut self, remake: Remake, abort: &Abort) -> Stepped {
        let started = Instant::now();
        let Remake { state, held, kits } = remake;
        let mut result = Ok(None);
        let remade = (!abort.asked()).then(|| {
            let whitewaters = state.map(|mut state| {
                if let Some(runs) = &self.stepper.whitewaters {
                    // Its rules read no field: one that does makes the
                    // whitewater reach out, and it is never made on its own.
                    let around = (&self.stepper.rules, &Fields::default());
                    runs.step(&mut state, &held.flips, &held, self.frame, around);
                }
                state
            });
            let worlds = kits.and_then(
                |KitRemake {
                     before,
                     prev,
                     mut now,
                 }| {
                    if let Some(w) = &whitewaters {
                        now.whitewaters = w.clone();
                    }
                    let made = self.stepper.remake_kit_worlds(
                        (before.as_ref(), &prev),
                        &mut now,
                        self.frame,
                        abort,
                    );
                    made.map_err(|e| result = Err(e)).ok().map(|()| now.worlds)
                },
            );
            Remade {
                whitewaters,
                worlds,
            }
        });
        let remade = remade.filter(|_| !abort.gave_up() && result.is_ok());
        Stepped {
            stepper: self.stepper,
            frame: self.frame,
            ticket: self.ticket,
            result,
            checkpoint: None,
            rolled_back: false,
            took: started.elapsed(),
            layers_only: true,
            remade,
            _unwanted: self.unwanted,
        }
    }

    /// The step, not run: the stepper goes back as it came.
    pub(crate) fn unrun(self) -> Stepper {
        self.stepper
    }
}

impl Stepped {
    /// The frame it stepped into.
    pub fn frame(&self) -> i32 {
        self.frame
    }

    /// Whether the frame was given up part-way.
    pub fn gave_up(&self) -> bool {
        matches!(self.result, Ok(None)) && self.remade.is_none()
    }
}

/// The liquids some rule reads a field of, or a Liquid Flow force follows,
/// each once.
fn liquid_reads(setup: &SimSetup) -> Vec<(crate::flip::FlipId, crate::liquid_field::Walls)> {
    let mut ids = Vec::new();
    let from_rules = (setup.rules.iter())
        .flat_map(|r| r.fields.iter())
        .filter_map(|f| match f.source {
            crate::rule_fields::FieldSource::Liquid(id) => Some(id),
            _ => None,
        });
    let from_forces = setup.forces.iter().filter_map(|f| match f.kind {
        crate::forces::ForceKind::LiquidFlow { liquid } => Some(liquid),
        _ => None,
    });
    for id in from_rules.chain(from_forces) {
        let Some(desc) = setup.flips.iter().find(|f| f.id == id) else {
            continue;
        };
        if !ids.iter().any(|(had, _)| *had == id) {
            let walls = crate::liquid_field::Walls {
                min: desc.domain_min,
                max: desc.domain_max,
                closed: desc.closed_walls,
            };
            ids.push((id, walls));
        }
    }
    ids
}
