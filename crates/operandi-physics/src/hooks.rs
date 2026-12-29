//! Step hooks (stage 3): code of the user's that pushes bodies before
//! every substep, as aisPhysics' `hooks.py` did for its pre-step scripts
//! (MIT; notice in LICENSES/MIT-aisPhysics.txt). Core and kits plug in
//! here; a Python hook is one implementation of [`StepHook`].
//!
//! A hook sees the dynamic bodies and answers with velocity changes, so it
//! goes through the same path as the built-in forces on both solvers.
//! Caching and resuming need it to be a function of what it is given:
//! the same frame, substep and bodies must give the same pushes, and it
//! must not keep state of its own between calls (a resumed run calls it
//! again from a checkpoint). Its [`StepHook::key`] goes into the setup
//! (`SimSetup::hook_key`), so a changed hook makes the cache stale.

use crate::setup::{BodyId, Quat, Vec3};

/// A dynamic body as a hook sees it at the start of a substep.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HookBody {
    pub id: BodyId,
    /// World centre of mass, m.
    pub center: Vec3,
    pub rotation: Quat,
    /// m/s and rad/s.
    pub linear: Vec3,
    pub angular: Vec3,
    /// kg.
    pub mass: f32,
}

/// One substep, as a hook sees it.
#[derive(Clone, Copy, Debug)]
pub struct HookStep<'a> {
    /// The frame being stepped to.
    pub frame: i32,
    /// How far through the frame this substep ends, 0 to 1.
    pub t: f32,
    /// Substep length, s.
    pub h: f32,
    /// Every dynamic body, in id order (sleeping ones too).
    pub bodies: &'a [HookBody],
}

/// A velocity change for one body: m/s and rad/s, added before the
/// substep. A force `F` over the substep is `F / mass * h`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HookPush {
    pub body: BodyId,
    pub linear: Vec3,
    pub angular: Vec3,
    /// An angular impulse about the centre of mass, N·m·s (a torque `T`
    /// over the substep is `T * h`), which the solver turns with the
    /// body's own inertia: for forces at points off the centre, whose
    /// turn the hook can't work out without the inertia.
    pub torque: Vec3,
}

pub trait StepHook: Send + Sync {
    /// Names this hook and its settings: change it when its behaviour
    /// changes (a script's text hash, say), so old frames turn stale.
    fn key(&self) -> u64;
    /// The pushes for one substep. Bodies it leaves out aren't pushed; a
    /// push for a body that isn't dynamic is ignored.
    fn pushes(&self, step: &HookStep<'_>) -> Vec<HookPush>;
}
