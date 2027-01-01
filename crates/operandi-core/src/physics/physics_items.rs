//! Rigid-body physics in the scene (physics handoff spec, stage 0 and 1):
//! the Dynamics Solver item and the body block a mesh or locator item
//! carries once it is made dynamic, kinematic or a collider.
//!
//! These are scene data only: they save, load and undo with the scene
//! whether or not the build links the solver (the `physics` feature).
//! Simulating, the cache and the poses it shows live in
//! `physics_runtime.rs`; nothing here is ever written by a simulation.
//!
//! Every name, default and range here is Operandi's own and
//! *provisional* until the Dynamics behaviour spec lands
//! (docs/SPECIFICATION_QUESTIONS.md, PHYS-Q01..).
// Which settings of a solver reach what; other crates reach it here.
pub use crate::physics::physics_solver_uses::SolverUses;
use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::locator::LocatorKind;
use crate::scene::{Item, Scene, Transform};

/// A new Dynamics Solver's name and its Add Item entry.
pub const SOLVER_NAME: &str = "Dynamics Solver";

/// Earth's gravity, m/s², pointing down the world's Y axis.
pub const EARTH_GRAVITY: f64 = 9.81;
/// Water's density, kg/m³: a body's density until it is set.
pub const DEFAULT_DENSITY: f64 = 1000.0;
/// Solver steps per frame until it is set.
pub const DEFAULT_SUBSTEPS: u32 = 4;
/// Contact solver passes per step until it is set.
pub const DEFAULT_ITERATIONS: u32 = 8;
/// A checkpoint (the solver's whole state) every this many frames.
pub const DEFAULT_CHECKPOINT_INTERVAL: u32 = 10;
/// Friction until it is set (a coefficient, no unit).
pub const DEFAULT_FRICTION: f64 = 0.5;
/// A locator body's collider size, metres, when it has no mesh to fit.
pub const DEFAULT_LOCATOR_SIZE: f64 = 1.0;

/// Ranges every edit is checked against.
pub const SUBSTEPS_RANGE: std::ops::RangeInclusive<u32> = 1..=64;
pub const ITERATIONS_RANGE: std::ops::RangeInclusive<u32> = 1..=100;
pub const CHECKPOINT_RANGE: std::ops::RangeInclusive<u32> = 1..=1000;
/// kg/m³: from aerogel to beyond osmium.
pub const DENSITY_RANGE: std::ops::RangeInclusive<f64> = 0.001..=100_000.0;
/// kg.
pub const MASS_RANGE: std::ops::RangeInclusive<f64> = 1.0e-6..=1.0e9;
pub const FRICTION_RANGE: std::ops::RangeInclusive<f64> = 0.0..=10.0;
pub const RESTITUTION_RANGE: std::ops::RangeInclusive<f64> = 0.0..=1.0;
/// Metres.
pub const MARGIN_RANGE: std::ops::RangeInclusive<f64> = 0.0..=1.0;
/// m/s and rad/s, per axis.
pub const SPEED_LIMIT: f64 = 1.0e4;
/// m/s², per axis.
pub const GRAVITY_LIMIT: f64 = 1.0e4;
/// Time Scale's range: a thousandth of real time (slow motion) to a
/// hundred times it. Operandi's own and *provisional* (PHYS-Q01).
pub const TIME_SCALE_RANGE: std::ops::RangeInclusive<f64> = 0.001..=100.0;
/// Metres, a locator body's collider size.
pub const SIZE_RANGE: std::ops::RangeInclusive<f64> = 1.0e-4..=1.0e4;

/// How a body takes part in the simulation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BodyRole {
    /// Moved by the solver (Make Dynamic).
    #[default]
    Dynamic,
    /// Moved by its own animation; pushes dynamic bodies, nothing pushes
    /// it (Make Kinematic).
    Kinematic,
    /// Never moves; dynamic bodies hit it (Make Collider).
    Collider,
}

impl BodyRole {
    pub const ALL: [BodyRole; 3] = [BodyRole::Dynamic, BodyRole::Kinematic, BodyRole::Collider];
    /// The word scripts and panels use.
    pub fn word(self) -> &'static str {
        match self {
            BodyRole::Dynamic => "dynamic",
            BodyRole::Kinematic => "kinematic",
            BodyRole::Collider => "collider",
        }
    }
    /// The Make command's undo step.
    pub fn make_label(self) -> &'static str {
        match self {
            BodyRole::Dynamic => "Make Dynamic",
            BodyRole::Kinematic => "Make Kinematic",
            BodyRole::Collider => "Make Collider",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|r| r.word().eq_ignore_ascii_case(word))
    }
}

/// The shape the solver gives a body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ColliderChoice {
    /// A box or sphere when the mesh is one, else its convex hull
    /// (a mesh collider for a body that never moves).
    #[default]
    Auto,
    /// The mesh's bounding box.
    Box,
    /// A sphere around the bounding box's centre, as wide as its largest
    /// side.
    Sphere,
    /// A capsule along the item's Y axis inside the bounding box.
    Capsule,
    /// The convex hull of the mesh's points.
    ConvexHull,
    /// The mesh's own triangles; only for kinematic bodies and colliders.
    Mesh,
    /// Convex pieces that follow a concave mesh.
    Decomposition,
}

impl ColliderChoice {
    pub const ALL: [ColliderChoice; 7] = [
        ColliderChoice::Auto,
        ColliderChoice::Box,
        ColliderChoice::Sphere,
        ColliderChoice::Capsule,
        ColliderChoice::ConvexHull,
        ColliderChoice::Mesh,
        ColliderChoice::Decomposition,
    ];
    pub fn word(self) -> &'static str {
        match self {
            ColliderChoice::Auto => "auto",
            ColliderChoice::Box => "box",
            ColliderChoice::Sphere => "sphere",
            ColliderChoice::Capsule => "capsule",
            ColliderChoice::ConvexHull => "convexHull",
            ColliderChoice::Mesh => "mesh",
            ColliderChoice::Decomposition => "decomposition",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ColliderChoice::Auto => "Automatic",
            ColliderChoice::Box => "Box",
            ColliderChoice::Sphere => "Sphere",
            ColliderChoice::Capsule => "Capsule",
            ColliderChoice::ConvexHull => "Convex Hull",
            ColliderChoice::Mesh => "Mesh",
            ColliderChoice::Decomposition => "Convex Decomposition",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|c| c.word().eq_ignore_ascii_case(word) || c.label().eq_ignore_ascii_case(word))
    }
}

/// Whether a body's weight comes from its density or is given whole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MassMode {
    #[default]
    Density,
    Mass,
}

/// The physics block of a mesh or locator item (`ItemCommon::physics`).
/// SI units: metres, kilograms, seconds, radians.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PhysicsBody {
    pub role: BodyRole,
    pub shape: ColliderChoice,
    pub mass_mode: MassMode,
    /// kg/m³, used with `MassMode::Density`.
    pub density: f64,
    /// kg, used with `MassMode::Mass`.
    pub mass: f64,
    pub friction: f64,
    /// Bounciness, 0 (none) to 1 (keeps all its speed).
    pub restitution: f64,
    /// Extra contact distance, metres.
    pub margin: f64,
    /// Start velocity, m/s in world space.
    pub velocity: DVec3,
    /// Start spin, rad/s about world axes.
    pub spin: DVec3,
    /// May the solver put it to sleep once it rests.
    pub may_sleep: bool,
    /// Activation: it starts asleep and stays where it is until something
    /// hits it (a wall that stands until a ball strikes it). Native
    /// version 106.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub start_asleep: bool,
    /// Reshape Each Frame: the item's Mesh Stack runs after every frame
    /// on the shape the body had in it, with a weight map `hit` on the
    /// polygons that touched something, and the body takes the result as
    /// its shape
    /// (operandi-physics reshape.rs). Native version 170.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reshape: bool,
    /// How fast its motion and spin die away as in still air, per second
    /// (0, none): each solver step divides its velocity by 1 + step
    /// length × damping (scene feature `body_damping`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub linear_damping: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angular_damping: f64,
    /// How much of the solver's gravity pulls it: 1 all, 0 none (it
    /// floats until something pushes it), scene feature
    /// `body_gravity_scale`.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub gravity_scale: f64,
    /// The collision groups it is in (bits) and those it hits.
    pub group: u32,
    pub filter: u32,
    /// The collider's size for a locator (no mesh), metres.
    pub size: f64,
    /// The Dynamics Solver it belongs to; `None` is the scene's first one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solver: Option<u64>,
    /// A goal (stage 3): the item whose animated pose pulls this dynamic
    /// body like a damped spring. Native version 98.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<u64>,
    /// How hard the goal pulls (1/s²) and how much it calms (1/s); the
    /// same for light and heavy bodies.
    #[serde(skip_serializing_if = "is_default_goal_stiffness")]
    pub goal_stiffness: f64,
    #[serde(skip_serializing_if = "is_default_goal_damping")]
    pub goal_damping: f64,
    /// Whether the goal turns the body too.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub goal_turn: bool,
    /// An Instancer's copies joined one to the next (scene feature `replica_links`;
    /// physics_replica_links.rs): the Dynamics Constraint item whose
    /// settings every link takes. A chain, a track, a bead string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<u64>,
    /// The last copy is joined back to the first: a closed loop (a
    /// tank's track, a necklace).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub link_closed: bool,
    /// Kelvin above the air, as smoke's temperature: melting material
    /// that touches the body takes on this temperature (a hot plate, an
    /// iron, a cold mould). 0 is the air's own (scene feature
    /// `body_temperature`, PHYS-Q63).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub temperature: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// Kelvin a body's temperature stays within, either way from the air's.
pub const BODY_TEMPERATURE_RANGE: std::ops::RangeInclusive<f64> =
    -crate::physics_continua_melting::MAX_MELTING_POINT
        ..=crate::physics_continua_melting::MAX_MELTING_POINT;

/// A goal's pull until it is set, 1/s² (about a 1.6 Hz spring).
pub const DEFAULT_GOAL_STIFFNESS: f64 = 100.0;
/// A goal's calming until it is set, 1/s (close to critical at 100).
pub const DEFAULT_GOAL_DAMPING: f64 = 20.0;
/// Goal stiffness and damping, 1/s² and 1/s.
pub const GOAL_RANGE: std::ops::RangeInclusive<f64> = 0.0..=1.0e6;

fn is_default_goal_stiffness(v: &f64) -> bool {
    *v == DEFAULT_GOAL_STIFFNESS
}
fn one() -> f64 {
    1.0
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

/// A body's share of gravity (negative pulls it up).
pub const GRAVITY_SCALE_RANGE: std::ops::RangeInclusive<f64> = -100.0..=100.0;

/// Linear and angular damping, per second.
pub const DAMPING_RANGE: std::ops::RangeInclusive<f64> = 0.0..=1.0e3;

fn is_default_goal_damping(v: &f64) -> bool {
    *v == DEFAULT_GOAL_DAMPING
}

impl PhysicsBody {
    /// Whether it uses anything from native version 98.
    pub fn has_goal_settings(&self) -> bool {
        self.goal.is_some()
            || self.goal_stiffness != DEFAULT_GOAL_STIFFNESS
            || self.goal_damping != DEFAULT_GOAL_DAMPING
            || self.goal_turn
    }
}

impl Default for PhysicsBody {
    fn default() -> Self {
        Self {
            role: BodyRole::Dynamic,
            shape: ColliderChoice::Auto,
            mass_mode: MassMode::Density,
            density: DEFAULT_DENSITY,
            mass: 1.0,
            friction: DEFAULT_FRICTION,
            restitution: 0.0,
            margin: 0.0,
            velocity: DVec3::ZERO,
            spin: DVec3::ZERO,
            may_sleep: true,
            start_asleep: false,
            reshape: false,
            linear_damping: 0.0,
            angular_damping: 0.0,
            gravity_scale: 1.0,
            group: u32::MAX,
            filter: u32::MAX,
            size: DEFAULT_LOCATOR_SIZE,
            solver: None,
            goal: None,
            goal_stiffness: DEFAULT_GOAL_STIFFNESS,
            goal_damping: DEFAULT_GOAL_DAMPING,
            goal_turn: false,
            link: None,
            link_closed: false,
            temperature: 0.0,
        }
    }
}

/// Which rigid-body solver a Dynamics Solver runs (provisional names,
/// PHYS-Q10). Rapier is the default and the fallback; AVBD holds tall
/// stacks and heavy-on-light piles better (Jason, 2026-12-06, decision 3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SolverMethod {
    #[default]
    Rapier,
    Avbd,
}

impl SolverMethod {
    pub const ALL: [SolverMethod; 2] = [SolverMethod::Rapier, SolverMethod::Avbd];
    pub fn word(self) -> &'static str {
        match self {
            SolverMethod::Rapier => "rapier",
            SolverMethod::Avbd => "avbd",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            SolverMethod::Rapier => "Rapier",
            SolverMethod::Avbd => "AVBD",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|m| m.word().eq_ignore_ascii_case(word))
    }
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Where a solver computes particles (physics stage 7): the CPU, the
/// reference, or the graphics card, which gives the same result on the
/// same machine and stays within a small tolerance elsewhere. Bodies and
/// cloth always step on the CPU; a particle system a force reaches, or
/// that meets a hull or mesh collider, does too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SolverCompute {
    #[default]
    Cpu,
    Gpu,
}

impl SolverCompute {
    pub const ALL: [SolverCompute; 2] = [SolverCompute::Cpu, SolverCompute::Gpu];
    pub fn word(self) -> &'static str {
        match self {
            SolverCompute::Cpu => "cpu",
            SolverCompute::Gpu => "gpu",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            SolverCompute::Cpu => "CPU",
            SolverCompute::Gpu => "Graphics Card",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|m| m.word().eq_ignore_ascii_case(word))
    }
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// The settings of a Dynamics Solver item (`ItemCommon::dynamics_solver`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DynamicsSolver {
    /// Off, its bodies stay at their setup poses.
    pub enabled: bool,
    /// First and last frame; `None` follows the scene's time range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<i64>,
    pub substeps: u32,
    pub iterations: u32,
    /// m/s², world space.
    pub gravity: DVec3,
    pub seed: u64,
    pub checkpoint_interval: u32,
    /// Left out of the scene file while it is Rapier, so scenes saved
    /// before the choice existed are unchanged.
    #[serde(skip_serializing_if = "SolverMethod::is_default")]
    pub method: SolverMethod,
    /// Left out of the scene file while it is the CPU.
    #[serde(skip_serializing_if = "SolverCompute::is_default")]
    pub compute: SolverCompute,
    /// Rules run on its particles and material points once a frame
    /// (physics_rules.rs, native version 163).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<crate::physics_rules::SimRule>,
    /// Slow motion: the simulated seconds of each frame as a share of the
    /// frame (1 real time, 0.1 ten times slower). A keyed channel is read
    /// on every frame (physics_adapter.rs). Left out of the scene file at
    /// 1 (native version 203).
    #[serde(skip_serializing_if = "is_real_time")]
    pub time_scale: f64,
}

fn is_real_time(v: &f64) -> bool {
    *v == 1.0
}

impl Default for DynamicsSolver {
    fn default() -> Self {
        Self {
            enabled: true,
            start: None,
            end: None,
            substeps: DEFAULT_SUBSTEPS,
            iterations: DEFAULT_ITERATIONS,
            gravity: DVec3::new(0.0, -EARTH_GRAVITY, 0.0),
            seed: 1,
            checkpoint_interval: DEFAULT_CHECKPOINT_INTERVAL,
            method: SolverMethod::Rapier,
            compute: SolverCompute::Cpu,
            rules: Vec::new(),
            time_scale: 1.0,
        }
    }
}

/// One change to a body block, applied to every item it names.
#[derive(Clone, Debug, PartialEq)]
pub enum BodyEdit {
    Role(BodyRole),
    Shape(ColliderChoice),
    MassMode(MassMode),
    Density(f64),
    Mass(f64),
    Friction(f64),
    Restitution(f64),
    Margin(f64),
    Velocity(DVec3),
    Spin(DVec3),
    MaySleep(bool),
    StartAsleep(bool),
    Reshape(bool),
    LinearDamping(f64),
    AngularDamping(f64),
    GravityScale(f64),
    Group(u32),
    Filter(u32),
    Size(f64),
    Solver(Option<u64>),
    Goal(Option<u64>),
    GoalStiffness(f64),
    GoalDamping(f64),
    GoalTurn(bool),
    /// The constraint item that joins an Instancer's copies, or none.
    Link(Option<u64>),
    LinkClosed(bool),
    /// Kelvin above the air that melting material touching it takes on.
    Temperature(f64),
}

impl BodyEdit {
    /// The undo step's name.
    pub fn label(&self) -> &'static str {
        match self {
            BodyEdit::Role(_) => "Body Type",
            BodyEdit::Shape(_) => "Collision Shape",
            BodyEdit::MassMode(_) => "Mass Mode",
            BodyEdit::Density(_) => "Density",
            BodyEdit::Mass(_) => "Mass",
            BodyEdit::Friction(_) => "Friction",
            BodyEdit::Restitution(_) => "Bounce",
            BodyEdit::Margin(_) => "Collision Margin",
            BodyEdit::Velocity(_) => "Start Velocity",
            BodyEdit::Spin(_) => "Start Spin",
            BodyEdit::MaySleep(_) => "Allow Sleep",
            BodyEdit::StartAsleep(_) => "Start Asleep",
            BodyEdit::Reshape(_) => "Reshape Each Frame",
            BodyEdit::LinearDamping(_) => "Linear Damping",
            BodyEdit::AngularDamping(_) => "Angular Damping",
            BodyEdit::GravityScale(_) => "Gravity Scale",
            BodyEdit::Group(_) => "Collision Group",
            BodyEdit::Filter(_) => "Collides With",
            BodyEdit::Size(_) => "Collider Size",
            BodyEdit::Solver(_) => "Solver",
            BodyEdit::Goal(_) => "Goal",
            BodyEdit::GoalStiffness(_) => "Goal Strength",
            BodyEdit::GoalDamping(_) => "Goal Damping",
            BodyEdit::GoalTurn(_) => "Goal Turns",
            BodyEdit::Link(_) => "Link Copies",
            BodyEdit::LinkClosed(_) => "Close the Loop",
            BodyEdit::Temperature(_) => "Body Temperature",
        }
    }

    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        let range = |name: &str, v: f64, r: &std::ops::RangeInclusive<f64>| {
            if v.is_finite() && r.contains(&v) {
                Ok(())
            } else {
                Err(format!(
                    "{name} must be between {} and {}",
                    r.start(),
                    r.end()
                ))
            }
        };
        let speed = |name: &str, v: DVec3| {
            if v.is_finite() && v.abs().max_element() <= SPEED_LIMIT {
                Ok(())
            } else {
                Err(format!(
                    "{name} must be finite and at most {SPEED_LIMIT} per axis"
                ))
            }
        };
        match self {
            BodyEdit::Density(v) => range("Density", *v, &DENSITY_RANGE),
            BodyEdit::Mass(v) => range("Mass", *v, &MASS_RANGE),
            BodyEdit::Friction(v) => range("Friction", *v, &FRICTION_RANGE),
            BodyEdit::Restitution(v) => range("Bounce", *v, &RESTITUTION_RANGE),
            BodyEdit::Margin(v) => range("Collision Margin", *v, &MARGIN_RANGE),
            BodyEdit::Size(v) => range("Collider Size", *v, &SIZE_RANGE),
            BodyEdit::LinearDamping(v) => range("Linear Damping", *v, &DAMPING_RANGE),
            BodyEdit::AngularDamping(v) => range("Angular Damping", *v, &DAMPING_RANGE),
            BodyEdit::GravityScale(v) => range("Gravity Scale", *v, &GRAVITY_SCALE_RANGE),
            BodyEdit::Velocity(v) => speed("Start Velocity", *v),
            BodyEdit::Spin(v) => speed("Start Spin", *v),
            BodyEdit::GoalStiffness(v) => range("Goal Strength", *v, &GOAL_RANGE),
            BodyEdit::GoalDamping(v) => range("Goal Damping", *v, &GOAL_RANGE),
            BodyEdit::Temperature(v) => range("Temperature", *v, &BODY_TEMPERATURE_RANGE),
            _ => Ok(()),
        }
    }

    pub fn apply(&self, body: &mut PhysicsBody) {
        match *self {
            BodyEdit::Role(v) => body.role = v,
            BodyEdit::Shape(v) => body.shape = v,
            BodyEdit::MassMode(v) => body.mass_mode = v,
            BodyEdit::Density(v) => body.density = v,
            BodyEdit::Mass(v) => body.mass = v,
            BodyEdit::Friction(v) => body.friction = v,
            BodyEdit::Restitution(v) => body.restitution = v,
            BodyEdit::Margin(v) => body.margin = v,
            BodyEdit::Velocity(v) => body.velocity = v,
            BodyEdit::Spin(v) => body.spin = v,
            BodyEdit::MaySleep(v) => body.may_sleep = v,
            BodyEdit::StartAsleep(v) => body.start_asleep = v,
            BodyEdit::Reshape(v) => body.reshape = v,
            BodyEdit::LinearDamping(v) => body.linear_damping = v,
            BodyEdit::AngularDamping(v) => body.angular_damping = v,
            BodyEdit::GravityScale(v) => body.gravity_scale = v,
            BodyEdit::Group(v) => body.group = v,
            BodyEdit::Filter(v) => body.filter = v,
            BodyEdit::Size(v) => body.size = v,
            BodyEdit::Solver(v) => body.solver = v,
            BodyEdit::Goal(v) => body.goal = v,
            BodyEdit::GoalStiffness(v) => body.goal_stiffness = v,
            BodyEdit::GoalDamping(v) => body.goal_damping = v,
            BodyEdit::GoalTurn(v) => body.goal_turn = v,
            BodyEdit::Link(v) => body.link = v,
            BodyEdit::LinkClosed(v) => body.link_closed = v,
            BodyEdit::Temperature(v) => body.temperature = v,
        }
    }
}

/// One change to a Dynamics Solver.
#[derive(Clone, Debug, PartialEq)]
pub enum SolverEdit {
    Enabled(bool),
    Start(Option<i64>),
    End(Option<i64>),
    Substeps(u32),
    Iterations(u32),
    Gravity(DVec3),
    Seed(u64),
    CheckpointInterval(u32),
    Method(SolverMethod),
    Compute(SolverCompute),
    TimeScale(f64),
    /// The whole list of rules.
    Rules(Vec<crate::physics_rules::SimRule>),
}

impl SolverEdit {
    pub fn label(&self) -> &'static str {
        match self {
            SolverEdit::Enabled(_) => "Solver Enable",
            SolverEdit::Start(_) => "Solver Start Frame",
            SolverEdit::End(_) => "Solver End Frame",
            SolverEdit::Substeps(_) => "Substeps",
            SolverEdit::Iterations(_) => "Iterations",
            SolverEdit::Gravity(_) => "Gravity",
            SolverEdit::Seed(_) => "Seed",
            SolverEdit::CheckpointInterval(_) => "Checkpoint Interval",
            SolverEdit::Method(_) => "Solver Method",
            SolverEdit::Compute(_) => "Solver Compute",
            SolverEdit::TimeScale(_) => "Time Scale",
            SolverEdit::Rules(_) => "Simulation Rules",
        }
    }

    pub fn check(&self) -> Result<()> {
        let count = |name: &str, v: u32, r: &std::ops::RangeInclusive<u32>| {
            if r.contains(&v) {
                Ok(())
            } else {
                Err(format!(
                    "{name} must be between {} and {}",
                    r.start(),
                    r.end()
                ))
            }
        };
        match self {
            SolverEdit::Substeps(v) => count("Substeps", *v, &SUBSTEPS_RANGE),
            SolverEdit::Iterations(v) => count("Iterations", *v, &ITERATIONS_RANGE),
            SolverEdit::CheckpointInterval(v) => {
                count("Checkpoint Interval", *v, &CHECKPOINT_RANGE)
            }
            SolverEdit::Gravity(g) if !g.is_finite() || g.abs().max_element() > GRAVITY_LIMIT => {
                Err(format!(
                    "Gravity must be finite and at most {GRAVITY_LIMIT} per axis"
                ))
            }
            SolverEdit::Start(Some(f)) | SolverEdit::End(Some(f))
                if f.unsigned_abs() > i32::MAX as u64 / 2 =>
            {
                Err("That frame is out of range".into())
            }
            SolverEdit::TimeScale(v) if !TIME_SCALE_RANGE.contains(v) => Err(format!(
                "Time Scale must be between {} and {}",
                TIME_SCALE_RANGE.start(),
                TIME_SCALE_RANGE.end()
            )),
            SolverEdit::Rules(rules) => crate::physics_rules::check(rules),
            _ => Ok(()),
        }
    }

    pub fn apply(&self, solver: &mut DynamicsSolver) {
        if let SolverEdit::Rules(rules) = self {
            solver.rules = rules.clone();
            return;
        }
        match *self {
            SolverEdit::Enabled(v) => solver.enabled = v,
            SolverEdit::Start(v) => solver.start = v,
            SolverEdit::End(v) => solver.end = v,
            SolverEdit::Substeps(v) => solver.substeps = v,
            SolverEdit::Iterations(v) => solver.iterations = v,
            SolverEdit::Gravity(v) => solver.gravity = v,
            SolverEdit::Seed(v) => solver.seed = v,
            SolverEdit::CheckpointInterval(v) => solver.checkpoint_interval = v,
            SolverEdit::Method(v) => solver.method = v,
            SolverEdit::Compute(v) => solver.compute = v,
            SolverEdit::TimeScale(v) => solver.time_scale = v,
            SolverEdit::Rules(_) => {}
        }
    }
}

/// The physics block of an item (`ItemCommon::physics`): what kind of
/// physics item it is, with its settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PhysicsData {
    /// A dynamic, kinematic or collider body (a mesh or transform locator).
    Body(PhysicsBody),
    /// A Dynamics Solver's settings (a `DynamicsSolver` locator).
    Solver(DynamicsSolver),
    /// The joint settings of a Dynamics Constraint locator.
    Constraint(crate::physics_constraints::PhysicsConstraint),
    /// A Dynamics Force's settings (a `DynamicsForce` locator,
    /// physics_forces.rs). Native version 98.
    Force(crate::physics_forces::PhysicsForce),
    /// A particle system's settings (a Particles mesh item,
    /// physics_particles.rs). Native version 100.
    Particles(crate::physics_particles::ParticleSystem),
    /// A Particle Emitter's settings (a `ParticleEmitter` locator,
    /// physics_particles.rs). Native version 100.
    Emitter(crate::physics_particles::ParticleEmitter),
    /// A cloth's settings (a mesh item, physics_cloth.rs). Native version
    /// 101.
    Cloth(crate::physics_cloth::ClothSettings),
    /// A material body's settings: sand, snow, soil or a liquid (a mesh
    /// item, physics_continua.rs). Native version 103.
    Continuum(crate::physics_continua::ContinuumSettings),
    /// A Smoke Domain's settings (a VDB Volume item, physics_smoke.rs).
    /// Native version 104.
    SmokeDomain(crate::physics_smoke::SmokeDomain),
    /// A smoke source's settings (a mesh item or locator,
    /// physics_smoke.rs). Native version 104.
    SmokeSource(crate::physics_smoke::SmokeSource),
    /// A Particle Surface's settings (a mesh item, physics_surface.rs).
    /// Native version 113.
    ParticleSurface(crate::physics::physics_surface::ParticleSurface),
    /// A Whitewater's settings (a mesh item, physics_whitewater.rs).
    /// Native version 155.
    Whitewater(crate::physics::physics_whitewater::Whitewater),
    /// A World item's settings: any solver kind on the common interface
    /// (a mesh item, physics_world.rs). Scene feature `world_items`.
    World(crate::physics::physics_world::WorldItem),
}

impl Item {
    /// A Dynamics Solver item.
    pub fn is_dynamics_solver(&self) -> bool {
        self.locator == Some(LocatorKind::DynamicsSolver)
    }
    /// Its settings, when it is a Dynamics Solver.
    pub fn dynamics_solver(&self) -> Option<&DynamicsSolver> {
        if !self.is_dynamics_solver() {
            return None;
        }
        match self.common.physics.as_deref() {
            Some(PhysicsData::Solver(s)) => Some(s),
            _ => None,
        }
    }
    /// A Dynamics Solver's settings to change.
    pub fn dynamics_solver_mut(&mut self) -> Option<&mut DynamicsSolver> {
        if !self.is_dynamics_solver() {
            return None;
        }
        match self.common.physics.as_deref_mut() {
            Some(PhysicsData::Solver(s)) => Some(s),
            _ => None,
        }
    }
    /// The physics block of a mesh or locator body.
    pub fn physics_body(&self) -> Option<&PhysicsBody> {
        match self.common.physics.as_deref() {
            Some(PhysicsData::Body(b)) => Some(b),
            _ => None,
        }
    }
    /// A body's physics block to change.
    pub fn physics_body_mut(&mut self) -> Option<&mut PhysicsBody> {
        match self.common.physics.as_deref_mut() {
            Some(PhysicsData::Body(b)) => Some(b),
            _ => None,
        }
    }
    /// Whether this item can carry a physics block: a mesh item (not a
    /// Static Mesh's edit rule matters here: placing it is allowed) or a
    /// transform locator.
    /// An Instancer can be one too: each of its copies becomes a body
    /// (stage 5, physics_replica_adapter.rs).
    pub fn can_be_body(&self) -> bool {
        (self.is_mesh() && !self.is_particles())
            || self.is_transform_locator()
            || self.replicator.is_some()
    }
}

/// What a solver hands back to the scene. Every solver's output is one
/// of these four kinds (Jason, 2026-12-05); the rigid-body solver gives
/// transforms. Later solvers fill the others: points (particles), meshes
/// (cloth, soft bodies), volumes (smoke, fire; the VDB Volume item).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolverOutput {
    Transforms,
    Points,
    Meshes,
    Volumes,
}

impl SolverOutput {
    pub fn word(self) -> &'static str {
        match self {
            Self::Transforms => "transforms",
            Self::Points => "points",
            Self::Meshes => "meshes",
            Self::Volumes => "volumes",
        }
    }
}

impl DynamicsSolver {
    /// What this solver's output is. A Dynamics Solver simulates rigid
    /// bodies, so it moves item transforms.
    pub fn output(&self) -> SolverOutput {
        SolverOutput::Transforms
    }
}

/// Simulated world matrices by item id (`Scene::physics_poses`). Shared
/// by scene copies, never saved, and equal to any other: it is a view of
/// the cache, not document state.
#[derive(Clone, Default)]
pub struct PhysicsPoses(std::sync::Arc<std::collections::BTreeMap<u64, glam::DMat4>>);

impl PhysicsPoses {
    pub fn new(poses: std::collections::BTreeMap<u64, glam::DMat4>) -> Self {
        Self(std::sync::Arc::new(poses))
    }
    /// Cache identity. Scene equality deliberately ignores these poses.
    pub(crate) fn same_snapshot(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0) || (self.is_empty() && other.is_empty())
    }

    pub fn get(&self, id: u64) -> Option<glam::DMat4> {
        self.0.get(&id).copied()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn iter(&self) -> impl Iterator<Item = (u64, glam::DMat4)> + '_ {
        self.0.iter().map(|(&id, &m)| (id, m))
    }
}

impl PartialEq for PhysicsPoses {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for PhysicsPoses {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PhysicsPoses({} bodies)", self.0.len())
    }
}

/// The frame range a solver covers in a scene (start, end), inclusive.
pub fn solver_range(scene: &Scene, solver: &DynamicsSolver) -> (i64, i64) {
    let rate = scene.time.rate;
    let start = solver
        .start
        .unwrap_or_else(|| rate.frame_at(scene.time.start));
    let end = solver.end.unwrap_or_else(|| rate.frame_at(scene.time.end));
    (start, end.max(start))
}

impl Scene {
    /// The Dynamics Solver items, in item order.
    pub fn dynamics_solvers(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.dynamics_solver().is_some())
    }
    /// The solver body `item` belongs to: its own pick when that is still
    /// a solver, else the scene's first one.
    pub fn solver_of(&self, item: &Item) -> Option<u64> {
        let body = item.physics_body()?;
        if let Some(id) = body.solver
            && self.item(id).is_some_and(|s| s.dynamics_solver().is_some())
        {
            return Some(id);
        }
        self.dynamics_solvers().next().map(|s| s.id)
    }
    /// Adds a Dynamics Solver at the end of the item list; the selection
    /// is left alone.
    pub fn add_dynamics_solver(&mut self) -> Result<u64> {
        let id = self.add_locator_kind(LocatorKind::DynamicsSolver, SOLVER_NAME)?;
        let item = self.item_mut(id).expect("just added");
        item.common.physics = Some(Box::new(PhysicsData::Solver(DynamicsSolver::default())));
        item.transform = Transform::default();
        Ok(id)
    }
}

/// Whether a body in `scene` is damped
/// (`scene-features/body_damping.feature`).
pub(crate) fn has_body_damping(scene: &crate::Scene) -> bool {
    (scene.items.iter())
        .filter_map(|i| i.physics_body())
        .any(|b| b.linear_damping != 0.0 || b.angular_damping != 0.0)
}

/// Whether a body in `scene` feels other than all of gravity
/// (`scene-features/body_gravity_scale.feature`).
pub(crate) fn has_body_gravity_scale(scene: &crate::Scene) -> bool {
    (scene.items.iter())
        .filter_map(|i| i.physics_body())
        .any(|b| b.gravity_scale != 1.0)
}

/// Whether an Instancer in `scene` links its copies
/// (`scene-features/replica_links.feature`).
pub(crate) fn has_replica_links(scene: &crate::Scene) -> bool {
    (scene.items.iter())
        .filter_map(|i| i.physics_body())
        .any(|b| b.link.is_some() || b.link_closed)
}

/// Whether a body has a temperature (scene feature `body_temperature`).
pub(crate) fn has_body_temperature(scene: &crate::Scene) -> bool {
    (scene.items.iter())
        .filter_map(|i| i.physics_body())
        .any(|b| b.temperature != 0.0)
}
