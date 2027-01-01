//! The stepper's part of the common solver interface (solver_world.rs):
//! the registered worlds' start, step, resume and body hooks, in the order
//! the registry gives (solver_registry.rs), after every built-in world.
//!
//! Kit worlds (`WorldDesc::kit`) step last and one-way: they read the
//! frame, the rules and the field shapes, but no smoke or free-air fields,
//! and what they push and hook is left out. So the rest of a frame is the
//! same with a kit there or missing, and a kit world's frames can be made
//! again from cached frames alone (`remake_kit_worlds`).

use std::sync::Arc;

use super::Stepper;
use crate::abort::Abort;
use crate::error::{PhysicsError, Result};
use crate::results::FrameState;
use crate::rule_fields::Fields;
use crate::solver::SolvedFrame;
use crate::solver_registry::Made;
use crate::solver_world::{Coupling, MAX_WORLD_FRAME_BYTES, WorldFrame};

/// The fields world `i` of `$stepper` reads in `$state`: a kit world's
/// leave out the smoke, which a cached frame doesn't hold whole. A macro,
/// so the borrow stays on those fields and the world can step.
macro_rules! world_fields {
    ($stepper:ident, $i:expr, $state:expr) => {
        if $stepper.worlds[$i].kit {
            Fields::new(None, &[], $stepper.field_shapes.as_ref(), $state)
        } else {
            Fields::new(
                $stepper.smokes.as_ref(),
                &$stepper.smoke_state,
                $stepper.field_shapes.as_ref(),
                $state,
            )
            .with_free_air($stepper.free_air.as_ref())
        }
    };
}

impl Stepper {
    /// Gives the solver the user's step hook (hooks.rs).
    pub fn set_hook(&mut self, hook: Option<Arc<dyn crate::hooks::StepHook>>) {
        self.user_hook = hook.clone();
        self.solver.set_hook(hook);
    }

    /// The solver's step hook for the step into `frame`: the user's, and
    /// what each built-in registered world pushes the bodies with.
    pub(super) fn give_bodies_hooks(&mut self, frame: i32) {
        if self.worlds.iter().all(|w| w.kit) {
            return;
        }
        let seconds = self.clock.step_seconds(frame) as f32;
        let mut hooks: Vec<_> = self.user_hook.iter().cloned().collect();
        hooks.extend(
            (self.worlds.iter_mut())
                .filter(|w| !w.kit)
                .filter_map(|w| w.world.body_hook(frame, seconds)),
        );
        let hook: Option<Arc<dyn crate::hooks::StepHook>> = match hooks.len() {
            0 => None,
            1 => hooks.pop(),
            _ => Some(Arc::new(crate::solver_world::Hooks(hooks))),
        };
        self.solver.set_hook(hook);
    }

    /// Puts every registered world at its start, in order, into the start
    /// frame `solved`. Frames of missing kits' worlds stay out.
    pub(super) fn start_worlds(&mut self, solved: &mut SolvedFrame, start: i32) -> Result<()> {
        self.world_state.clear();
        solved.state.worlds.clear();
        for i in 0..self.worlds.len() {
            let frame = {
                let fields = world_fields!(self, i, &solved.state);
                let at = Coupling {
                    frame: start,
                    seconds: 0.0,
                    before: None,
                    now: &solved.state,
                    fields: &fields,
                    rules: &self.rules,
                    movers: &[],
                };
                self.worlds[i].world.start(&at)?
            };
            solved.state.worlds.push(checked(&self.worlds[i], frame)?);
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
            let made = &self.worlds[i];
            let movers = if made.world.pushes_bodies() && !made.kit {
                self.solver.movers()
            } else {
                Vec::new()
            };
            let step = {
                let centres = self.rules.cloth_centres(&solved.state.cloths);
                let fields = world_fields!(self, i, &solved.state).with_centres(&centres);
                let at = Coupling {
                    frame,
                    seconds,
                    before: before.map(|b| &b.state),
                    now: &solved.state,
                    fields: &fields,
                    rules: &self.rules,
                    movers: &movers,
                };
                self.worlds[i].world.step(&at, abort)?
            };
            if abort.gave_up() {
                return Ok(());
            }
            if !step.pushes.is_empty() && !self.worlds[i].kit {
                self.solver.push(&step.pushes);
                solved.state.bodies = self.solver.current(frame).state.bodies;
            }
            solved
                .state
                .worlds
                .push(checked(&self.worlds[i], step.frame)?);
        }
        self.world_state = solved.state.worlds.clone();
        Ok(())
    }

    /// Makes the kit worlds' frames in `now`, cached frame `frame`, again
    /// where they are of an older key (a kit's new version, or a change
    /// to what they read), from `prev`, the frame before's world frames:
    /// a kit world after one made again is made again too, as it may read
    /// it. A frame of a missing kit's world stays as it is. Only the kit
    /// worlds change; afterwards they go back to where the stepper is.
    pub(crate) fn remake_kit_worlds(
        &mut self,
        (before, prev): (Option<&FrameState>, &[WorldFrame]),
        now: &mut FrameState,
        frame: i32,
        abort: &Abort,
    ) -> Result<()> {
        let seconds = self.clock.step_seconds(frame) as f32;
        let cached = std::mem::take(&mut now.worlds);
        let is_made = |f: &WorldFrame, w: &Made| f.kind == w.world.kind() && f.id == w.world.id();
        // The built-in worlds' frames and the missing kits', as they are.
        now.worlds = (cached.iter())
            .filter(|f| !self.worlds.iter().any(|w| w.kit && is_made(f, w)))
            .cloned()
            .collect();
        let mut again = false;
        let kits: Vec<usize> = (0..self.worlds.len())
            .filter(|&i| self.worlds[i].kit)
            .collect();
        for i in kits {
            if abort.asked() {
                return Ok(());
            }
            let w = &self.worlds[i];
            let old = cached.iter().find(|f| is_made(f, w));
            again |= old.is_none_or(|f| f.key != w.key);
            if !again && let Some(old) = old {
                now.worlds.push(old.clone());
                continue;
            }
            let Some(from) = prev.iter().find(|f| is_made(f, w) && f.key == w.key) else {
                return Err(not_cached(w, frame - 1));
            };
            self.worlds[i].world.resume(from)?;
            let step = {
                // From the cached cloths, which are what the step read.
                let centres = self.rules.cloth_centres(&now.cloths);
                let fields = world_fields!(self, i, &*now).with_centres(&centres);
                let at = Coupling {
                    frame,
                    seconds,
                    before,
                    now: &*now,
                    fields: &fields,
                    rules: &self.rules,
                    movers: &[],
                };
                self.worlds[i].world.step(&at, abort)?
            };
            now.worlds.push(checked(&self.worlds[i], step.frame)?);
        }
        if self.at == Some(frame) {
            self.world_state = now.worlds.clone();
        }
        self.back_to_world_state()
    }

    /// The world frames of start frame `now` with each kit world started
    /// again (a new kit version, or a kit world added): the rest stay as
    /// they are.
    pub(crate) fn start_kit_worlds(
        &mut self,
        mut now: FrameState,
        start: i32,
    ) -> Result<Vec<WorldFrame>> {
        let cached = std::mem::take(&mut now.worlds);
        let is_made = |f: &WorldFrame, w: &Made| f.kind == w.world.kind() && f.id == w.world.id();
        now.worlds = (cached.iter())
            .filter(|f| !self.worlds.iter().any(|w| w.kit && is_made(f, w)))
            .cloned()
            .collect();
        let kits: Vec<usize> = (0..self.worlds.len())
            .filter(|&i| self.worlds[i].kit)
            .collect();
        for i in kits {
            let frame = {
                let fields = world_fields!(self, i, &now);
                let at = Coupling {
                    frame: start,
                    seconds: 0.0,
                    before: None,
                    now: &now,
                    fields: &fields,
                    rules: &self.rules,
                    movers: &[],
                };
                self.worlds[i].world.start(&at)?
            };
            now.worlds.push(checked(&self.worlds[i], frame)?);
        }
        self.back_to_world_state()?;
        Ok(now.worlds)
    }

    /// Puts the kit worlds back at the stepper's own frame, after they
    /// made other frames again.
    fn back_to_world_state(&mut self) -> Result<()> {
        for made in self.worlds.iter_mut().filter(|w| w.kit) {
            let own = (self.world_state.iter())
                .find(|f| f.kind == made.world.kind() && f.id == made.world.id());
            if let Some(own) = own {
                made.world.resume(own)?;
            }
        }
        Ok(())
    }

    /// Whether any world comes from a kit that is here.
    pub(crate) fn has_kit_worlds(&self) -> bool {
        self.worlds.iter().any(|w| w.kit)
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
        for made in &mut self.worlds {
            let world = &made.world;
            let found = (frames.iter()).find(|f| f.kind == world.kind() && f.id == world.id());
            let Some(found) = found else {
                return Err(not_cached(made, at));
            };
            made.world.resume(found)?;
            state.push(found.clone());
        }
        self.world_state = state;
        Ok(())
    }
}

/// `frame`, as world `made` gave it, named and keyed; refused when it is
/// bigger than a world's frame may be or its grids don't add up.
fn checked(made: &Made, mut frame: WorldFrame) -> Result<WorldFrame> {
    frame.kind = made.world.kind().to_owned();
    frame.id = made.world.id();
    frame.key = made.key;
    if frame.bytes() > MAX_WORLD_FRAME_BYTES || !frame.is_consistent() {
        return Err(PhysicsError::Solver(format!(
            "the {} world {} gave a frame that is too big or doesn't add up",
            frame.kind, frame.id
        )));
    }
    Ok(frame)
}

fn not_cached(made: &Made, at: i32) -> PhysicsError {
    PhysicsError::Solver(format!(
        "the {} world {} of frame {at} isn't cached; simulate from the start",
        made.world.kind(),
        made.world.id()
    ))
}
