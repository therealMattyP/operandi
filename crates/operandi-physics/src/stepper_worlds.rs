//! The stepper's part of the common solver interface (solver_world.rs):
//! the registered worlds' start, step, resume and body hooks, in the order
//! the registry gives (solver_registry.rs), after every built-in world.

use std::sync::Arc;

use super::Stepper;
use crate::abort::Abort;
use crate::error::Result;
use crate::results::FrameState;
use crate::rule_fields::Fields;
use crate::solver::SolvedFrame;
use crate::solver_world::Coupling;

impl Stepper {
    /// Gives the solver the user's step hook (hooks.rs).
    pub fn set_hook(&mut self, hook: Option<Arc<dyn crate::hooks::StepHook>>) {
        self.user_hook = hook.clone();
        self.solver.set_hook(hook);
    }

    /// The solver's step hook for the step into `frame`: the user's, and
    /// what each registered world pushes the bodies with.
    pub(super) fn give_bodies_hooks(&mut self, frame: i32) {
        if self.worlds.is_empty() {
            return;
        }
        let seconds = self.clock.step_seconds(frame) as f32;
        let mut hooks: Vec<_> = self.user_hook.iter().cloned().collect();
        hooks.extend(
            self.worlds
                .iter_mut()
                .filter_map(|w| w.body_hook(frame, seconds)),
        );
        let hook: Option<Arc<dyn crate::hooks::StepHook>> = match hooks.len() {
            0 => None,
            1 => hooks.pop(),
            _ => Some(Arc::new(crate::solver_world::Hooks(hooks))),
        };
        self.solver.set_hook(hook);
    }

    /// Puts every registered world at its start, in order, into the start
    /// frame `solved`.
    pub(super) fn start_worlds(&mut self, solved: &mut SolvedFrame, start: i32) -> Result<()> {
        self.world_state.clear();
        solved.state.worlds.clear();
        for i in 0..self.worlds.len() {
            let frame = {
                let fields = Fields::new(
                    self.smokes.as_ref(),
                    &self.smoke_state,
                    self.field_shapes.as_ref(),
                    &solved.state,
                );
                let at = Coupling {
                    frame: start,
                    seconds: 0.0,
                    before: None,
                    now: &solved.state,
                    fields: &fields,
                    rules: &self.rules,
                    movers: &[],
                };
                self.worlds[i].start(&at)?
            };
            let mut frame = frame;
            frame.kind = self.worlds[i].kind().to_owned();
            frame.id = self.worlds[i].id();
            solved.state.worlds.push(frame);
        }
        self.world_state = solved.state.worlds.clone();
        Ok(())
    }

    /// Steps every registered world into `frame`, in order, after the
    /// built-in worlds: each meets the bodies where the ones before it
    /// pushed them, and reads their frames in `solved`.
    pub(super) fn step_worlds(
        &mut self,
        solved: &mut SolvedFrame,
        before: Option<&SolvedFrame>,
        frame: i32,
        abort: &Abort,
    ) -> Result<()> {
        if self.worlds.is_empty() {
            return Ok(());
        }
        let seconds = self.clock.step_seconds(frame) as f32;
        solved.state.worlds.clear();
        for i in 0..self.worlds.len() {
            if abort.asked() {
                return Ok(());
            }
            let movers = if self.worlds[i].pushes_bodies() {
                self.solver.movers()
            } else {
                Vec::new()
            };
            let step = {
                let centres = self.rules.cloth_centres(&self.cloth_state);
                let fields = Fields::new(
                    self.smokes.as_ref(),
                    &self.smoke_state,
                    self.field_shapes.as_ref(),
                    &solved.state,
                )
                .with_free_air(self.free_air.as_ref())
                .with_centres(&centres);
                let at = Coupling {
                    frame,
                    seconds,
                    before: before.map(|b| &b.state),
                    now: &solved.state,
                    fields: &fields,
                    rules: &self.rules,
                    movers: &movers,
                };
                self.worlds[i].step(&at, abort)?
            };
            if abort.gave_up() {
                return Ok(());
            }
            if !step.pushes.is_empty() {
                self.solver.push(&step.pushes);
                solved.state.bodies = self.solver.current(frame).state.bodies;
            }
            let mut world_frame = step.frame;
            world_frame.kind = self.worlds[i].kind().to_owned();
            world_frame.id = self.worlds[i].id();
            solved.state.worlds.push(world_frame);
        }
        self.world_state = solved.state.worlds.clone();
        Ok(())
    }

    /// Brings every registered world to cached frame `at`, which holds
    /// each one's frame, after a restore. A frame without one (a cache
    /// from before the world was added) can't be gone on from.
    pub fn resume_worlds(&mut self, cached: Option<&FrameState>, at: i32) -> Result<()> {
        if self.worlds.is_empty() {
            self.world_state.clear();
            return Ok(());
        }
        let frames = cached.map_or(&[][..], |s| &s.worlds[..]);
        let mut state = Vec::with_capacity(self.worlds.len());
        for world in &mut self.worlds {
            let found = (frames.iter()).find(|f| f.kind == world.kind() && f.id == world.id());
            let Some(found) = found else {
                return Err(crate::error::PhysicsError::Solver(format!(
                    "the {} world {} of frame {at} isn't cached; simulate from the start",
                    world.kind(),
                    world.id()
                )));
            };
            world.resume(found)?;
            state.push(found.clone());
        }
        self.world_state = state;
        Ok(())
    }
}
