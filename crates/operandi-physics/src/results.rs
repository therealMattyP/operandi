//! What the physics hands back to core: per-frame states, cache status,
//! progress and debug drawing. Plain data, SI units, world space.
//!
//! Later domains (points, meshes, volumes) add their own optional per-frame
//! results next to `bodies`; the rigid-body part stays as it is.

use serde::{Deserialize, Serialize};

use crate::constraint::ConstraintId;
use crate::setup::{BodyId, Pose, Vec3, Velocity};

/// One body at the end of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyState {
    pub id: BodyId,
    pub pose: Pose,
    /// `linear` is the centre of mass's for a dynamic body, and the origin's
    /// for an animated one, which turns about it.
    pub velocity: Velocity,
    pub asleep: bool,
}

/// Every body at the end of one frame, in `BodyId` order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameState {
    pub frame: i32,
    pub bodies: Vec<BodyState>,
    /// Constraints broken by the end of this frame, in id order. Once
    /// broken, a constraint stays broken.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub broken: Vec<ConstraintId>,
    /// Every FLIP liquid at the end of this frame (stage 10), in id
    /// order; empty without liquid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flips: Vec<crate::flip::FlipFrame>,
    /// Every particle system at the end of this frame (stage 4), in id
    /// order; empty without particles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub particles: Vec<crate::particles::ParticleFrame>,
    /// Every cloth at the end of this frame (stage 6), in id order; empty
    /// without cloth.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cloths: Vec<crate::cloth::ClothFrame>,
    /// Every material body at the end of this frame (stage 8), in id
    /// order; empty without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mpms: Vec<crate::mpm::MpmFrame>,
    /// Every smoke domain at the end of this frame (stage 9), in id
    /// order; empty without smoke.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub smokes: Vec<crate::smoke::SmokeFrame>,
    /// Every whitewater at the end of this frame, in id order; empty
    /// without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub whitewaters: Vec<crate::whitewater::WhitewaterFrame>,
    /// Every world on the common solver interface at the end of this
    /// frame (solver_world.rs), in the order they step; empty without
    /// any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub worlds: Vec<crate::solver_world::WorldFrame>,
    /// Every body whose shape changes (reshape.rs) at the end of this
    /// frame, in body order; empty without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shapes: Vec<crate::reshape::ShapeFrame>,
    /// The values of the dynamic bodies rules run on (body_rules.rs), in
    /// body id order; empty without such rules (PHYS-Q40).
    #[serde(default, skip_serializing_if = "crate::values::Values::is_empty")]
    pub body_values: crate::values::Values,
    /// The values of the constraints rules run on (constraint_drive.rs),
    /// in id order; empty without such rules (PHYS-Q58).
    #[serde(default, skip_serializing_if = "crate::values::Values::is_empty")]
    pub constraint_values: crate::values::Values,
}

impl FrameState {
    /// The state of one body, if it is part of this frame.
    pub fn body(&self, id: BodyId) -> Option<&BodyState> {
        self.bodies
            .binary_search_by_key(&id, |b| b.id)
            .ok()
            .map(|i| &self.bodies[i])
    }
}

/// One contact between two bodies at the end of a frame (for debug drawing
/// now, collision events later).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    /// The two bodies, lower id first.
    pub bodies: [BodyId; 2],
    pub point: Vec3,
    /// From the first body towards the second.
    pub normal: Vec3,
    /// Impulse along the normal over the last substep, N·s.
    pub impulse: f32,
}

/// Whether a frame's result can be shown as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameStatus {
    /// Simulated with the current setup.
    Valid,
    /// Simulated, but the setup changed since; shown until re-simulated.
    Stale,
    /// Never simulated (or dropped).
    Missing,
}

/// The status of every frame in the solver's range.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CacheStatus {
    pub frame_start: i32,
    /// One entry per frame from `frame_start`.
    pub frames: Vec<FrameStatus>,
}

impl CacheStatus {
    /// The status of one frame; frames outside the range are missing.
    pub fn at(&self, frame: i32) -> FrameStatus {
        usize::try_from(i64::from(frame) - i64::from(self.frame_start))
            .ok()
            .and_then(|i| self.frames.get(i).copied())
            .unwrap_or(FrameStatus::Missing)
    }
    /// How many frames are valid.
    pub fn valid_count(&self) -> usize {
        self.frames
            .iter()
            .filter(|&&s| s == FrameStatus::Valid)
            .count()
    }
}

/// How a run to a frame ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Still going (only seen by progress callbacks).
    Running,
    /// Reached the requested frame.
    Finished,
    /// Stopped by the cancel flag; every frame finished so far is kept.
    Cancelled,
}

/// Progress of [`crate::Simulation::advance_to`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    /// Frames simulated in this run.
    pub done: u32,
    /// Frames still to simulate in this run.
    pub left: u32,
    pub outcome: Outcome,
}

/// What a piece of debug drawing shows; core gives each kind its own toggle
/// and colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum DebugKind {
    /// Collision shape outlines.
    Collider,
    /// Contact points and normals.
    Contact,
    /// Linear velocity arrows.
    Velocity,
    /// Markers on sleeping bodies.
    Sleep,
    /// Constraints: lines from each body to the joint, and its axis.
    Constraint,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DebugLine {
    pub from: Vec3,
    pub to: Vec3,
    pub kind: DebugKind,
    /// The body it belongs to; contacts name their first body.
    pub body: BodyId,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DebugPoint {
    pub at: Vec3,
    pub kind: DebugKind,
    pub body: BodyId,
}

/// An arrow from `from` to `to`; core draws the head.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DebugArrow {
    pub from: Vec3,
    pub to: Vec3,
    pub kind: DebugKind,
    pub body: BodyId,
}

/// What physics wants drawn over the viewport for one frame. Physics says
/// what; core decides how (colours, widths, overlays on the GPU).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DebugDraw {
    pub lines: Vec<DebugLine>,
    pub points: Vec<DebugPoint>,
    pub arrows: Vec<DebugArrow>,
}

/// Which kinds to build. Building only what is shown keeps big scenes cheap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugDrawOptions {
    pub colliders: bool,
    pub contacts: bool,
    pub velocities: bool,
    pub sleep: bool,
    /// Left out of older option sets: on.
    #[serde(default = "yes")]
    pub constraints: bool,
}

fn yes() -> bool {
    true
}

impl DebugDrawOptions {
    pub const ALL: DebugDrawOptions = DebugDrawOptions {
        colliders: true,
        contacts: true,
        velocities: true,
        sleep: true,
        constraints: true,
    };
}
