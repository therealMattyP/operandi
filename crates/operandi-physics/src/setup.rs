//! What core sends to the physics: the setup of one simulation.
//!
//! Plain data only, no Operandi types, so the crate knows nothing of the
//! scene (handoff spec, "Interface"). Units are SI (metres, kilograms,
//! seconds, radians); core converts. Physics has no scale: core bakes an
//! item's scale into its collider sizes and restores it on the way out.
//!
//! Every name here is provisional until the Dynamics behaviour spec lands.
//! Room for later domains (points, meshes, volumes): they arrive as new
//! optional fields on [`SimSetup`] and new shape variants, which is why the
//! enums are `#[non_exhaustive]` and optional fields are left out of the
//! serialised form (and so of [`SimSetup::setup_hash`]) while unset.

use serde::{Deserialize, Serialize};

use crate::clock::{MAX_TIME_SCALE, MIN_TIME_SCALE};
use crate::constraint::{
    ConstraintDesc, ConstraintId, ConstraintKind, ConstraintTrack, validate_constraint,
    validate_constraint_tracks,
};
use crate::error::{PhysicsError, Result};
use crate::forces::{ForceDesc, ForceId, ForceKind, GoalDesc, validate_force, validate_goal};
use crate::particles::{ParticleSystemDesc, ParticleSystemId, validate_system};

/// A point or direction in metres, metres per second or radians per second.
pub type Vec3 = [f32; 3];
/// A rotation as a unit quaternion, `[x, y, z, w]`.
pub type Quat = [f32; 4];

/// The rotation that turns nothing.
pub const IDENTITY_QUAT: Quat = [0.0, 0.0, 0.0, 1.0];

/// How far a quaternion's length may be from 1 before the setup is refused.
/// Core normalises; this only catches garbage (zero or unnormalised data).
const QUAT_LENGTH_TOLERANCE: f32 = 1.0e-3;

/// A body's identity: core derives it from the item and keeps it stable
/// across edits, saves and reloads. Bodies are always processed in
/// ascending `BodyId` order, which is part of what makes a run
/// deterministic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BodyId(pub u64);

/// A frame rate as an exact fraction: `num / den` frames per second
/// (24/1, 30000/1001 ...). Whole frames only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameRate {
    pub num: u32,
    pub den: u32,
}

impl FrameRate {
    /// Seconds per frame.
    pub fn frame_seconds(self) -> f64 {
        f64::from(self.den) / f64::from(self.num)
    }
    /// Frames per second as a float (for file headers and display).
    pub fn fps(self) -> f64 {
        f64::from(self.num) / f64::from(self.den)
    }
}

/// A position and rotation in world space (or, on a collider, relative to
/// its body).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub position: Vec3,
    pub rotation: Quat,
}

impl Pose {
    pub const IDENTITY: Pose = Pose {
        position: [0.0; 3],
        rotation: IDENTITY_QUAT,
    };
    pub fn at(position: Vec3) -> Pose {
        Pose {
            position,
            rotation: IDENTITY_QUAT,
        }
    }
}

impl Default for Pose {
    fn default() -> Self {
        Pose::IDENTITY
    }
}

/// Linear velocity in m/s and angular velocity in rad/s (world axes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Velocity {
    pub linear: Vec3,
    pub angular: Vec3,
}

/// Settings of one simulation (one Dynamics Solver item).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SolverSettings {
    /// First frame. Its state is the bodies' start poses; nothing steps to it.
    pub frame_start: i32,
    /// Last frame simulated (inclusive).
    pub frame_end: i32,
    pub frame_rate: FrameRate,
    /// Fixed solver steps per frame.
    pub substeps: u32,
    /// Constraint solver iterations per substep.
    pub iterations: u32,
    /// m/s².
    pub gravity: Vec3,
    /// Seed for anything random a solver does. Rapier itself uses none yet;
    /// it is part of the setup so later solvers stay reproducible.
    pub seed: u64,
    /// A full solver checkpoint every this many frames (resume points).
    pub checkpoint_interval: u32,
    /// Which solver steps the bodies. Left out of the serialised form (and
    /// so of the setup hash) while it is the default, so setups and caches
    /// made before the choice existed keep their hash.
    #[serde(default, skip_serializing_if = "SolverMethod::is_default")]
    pub method: SolverMethod,
    /// Where particles are computed (stage 7). Left out while it is the
    /// CPU, like `method`.
    #[serde(default, skip_serializing_if = "Compute::is_default")]
    pub compute: Compute,
    /// Slow motion: the simulated seconds each frame steps, as a share of
    /// the frame's own length. Empty is real time; one value holds for
    /// every frame; more give one per step, the first for the step into
    /// `frame_start + 1`, the last holding after (clock.rs). Left out
    /// while empty, so setups and caches made before it keep their hash.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub time_scale: Vec<f32>,
}

/// Where a simulation computes what it can. The CPU is the reference; the
/// graphics card gives the same result on the same machine and driver and
/// stays within a small tolerance of the CPU elsewhere (cloth: close, not
/// within a tolerance, since the card solves it in another order), so a
/// cache records which made it (`solver::ComputePath`). Without a usable card, or in a
/// build without the `gpu` feature, everything runs on the CPU.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Compute {
    #[default]
    Cpu,
    /// Particles, smoke, material bodies and VBD cloth on the graphics
    /// card where they can; bodies stay on the CPU.
    Gpu,
}

impl Compute {
    fn is_default(&self) -> bool {
        *self == Compute::default()
    }
}

/// The rigid-body solver a simulation uses. Both have an exact CPU path and
/// pass the same tests; Rapier stays as the comparison and fallback
/// (Jason, 2026-12-06, decision 3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SolverMethod {
    /// Rapier's impulse solver (stages 0-1).
    #[default]
    Rapier,
    /// Augmented Vertex Block Descent (Giles, Diaz and Yuksel, 2025):
    /// body by body, with contacts as stiff springs whose stiffness ramps
    /// up until they hold. Stable for tall stacks and heavy-on-light piles.
    Avbd,
}

impl SolverMethod {
    fn is_default(&self) -> bool {
        *self == SolverMethod::default()
    }
}

/// How a body moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BodyKind {
    /// Moved by the solver.
    Dynamic,
    /// Moved by animation (a [`KinematicTrack`]) or held at its start pose;
    /// pushes dynamic bodies but is not pushed back.
    Kinematic,
    /// Never moves.
    Static,
}

/// A dynamic body's mass, given either way round.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MassSpec {
    /// kg/m³, applied to every collider of the body.
    Density(f32),
    /// kg for the whole body, shared over its colliders by volume.
    Mass(f32),
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

fn one() -> f32 {
    1.0
}

fn is_one(v: &f32) -> bool {
    *v == 1.0
}

/// One body (one item made dynamic, kinematic or a collider).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyDesc {
    pub id: BodyId,
    pub kind: BodyKind,
    pub mass: MassSpec,
    pub start_pose: Pose,
    pub start_velocity: Velocity,
    /// Whether the solver may put the body to sleep when it comes to rest.
    pub may_sleep: bool,
    /// Activation: a dynamic body that starts asleep stays where it is
    /// (gravity doesn't move it) until something hits it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub start_asleep: bool,
    /// How fast the body's motion and spin die away as in still air (per
    /// second, 0 for none): each step divides its velocity by 1 + step
    /// length × damping.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub linear_damping: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angular_damping: f32,
    /// How much of the solver's gravity pulls the body (1 all, 0 none).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub gravity_scale: f32,
    /// The body's shape changes during the run (reshape.rs): its polygons
    /// in its own frame at the start. It needs exactly one collider, a
    /// convex hull, which follows the shape the shape hook gives after
    /// each frame. Rapier only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reshape: Option<crate::reshape::BodyShape>,
    /// Kelvin above the ambient air, as smoke's temperature: melting
    /// material that touches the body takes on this temperature instead of
    /// the air's (`mpm_melt.rs`). 0 (the default) is the air's own: the
    /// body neither heats nor cools.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub temperature: f32,
}

/// A collision shape in the collider's own space, centred on its origin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
#[non_exhaustive]
pub enum ColliderShape {
    /// A box with these half sizes along x, y and z.
    Box {
        half_extents: Vec3,
    },
    Sphere {
        radius: f32,
    },
    /// A capsule along the local y axis: a cylinder of `half_height` each way
    /// from the centre, capped by half spheres of `radius`.
    Capsule {
        half_height: f32,
        radius: f32,
    },
    /// The convex hull of these points (stage 1). At least four points not
    /// all in one plane.
    ConvexHull {
        points: Vec<Vec3>,
    },
    /// Exactly these triangles (stage 1). Static and kinematic bodies only:
    /// a moving body needs a volume, so use a hull or a decomposition.
    TriMesh {
        points: Vec<Vec3>,
        triangles: Vec<[u32; 3]>,
    },
    /// The mesh split into convex pieces by Parry's VHACD (stage 1), for
    /// concave moving bodies. Built when the solver starts; slow on big
    /// meshes.
    ConvexDecomposition {
        points: Vec<Vec3>,
        triangles: Vec<[u32; 3]>,
    },
}

impl ColliderShape {
    /// Volume in m³ of the primitive shapes; mesh shapes get theirs from
    /// the solver, which builds them.
    pub fn primitive_volume(&self) -> Option<f32> {
        use std::f32::consts::PI;
        match *self {
            ColliderShape::Box { half_extents: h } => Some(8.0 * h[0] * h[1] * h[2]),
            ColliderShape::Sphere { radius: r } => Some(4.0 / 3.0 * PI * r * r * r),
            ColliderShape::Capsule {
                half_height,
                radius: r,
            } => Some(PI * r * r * (2.0 * half_height) + 4.0 / 3.0 * PI * r * r * r),
            ColliderShape::ConvexHull { .. }
            | ColliderShape::TriMesh { .. }
            | ColliderShape::ConvexDecomposition { .. } => None,
        }
    }

    /// Whether the shape is made of many parts (triangles or hulls), which
    /// a body can slide from one to the next of.
    pub(crate) fn is_composite(&self) -> bool {
        matches!(
            self,
            ColliderShape::TriMesh { .. } | ColliderShape::ConvexDecomposition { .. }
        )
    }

    /// Whether only a body that never moves by itself may carry it.
    pub fn needs_unmoved_body(&self) -> bool {
        matches!(self, ColliderShape::TriMesh { .. })
    }
}

/// Which bodies collide: two colliders touch when each one's `member` bits
/// meet the other's `filter` bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollisionGroup {
    pub member: u32,
    pub filter: u32,
}

impl CollisionGroup {
    /// Member of every group, collides with every group.
    pub const ALL: CollisionGroup = CollisionGroup {
        member: u32::MAX,
        filter: u32::MAX,
    };
}

impl Default for CollisionGroup {
    fn default() -> Self {
        CollisionGroup::ALL
    }
}

/// One collision shape attached to a body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColliderDesc {
    pub body: BodyId,
    pub shape: ColliderShape,
    /// Where the shape sits relative to its body's origin.
    pub offset: Pose,
    pub friction: f32,
    /// Bounciness, 0 (none) to 1 (keeps all its speed).
    pub restitution: f32,
    /// Contact margin in metres: shapes count as touching this far apart.
    pub margin: f32,
    pub group: CollisionGroup,
}

/// A kinematic body's animated pose, one per frame from `first_frame`,
/// evaluated by core up front. Physics fills the substeps in between. Before
/// the first and after the last pose the body holds that pose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KinematicTrack {
    pub body: BodyId,
    pub first_frame: i32,
    pub poses: Vec<Pose>,
}

impl KinematicTrack {
    /// The pose at a whole frame, held at either end.
    pub fn pose_at(&self, frame: i32) -> Option<Pose> {
        let last = self.poses.len().checked_sub(1)?;
        let index = i64::from(frame) - i64::from(self.first_frame);
        let index = index.clamp(0, last as i64) as usize;
        Some(self.poses[index])
    }
}

/// Everything one simulation needs, sent by core in one piece. Physics never
/// calls back into core during a step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimSetup {
    pub settings: SolverSettings,
    pub bodies: Vec<BodyDesc>,
    pub colliders: Vec<ColliderDesc>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinematic_tracks: Vec<KinematicTrack>,
    /// Joints between bodies (stage 2). Left out of the serialised form
    /// (and so of the setup hash) while empty, so setups and caches made
    /// before constraints existed keep their hash.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<ConstraintDesc>,
    /// The constraints whose settings are animated (constraint_drive.rs).
    /// Left out while empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraint_tracks: Vec<ConstraintTrack>,
    /// FLIP liquid domains (stage 10), stepped after the smoke each frame.
    /// Left out while empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flips: Vec<crate::flip::FlipDesc>,
    /// Force fields (stage 3), applied in id order. Left out while empty,
    /// like constraints.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forces: Vec<ForceDesc>,
    /// Goal poses that pull bodies (stage 3), at most one per body.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub goals: Vec<GoalDesc>,
    /// The key of the step hook this setup runs with (hooks.rs), so a
    /// changed hook makes the cache stale. A simulation with a key needs
    /// the hook attached before it steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_key: Option<u64>,
    /// The key of the shape hook (reshape.rs) a setup with reshaping
    /// bodies runs with, so a changed hook makes the cache stale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape_hook_key: Option<u64>,
    /// Particle systems (stage 4), stepped after the bodies each frame.
    /// Left out while empty, like constraints.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub particles: Vec<ParticleSystemDesc>,
    /// Cloth pieces (stage 6), stepped after the particles each frame.
    /// Left out while empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cloths: Vec<crate::cloth::ClothDesc>,
    /// Sand, snow, soil and liquid bodies (stage 8), stepped after the
    /// cloth each frame. Left out while empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mpms: Vec<crate::mpm::MpmDesc>,
    /// Smoke and fire domains (stage 9), stepped after the cloth each
    /// frame. Left out while empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub smokes: Vec<crate::smoke::SmokeDesc>,
    /// Whitewater (spray, foam and bubbles) made from the liquids, stepped
    /// after them each frame. Left out while empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub whitewaters: Vec<crate::whitewater::WhitewaterDesc>,
    /// Worlds of the kinds on the common solver interface
    /// (solver_world.rs, solver_registry.rs), stepped after every
    /// built-in world each frame. Left out while empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub worlds: Vec<crate::solver_world::WorldDesc>,
    /// Rules run on the particles and material points after they step,
    /// once a frame, in order. Left out while empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<crate::rules::RuleDesc>,
}

impl SimSetup {
    /// The setup with bodies, colliders and tracks in `BodyId` order (stable,
    /// so colliders of one body keep their given order). Simulations always
    /// work on the normalised setup.
    pub fn normalized(mut self) -> SimSetup {
        self.bodies.sort_by_key(|b| b.id);
        self.colliders.sort_by_key(|c| c.body);
        self.kinematic_tracks.sort_by_key(|t| t.body);
        self.constraints.sort_by_key(|c| c.id);
        self.constraint_tracks.sort_by_key(|t| t.constraint);
        self.flips.sort_by_key(|f| f.id);
        self.forces.sort_by_key(|f| f.id);
        self.goals.sort_by_key(|g| g.body);
        self.particles.sort_by_key(|p| p.id);
        for p in &mut self.particles {
            p.emitters.sort_by_key(|e| e.id);
        }
        self.cloths.sort_by_key(|c| c.id);
        self.mpms.sort_by_key(|m| m.id);
        self.smokes.sort_by_key(|s| s.id);
        self.whitewaters.sort_by_key(|w| w.id);
        self.worlds
            .sort_by(|a, b| (a.kind.as_str(), a.id).cmp(&(b.kind.as_str(), b.id)));
        self
    }

    /// A fingerprint of the whole setup. A cache made with another hash is
    /// stale. Stable across runs and machines: FNV-1a over the canonical JSON
    /// of the normalised setup.
    pub fn setup_hash(&self) -> u64 {
        hash_json(&self.clone().normalized())
    }

    /// The fingerprint of what shapes the motion from the first frame on:
    /// everything but the kinematic tracks and the last frame. When only
    /// those change, frames before the change stay valid; any other change
    /// makes the whole range stale.
    pub fn static_hash(&self) -> u64 {
        let mut setup = self.clone().normalized();
        setup.kinematic_tracks.clear();
        setup.constraint_tracks.clear();
        setup.settings.frame_end = setup.settings.frame_start;
        hash_json(&setup)
    }

    /// The fingerprint of everything but the one-way layers: the
    /// whitewater (and the rules on it, when they come after every other
    /// rule) and the kit worlds, which read the frame and push nothing
    /// back. When only those change, every frame keeps its bodies, liquid
    /// and the rest, and only the layers that changed are made again. A
    /// whitewater that reaches out ([`SimSetup::whitewater_reaches_out`])
    /// is part of the fingerprint: everything is simulated again.
    pub fn hash_without_layers(&self) -> u64 {
        let mut setup = self.without_kit_worlds().normalized();
        let on_white = |r: &crate::rules::RuleDesc| {
            matches!(r.target, crate::rules::RuleTarget::Whitewater(_))
        };
        // A rule's randomness goes by its place in the list: only rules
        // on whitewater after all the others leave the others' places as
        // they are when they come and go.
        let trailing = (setup.rules.iter())
            .skip_while(|r| !on_white(r))
            .all(on_white);
        // A built-in world may read the whitewater and push the bodies:
        // with one, a change to it is a change to everything.
        if setup.worlds.is_empty() && !setup.whitewater_reaches_out() {
            setup.whitewaters.clear();
            if trailing {
                setup.rules.retain(|r| !on_white(r));
            }
        }
        hash_json(&setup)
    }

    /// The setup without its kit worlds (`WorldDesc::kit`): everything
    /// they read, and all that simulates with the kits missing.
    pub fn without_kit_worlds(&self) -> SimSetup {
        let mut setup = self.clone();
        setup.worlds.retain(|w| !w.is_kit());
        setup
    }

    /// The key of world `desc` (`WorldFrame::key`): its description, its
    /// kit and version, and the rest of the setup it reads. A frame made
    /// with another key is stale.
    pub fn world_key(&self, desc: &crate::solver_world::WorldDesc) -> u64 {
        hash_json(&(desc, self.without_kit_worlds().setup_hash()))
    }

    /// Whether anything but the whitewater itself reads it, or it reads
    /// more than the liquid and the bodies: a smoke source follows it, an
    /// emitter emits from it, a rule on it reads a field (the smoke or
    /// a body's distance), or a Flow force pushes it with the smoke. Then it can't be made again on its own.
    pub fn whitewater_reaches_out(&self) -> bool {
        use crate::rules::RuleTarget;
        let followed = (self.smokes.iter().flat_map(|s| &s.sources))
            .any(|s| matches!(s.from, Some(crate::smoke::SmokeFrom::Whitewater { .. })));
        let emitted = (self.particles.iter().flat_map(|p| &p.emitters)).any(|e| {
            matches!(
                e.source,
                crate::particles::EmitterSource::Elements {
                    from: RuleTarget::Whitewater(_),
                    ..
                }
            )
        });
        let fields = (self.rules.iter())
            .any(|r| matches!(r.target, RuleTarget::Whitewater(_)) && !r.fields.is_empty());
        // A Flow force pushes it with the smoke's air.
        let white = |b: &BodyId| self.whitewaters.iter().any(|w| w.id.0 == b.0);
        let blown = (self.forces.iter()).any(|f| {
            matches!(f.kind, ForceKind::Flow { .. })
                && f.bodies.as_ref().is_none_or(|b| b.iter().any(white))
        });
        followed || emitted || fields || (blown && !self.whitewaters.is_empty())
    }

    /// Checks everything a solver relies on and says what is wrong.
    pub fn validate(&self) -> Result<()> {
        validate_settings(&self.settings)?;
        let mut ids: Vec<BodyId> = self.bodies.iter().map(|b| b.id).collect();
        ids.sort();
        if let Some(pair) = ids.windows(2).find(|w| w[0] == w[1]) {
            return invalid(format!("body {} appears twice", pair[0].0));
        }
        for body in &self.bodies {
            validate_body(body)?;
        }
        let kinds: std::collections::HashMap<BodyId, BodyKind> =
            self.bodies.iter().map(|b| (b.id, b.kind)).collect();
        for collider in &self.colliders {
            if ids.binary_search(&collider.body).is_err() {
                return invalid(format!("a collider names missing body {}", collider.body.0));
            }
            validate_collider(collider)?;
            if collider.shape.needs_unmoved_body()
                && kinds.get(&collider.body) == Some(&BodyKind::Dynamic)
            {
                return invalid(format!(
                    "body {} is dynamic but has a triangle mesh collider; use a hull or a decomposition",
                    collider.body.0
                ));
            }
        }
        for track in &self.kinematic_tracks {
            if kinds.get(&track.body) != Some(&BodyKind::Kinematic) {
                return invalid(format!(
                    "track for body {} which is not kinematic",
                    track.body.0
                ));
            }
            if track.poses.iter().any(|p| !pose_ok(p)) {
                return invalid(format!("track for body {} has a bad pose", track.body.0));
            }
        }
        let mut constraint_ids: Vec<ConstraintId> = self.constraints.iter().map(|c| c.id).collect();
        constraint_ids.sort();
        if let Some(pair) = constraint_ids.windows(2).find(|w| w[0] == w[1]) {
            return invalid(format!("constraint {} appears twice", pair[0].0));
        }
        for constraint in &self.constraints {
            validate_constraint(constraint, |b| ids.binary_search(&b).is_ok(), pose_ok)?;
        }
        validate_constraint_tracks(&self.constraint_tracks, &self.constraints)?;
        crate::joint_couple::validate_follows(&self.constraints)?;
        self.validate_reshapes()?;
        self.validate_forces(&ids, &kinds)?;
        self.validate_particles(&ids)?;
        self.validate_cloths(&ids)?;
        self.validate_flips(&ids)?;
        self.validate_mpms(&ids)?;
        self.validate_smokes(&ids)?;
        self.validate_whitewaters(&ids)?;
        crate::solver_registry::validate(&self.worlds)?;
        crate::rules::validate(&self.rules, |t| self.has_target(t))?;
        crate::rule_fields::validate(&self.rules, |f| match f {
            crate::rule_fields::FieldSource::Smoke(id) => self.smokes.iter().any(|s| s.id == id),
            crate::rule_fields::FieldSource::Body(id) => ids.binary_search(&id).is_ok(),
            crate::rule_fields::FieldSource::Liquid(id) => self.flips.iter().any(|f| f.id == id),
        })
    }

    /// A reshaping body has one collider, a convex hull, and the solver
    /// is Rapier.
    fn validate_reshapes(&self) -> Result<()> {
        for body in self.bodies.iter().filter(|b| b.reshape.is_some()) {
            let id = body.id.0;
            if self.settings.method != SolverMethod::Rapier {
                return invalid(format!(
                    "body {id} changes its shape, which only the Rapier solver can do"
                ));
            }
            let mut own = self.colliders.iter().filter(|c| c.body == body.id);
            let one = own.next();
            if own.next().is_some()
                || !one.is_some_and(|c| {
                    matches!(c.shape, ColliderShape::ConvexHull { .. })
                        && c.offset == Pose::IDENTITY
                })
            {
                return invalid(format!(
                    "body {id} changes its shape and needs exactly one convex hull collider"
                ));
            }
        }
        Ok(())
    }

    /// Every whitewater has an id of its own (no other whitewater's, nor
    /// that of anything else a frame holds), names a liquid of the setup
    /// and has values the solver can step with.
    fn validate_whitewaters(&self, bodies: &[BodyId]) -> Result<()> {
        let mut ids: Vec<u64> = self.whitewaters.iter().map(|w| w.id.0).collect();
        ids.sort_unstable();
        if let Some(pair) = ids.windows(2).find(|w| w[0] == w[1]) {
            return invalid(format!("whitewater {} appears twice", pair[0]));
        }
        let liquids = self.flip_ids();
        let (systems, cloths, smokes) = (self.particle_ids(), self.cloth_ids(), self.smoke_ids());
        let mpms = self.mpm_ids();
        if let Some(id) = ids.iter().copied().find(|&id| {
            bodies.binary_search(&BodyId(id)).is_ok()
                || liquids.binary_search(&crate::flip::FlipId(id)).is_ok()
                || systems.binary_search(&ParticleSystemId(id)).is_ok()
                || cloths.binary_search(&crate::cloth::ClothId(id)).is_ok()
                || mpms.binary_search(&crate::mpm::MpmId(id)).is_ok()
                || smokes.binary_search(&crate::smoke::SmokeId(id)).is_ok()
        }) {
            return invalid(format!(
                "{id} is a whitewater and also a body, particle system, cloth, material body, \
                 smoke or liquid"
            ));
        }
        for w in &self.whitewaters {
            let id = w.id.0;
            if liquids.binary_search(&w.liquid).is_err() {
                return invalid(format!(
                    "whitewater {id} names missing liquid {}",
                    w.liquid.0
                ));
            }
            if let Some(why) = w.problem() {
                return invalid(format!("whitewater {id}: {why}"));
            }
        }
        Ok(())
    }

    fn flip_ids(&self) -> Vec<crate::flip::FlipId> {
        let mut ids: Vec<crate::flip::FlipId> = self.flips.iter().map(|f| f.id).collect();
        ids.sort();
        ids
    }

    fn validate_flips(&self, bodies: &[BodyId]) -> Result<()> {
        let ids = self.flip_ids();
        if let Some(pair) = ids.windows(2).find(|w| w[0] == w[1]) {
            return invalid(format!("liquid {} appears twice", pair[0].0));
        }
        let (systems, cloths, smokes) = (self.particle_ids(), self.cloth_ids(), self.smoke_ids());
        let mpms = self.mpm_ids();
        if let Some(id) = ids.iter().find(|f| {
            bodies.binary_search(&BodyId(f.0)).is_ok()
                || systems.binary_search(&ParticleSystemId(f.0)).is_ok()
                || cloths.binary_search(&crate::cloth::ClothId(f.0)).is_ok()
                || mpms.binary_search(&crate::mpm::MpmId(f.0)).is_ok()
                || smokes.binary_search(&crate::smoke::SmokeId(f.0)).is_ok()
        }) {
            return invalid(format!(
                "{} is a liquid and also a body, particle system, cloth, material body or smoke",
                id.0
            ));
        }
        for flip in &self.flips {
            crate::flip::validate_flip(flip, pose_ok)?;
            for take in &flip.takes {
                self.validate_take(flip.id, take)?;
            }
        }
        Ok(())
    }

    /// A liquid takes in particles, material points or a cloth this setup
    /// has, by a value's name.
    fn validate_take(&self, id: crate::flip::FlipId, take: &crate::flip::FlipTake) -> Result<()> {
        use crate::rules::RuleTarget;
        if !crate::values::valid_name(&take.value) {
            return invalid(format!(
                "liquid {}: takes in by value {:?}, which needs a name of letters, digits and _",
                id.0, take.value
            ));
        }
        let kind_ok = matches!(
            take.from,
            RuleTarget::Particles(_) | RuleTarget::Material(_) | RuleTarget::Cloth(_)
        );
        if !kind_ok {
            return invalid(format!(
                "liquid {}: a liquid takes in particles, material points or a cloth",
                id.0
            ));
        }
        if !self.has_target(take.from) {
            return invalid(format!(
                "liquid {} takes in elements this setup doesn't have",
                id.0
            ));
        }
        Ok(())
    }

    fn mpm_ids(&self) -> Vec<crate::mpm::MpmId> {
        let mut ids: Vec<crate::mpm::MpmId> = self.mpms.iter().map(|m| m.id).collect();
        ids.sort();
        ids
    }

    fn validate_mpms(&self, bodies: &[BodyId]) -> Result<()> {
        let ids = self.mpm_ids();
        if let Some(pair) = ids.windows(2).find(|w| w[0] == w[1]) {
            return invalid(format!("material body {} appears twice", pair[0].0));
        }
        let systems = self.particle_ids();
        let cloths = self.cloth_ids();
        if let Some(id) = ids.iter().find(|m| {
            bodies.binary_search(&BodyId(m.0)).is_ok()
                || systems.binary_search(&ParticleSystemId(m.0)).is_ok()
                || cloths.binary_search(&crate::cloth::ClothId(m.0)).is_ok()
        }) {
            return invalid(format!(
                "{} is a material body and also a body, particle system or cloth",
                id.0
            ));
        }
        for mpm in &self.mpms {
            crate::mpm::validate_mpm(mpm)?;
        }
        Ok(())
    }

    fn smoke_ids(&self) -> Vec<crate::smoke::SmokeId> {
        let mut ids: Vec<crate::smoke::SmokeId> = self.smokes.iter().map(|s| s.id).collect();
        ids.sort();
        ids
    }

    fn validate_smokes(&self, bodies: &[BodyId]) -> Result<()> {
        let ids = self.smoke_ids();
        if let Some(pair) = ids.windows(2).find(|w| w[0] == w[1]) {
            return invalid(format!("smoke {} appears twice", pair[0].0));
        }
        let (systems, cloths) = (self.particle_ids(), self.cloth_ids());
        if let Some(id) = ids.iter().find(|s| {
            bodies.binary_search(&BodyId(s.0)).is_ok()
                || systems.binary_search(&ParticleSystemId(s.0)).is_ok()
                || cloths.binary_search(&crate::cloth::ClothId(s.0)).is_ok()
        }) {
            return invalid(format!(
                "{} is a smoke domain and also a body, particle system or cloth",
                id.0
            ));
        }
        let mpms = self.mpm_ids();
        if let Some(id) = ids
            .iter()
            .find(|s| mpms.binary_search(&crate::mpm::MpmId(s.0)).is_ok())
        {
            return invalid(format!(
                "{} is a smoke domain and also a material body",
                id.0
            ));
        }
        for smoke in &self.smokes {
            crate::smoke::validate_smoke(smoke, pose_ok)?;
            for (n, source) in smoke.sources.iter().enumerate() {
                if let Some(missing) = self.missing_followed(source, bodies) {
                    return invalid(format!(
                        "smoke {}, source {n} follows missing {missing}",
                        smoke.id.0
                    ));
                }
            }
        }
        Ok(())
    }

    /// What a smoke source follows, when the setup hasn't got it.
    fn missing_followed(
        &self,
        source: &crate::smoke::SmokeSource,
        bodies: &[BodyId],
    ) -> Option<String> {
        use crate::smoke::SmokeFrom;
        let (kind, id, there) = match source.from.as_ref()? {
            SmokeFrom::Particles { system, .. } => (
                "particle system",
                system.0,
                self.particle_ids().binary_search(system).is_ok(),
            ),
            SmokeFrom::Material { mpm, .. } => (
                "material body",
                mpm.0,
                self.mpm_ids().binary_search(mpm).is_ok(),
            ),
            SmokeFrom::Liquid { flip, .. } => (
                "liquid",
                flip.0,
                self.flip_ids().binary_search(flip).is_ok(),
            ),
            SmokeFrom::Cloth { cloth, .. } => (
                "cloth",
                cloth.0,
                self.cloth_ids().binary_search(cloth).is_ok(),
            ),
            SmokeFrom::Whitewater { whitewater, .. } => (
                "whitewater",
                whitewater.0,
                self.whitewaters.iter().any(|w| w.id == *whitewater),
            ),
            SmokeFrom::Body { body } => ("body", body.0, bodies.binary_search(body).is_ok()),
        };
        (!there).then(|| format!("{kind} {id}"))
    }

    fn cloth_ids(&self) -> Vec<crate::cloth::ClothId> {
        let mut ids: Vec<crate::cloth::ClothId> = self.cloths.iter().map(|c| c.id).collect();
        ids.sort();
        ids
    }

    fn validate_cloths(&self, bodies: &[BodyId]) -> Result<()> {
        let ids = self.cloth_ids();
        if let Some(pair) = ids.windows(2).find(|w| w[0] == w[1]) {
            return invalid(format!("cloth {} appears twice", pair[0].0));
        }
        let systems = self.particle_ids();
        if let Some(id) = ids.iter().find(|c| {
            bodies.binary_search(&BodyId(c.0)).is_ok()
                || systems.binary_search(&ParticleSystemId(c.0)).is_ok()
        }) {
            return invalid(format!(
                "{} is a cloth and also a body or particle system",
                id.0
            ));
        }
        for cloth in &self.cloths {
            crate::cloth::validate_cloth(cloth, pose_ok)?;
            crate::cloth::validate_attachments(cloth, bodies)?;
            crate::cloth_extension::make_all(cloth)?;
        }
        Ok(())
    }

    fn particle_ids(&self) -> Vec<ParticleSystemId> {
        let mut ids: Vec<ParticleSystemId> = self.particles.iter().map(|p| p.id).collect();
        ids.sort();
        ids
    }

    fn validate_particles(&self, bodies: &[BodyId]) -> Result<()> {
        let ids = self.particle_ids();
        if let Some(pair) = ids.windows(2).find(|w| w[0] == w[1]) {
            return invalid(format!("particle system {} appears twice", pair[0].0));
        }
        if let Some(id) = ids
            .iter()
            .find(|p| bodies.binary_search(&BodyId(p.0)).is_ok())
        {
            return invalid(format!("{} is both a body and a particle system", id.0));
        }
        for system in &self.particles {
            validate_system(system, |s| ids.binary_search(&s).is_ok(), pose_ok)?;
            for e in &system.emitters {
                if let crate::particles::EmitterSource::Elements { from, .. } = e.source
                    && (!self.has_target(from) || from.is_constraint())
                {
                    return invalid(format!(
                        "emitter {} emits from elements this setup doesn't have",
                        e.id.0
                    ));
                }
            }
        }
        Ok(())
    }

    /// Whether the elements a rule or an emitter names are in the setup.
    fn has_target(&self, target: crate::rules::RuleTarget) -> bool {
        use crate::rules::RuleTarget;
        match target {
            RuleTarget::Particles(id) => self.particles.iter().any(|p| p.id == id),
            RuleTarget::Material(id) => self.mpms.iter().any(|m| m.id == id),
            RuleTarget::Liquid(id) => self.flips.iter().any(|f| f.id == id),
            RuleTarget::Whitewater(id) => self.whitewaters.iter().any(|w| w.id == id),
            RuleTarget::Cloth(id) => self.cloths.iter().any(|c| c.id == id),
            RuleTarget::Bodies | RuleTarget::Constraints => true,
            RuleTarget::Constraint(id) => {
                (self.constraints.iter()).any(|c| c.id == id && c.kind != ConstraintKind::Bond)
            }
            RuleTarget::Body(id) => {
                (self.bodies.iter()).any(|b| b.id == id && b.kind == BodyKind::Dynamic)
            }
        }
    }

    fn validate_forces(
        &self,
        ids: &[BodyId],
        kinds: &std::collections::HashMap<BodyId, BodyKind>,
    ) -> Result<()> {
        let mut force_ids: Vec<ForceId> = self.forces.iter().map(|f| f.id).collect();
        force_ids.sort();
        if let Some(pair) = force_ids.windows(2).find(|w| w[0] == w[1]) {
            return invalid(format!("force {} appears twice", pair[0].0));
        }
        for force in &self.forces {
            if !pose_ok(&force.frame)
                || force
                    .track
                    .as_ref()
                    .is_some_and(|t| t.frames.iter().any(|p| !pose_ok(p)))
            {
                return invalid(format!("force {} has a bad frame", force.id.0));
            }
            let systems = self.particle_ids();
            let cloths = self.cloth_ids();
            let flips = self.flip_ids();
            let mpms = self.mpm_ids();
            let smokes = self.smoke_ids();
            validate_force(force, |b| {
                ids.binary_search(&b).is_ok()
                    || systems.binary_search(&ParticleSystemId(b.0)).is_ok()
                    || cloths.binary_search(&crate::cloth::ClothId(b.0)).is_ok()
                    || flips.binary_search(&crate::flip::FlipId(b.0)).is_ok()
                    || mpms.binary_search(&crate::mpm::MpmId(b.0)).is_ok()
                    || smokes.binary_search(&crate::smoke::SmokeId(b.0)).is_ok()
                    || self.whitewaters.iter().any(|w| w.id.0 == b.0)
            })?;
            if let ForceKind::LiquidFlow { liquid } = force.kind
                && flips.binary_search(&liquid).is_err()
            {
                return invalid(format!(
                    "force {} reads liquid {}, which the setup doesn't have",
                    force.id.0, liquid.0
                ));
            }
            if let ForceKind::Flow { domain } = force.kind
                && smokes.binary_search(&domain).is_err()
            {
                return invalid(format!(
                    "force {} reads smoke domain {}, which the setup doesn't have",
                    force.id.0, domain.0
                ));
            }
        }
        let mut goal_bodies: Vec<BodyId> = self.goals.iter().map(|g| g.body).collect();
        goal_bodies.sort();
        if let Some(pair) = goal_bodies.windows(2).find(|w| w[0] == w[1]) {
            return invalid(format!("body {} has two goals", pair[0].0));
        }
        for goal in &self.goals {
            if goal.poses.iter().any(|p| !pose_ok(p)) {
                return invalid(format!("the goal of body {} has a bad pose", goal.body.0));
            }
            validate_goal(goal, |b| kinds.get(&b) == Some(&BodyKind::Dynamic))?;
        }
        Ok(())
    }
}

/// Little FNV-1a, so the hash never changes with a library update.
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

pub(crate) fn hash_json<T: Serialize>(value: &T) -> u64 {
    // Serialising plain structs of numbers and vectors can't fail.
    let bytes = serde_json::to_vec(value).unwrap_or_default();
    bytes.iter().fold(FNV_OFFSET, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    })
}

fn invalid<T>(message: String) -> Result<T> {
    Err(PhysicsError::InvalidSetup(message))
}

fn finite(values: &[f32]) -> bool {
    values.iter().all(|v| v.is_finite())
}

fn pose_ok(pose: &Pose) -> bool {
    let q = pose.rotation;
    let length = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    finite(&pose.position) && finite(&q) && (length - 1.0).abs() <= QUAT_LENGTH_TOLERANCE
}

/// A hull needs a volume: four points at least.
const MIN_HULL_POINTS: usize = 4;

/// Enough finite points, and every triangle corner names one of them.
fn points_ok(points: &[Vec3], triangles: &[[u32; 3]], min_points: usize) -> bool {
    points.len() >= min_points
        && points.iter().all(|p| finite(p))
        && triangles
            .iter()
            .flatten()
            .all(|&i| (i as usize) < points.len())
}

fn validate_settings(s: &SolverSettings) -> Result<()> {
    if s.frame_rate.num == 0 || s.frame_rate.den == 0 {
        return invalid("the frame rate needs a non-zero numerator and denominator".into());
    }
    if s.frame_end < s.frame_start {
        return invalid("the last frame comes before the first".into());
    }
    if s.substeps == 0 || s.iterations == 0 || s.checkpoint_interval == 0 {
        return invalid("substeps, iterations and checkpoint interval must be at least 1".into());
    }
    if !finite(&s.gravity) {
        return invalid("gravity is not a finite vector".into());
    }
    let scale_ok = |v: &f32| (MIN_TIME_SCALE..=MAX_TIME_SCALE).contains(v);
    if !s.time_scale.iter().all(scale_ok) {
        return invalid(format!(
            "the time scale must be between {MIN_TIME_SCALE} and {MAX_TIME_SCALE}"
        ));
    }
    Ok(())
}

fn validate_body(body: &BodyDesc) -> Result<()> {
    let id = body.id.0;
    if !pose_ok(&body.start_pose) {
        return invalid(format!("body {id} has a bad start pose"));
    }
    let v = body.start_velocity;
    if !finite(&v.linear) || !finite(&v.angular) {
        return invalid(format!("body {id} has a bad start velocity"));
    }
    let amount = match body.mass {
        MassSpec::Density(d) => d,
        MassSpec::Mass(m) => m,
    };
    if !(amount.is_finite() && amount > 0.0) {
        return invalid(format!("body {id} needs a positive mass or density"));
    }
    if let Some(shape) = &body.reshape {
        if body.kind == BodyKind::Static {
            return invalid(format!(
                "body {id} is a collider and can't change its shape"
            ));
        }
        shape.check(&format!("the shape of body {id}"))?;
    }
    Ok(())
}

fn validate_collider(c: &ColliderDesc) -> Result<()> {
    let id = c.body.0;
    let sizes_ok = match &c.shape {
        ColliderShape::Box { half_extents } => {
            half_extents.iter().all(|&h| h > 0.0 && h.is_finite())
        }
        ColliderShape::Sphere { radius } => *radius > 0.0 && radius.is_finite(),
        ColliderShape::Capsule {
            half_height,
            radius,
        } => *half_height >= 0.0 && *radius > 0.0 && finite(&[*half_height, *radius]),
        ColliderShape::ConvexHull { points } => points_ok(points, &[], MIN_HULL_POINTS),
        ColliderShape::TriMesh { points, triangles }
        | ColliderShape::ConvexDecomposition { points, triangles } => {
            !triangles.is_empty() && points_ok(points, triangles, 3)
        }
    };
    if !sizes_ok {
        return invalid(format!(
            "a collider of body {id} has a size of zero or less, or bad points"
        ));
    }
    if !pose_ok(&c.offset) {
        return invalid(format!("a collider of body {id} has a bad offset"));
    }
    let numbers = [c.friction, c.restitution, c.margin];
    if !finite(&numbers) || numbers.iter().any(|&n| n < 0.0) {
        return invalid(format!(
            "a collider of body {id} has a negative or bad material value"
        ));
    }
    Ok(())
}
