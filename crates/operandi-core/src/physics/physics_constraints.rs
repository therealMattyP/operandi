//! Constraints between physics bodies (physics stage 2, core side): the
//! Dynamics Constraint item, a locator whose place and turn are the
//! joint's frame. A hinge turns about the item's X axis and a slider
//! slides along it. It joins body A to body B, or to the world when B is
//! empty; angles, slides, limits and motors measure A against B.
//!
//! Scene data only, like `physics_items.rs`: it saves, loads and undoes
//! whether or not the build links the solver. Every name, default and
//! range here is Operandi's own and *provisional* until the Dynamics
//! behaviour spec lands (PHYS-Q11..Q13 in docs/SPECIFICATION_QUESTIONS.md).
use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::locator::LocatorKind;
use crate::physics_constraint_axes::{AXIS_COUNT, Axes, AxisEdit, default_axes, is_default_axes};
use crate::physics_items::PhysicsData;
use crate::scene::{Item, Scene, Transform};

/// A new constraint's name base.
pub const CONSTRAINT_NAME: &str = "Constraint";
/// Glue joins bodies whose bounding boxes are this close, metres, until
/// the command is given another distance.
pub const DEFAULT_GLUE_DISTANCE: f64 = 0.001;
/// A spring's stiffness until it is set, N/m.
pub const DEFAULT_SPRING_STIFFNESS: f64 = 1000.0;
/// A spring's damping until it is set, N·s/m.
pub const DEFAULT_SPRING_DAMPING: f64 = 10.0;
/// N or N·m: past this every value is refused.
pub const FORCE_LIMIT: f64 = 1.0e12;
/// rad/s or m/s.
pub const MOTOR_SPEED_LIMIT: f64 = 1.0e4;
/// Radians or metres.
pub const LIMIT_RANGE: f64 = 1.0e4;
/// Metres, a spring's rest length.
pub const REST_LENGTH_RANGE: std::ops::RangeInclusive<f64> = 0.0..=1.0e4;

/// What a constraint holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConstraintType {
    /// Holds the bodies together as they are (glue).
    #[default]
    Fixed,
    /// Holds a point; the bodies turn freely about it.
    Ball,
    /// Turns about the item's X axis only.
    Hinge,
    /// Slides along the item's X axis only.
    Slider,
    /// A spring from the item (on A) to the spring end (on B).
    Spring,
    /// A breakable bond between two pieces of a shattered object (stage
    /// 8b): bonded bodies move as one until a hit's force at a bond
    /// passes its break force; to the world or a static body it glues.
    Bond,
    /// Each of the item's six axes set on its own (move and turn about X,
    /// Y and Z: physics_constraint_axes.rs), free, locked or limited,
    /// with a motor or a spring.
    Custom,
}

fn on() -> bool {
    true
}

fn is_on(v: &bool) -> bool {
    *v
}

/// The default axes, boxed: they are large next to the other settings.
fn boxed_axes() -> Box<Axes> {
    Box::new(default_axes())
}

impl ConstraintType {
    pub const ALL: [ConstraintType; 7] = [
        ConstraintType::Fixed,
        ConstraintType::Ball,
        ConstraintType::Hinge,
        ConstraintType::Slider,
        ConstraintType::Spring,
        ConstraintType::Bond,
        ConstraintType::Custom,
    ];
    pub fn word(self) -> &'static str {
        match self {
            ConstraintType::Fixed => "fixed",
            ConstraintType::Ball => "ball",
            ConstraintType::Hinge => "hinge",
            ConstraintType::Slider => "slider",
            ConstraintType::Spring => "spring",
            ConstraintType::Bond => "bond",
            ConstraintType::Custom => "custom",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ConstraintType::Fixed => "Fixed (Glue)",
            ConstraintType::Ball => "Ball",
            ConstraintType::Hinge => "Hinge",
            ConstraintType::Slider => "Slider",
            ConstraintType::Spring => "Spring",
            ConstraintType::Bond => "Bond (Breaks on Impact)",
            ConstraintType::Custom => "Custom (Six Axes)",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        let word = word.trim();
        Self::ALL.into_iter().find(|t| {
            t.word().eq_ignore_ascii_case(word)
                || t.label().eq_ignore_ascii_case(word)
                || (*t == ConstraintType::Fixed && word.eq_ignore_ascii_case("glue"))
        })
    }
    /// Whether it has a free axis with limits and a motor.
    pub fn has_free_axis(self) -> bool {
        matches!(self, ConstraintType::Hinge | ConstraintType::Slider)
    }
}

/// The block of a Dynamics Constraint item (`PhysicsData::Constraint`).
/// SI units: metres, radians, newtons, seconds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PhysicsConstraint {
    pub kind: ConstraintType,
    /// The body that moves against B; `None` until picked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_a: Option<u64>,
    /// The body A is held to; `None` is the world.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_b: Option<u64>,
    /// Limits on the free axis (radians for a hinge, metres for a slider).
    pub limited: bool,
    pub lower: f64,
    pub upper: f64,
    /// A velocity motor on the free axis.
    pub motor: bool,
    /// rad/s or m/s.
    pub motor_speed: f64,
    /// N·m or N.
    pub motor_force: f64,
    /// The spring's far end in world space at the start frame (on B).
    pub spring_end: DVec3,
    /// Metres; `None` keeps the distance it starts at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rest_length: Option<f64>,
    pub stiffness: f64,
    pub damping: f64,
    /// Breaks for good past this force (N) or torque (N·m); `None` never.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub break_force: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub break_torque: Option<f64>,
    /// Whether A and B still collide with each other.
    pub collide: bool,
    /// Whether the constraint acts; off, it holds nothing until a key or
    /// a rule turns it on again. Left out of the file while on.
    #[serde(default = "on", skip_serializing_if = "is_on")]
    pub enabled: bool,
    /// The six axes of a Custom constraint; left out of the file while
    /// they are as new.
    #[serde(default = "boxed_axes", skip_serializing_if = "is_default_axes")]
    pub axes: Box<Axes>,
    /// The constraint item whose motion this one follows (scene feature
    /// `constraint_follow`; operandi-physics joint_couple.rs): gears, racks, pulleys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow: Option<u64>,
    /// Its motion per unit of the one it follows. Left out of the file
    /// at its default.
    #[serde(
        default = "default_follow_ratio",
        skip_serializing_if = "is_default_follow_ratio"
    )]
    pub follow_ratio: f64,
}

/// A follower turns the other way at the same rate unless set: two gears
/// of one size.
pub const DEFAULT_FOLLOW_RATIO: f64 = -1.0;
/// The largest ratio either way.
pub const FOLLOW_RATIO_LIMIT: f64 = 1.0e4;

fn default_follow_ratio() -> f64 {
    DEFAULT_FOLLOW_RATIO
}

fn is_default_follow_ratio(v: &f64) -> bool {
    *v == DEFAULT_FOLLOW_RATIO
}

impl Default for PhysicsConstraint {
    fn default() -> Self {
        Self {
            kind: ConstraintType::Fixed,
            body_a: None,
            body_b: None,
            limited: false,
            lower: -std::f64::consts::FRAC_PI_4,
            upper: std::f64::consts::FRAC_PI_4,
            motor: false,
            motor_speed: 1.0,
            motor_force: 1000.0,
            spring_end: DVec3::ZERO,
            rest_length: None,
            stiffness: DEFAULT_SPRING_STIFFNESS,
            damping: DEFAULT_SPRING_DAMPING,
            break_force: None,
            break_torque: None,
            collide: false,
            enabled: true,
            axes: boxed_axes(),
            follow: None,
            follow_ratio: DEFAULT_FOLLOW_RATIO,
        }
    }
}

/// One change to a constraint block.
#[derive(Clone, Debug, PartialEq)]
pub enum ConstraintEdit {
    Kind(ConstraintType),
    BodyA(Option<u64>),
    BodyB(Option<u64>),
    Limited(bool),
    Lower(f64),
    Upper(f64),
    Motor(bool),
    MotorSpeed(f64),
    MotorForce(f64),
    SpringEnd(DVec3),
    RestLength(Option<f64>),
    Stiffness(f64),
    Damping(f64),
    BreakForce(Option<f64>),
    BreakTorque(Option<f64>),
    Collide(bool),
    Enabled(bool),
    /// One axis of a Custom constraint.
    Axis(usize, AxisEdit),
    /// The constraint item it follows, or none.
    Follow(Option<u64>),
    FollowRatio(f64),
}

impl ConstraintEdit {
    pub fn label(&self) -> &'static str {
        match self {
            ConstraintEdit::Kind(_) => "Constraint Type",
            ConstraintEdit::BodyA(_) => "Constraint Body A",
            ConstraintEdit::BodyB(_) => "Constraint Body B",
            ConstraintEdit::Limited(_) => "Constraint Limits",
            ConstraintEdit::Lower(_) => "Lower Limit",
            ConstraintEdit::Upper(_) => "Upper Limit",
            ConstraintEdit::Motor(_) => "Constraint Motor",
            ConstraintEdit::MotorSpeed(_) => "Motor Speed",
            ConstraintEdit::MotorForce(_) => "Motor Strength",
            ConstraintEdit::SpringEnd(_) => "Spring End",
            ConstraintEdit::RestLength(_) => "Rest Length",
            ConstraintEdit::Stiffness(_) => "Spring Stiffness",
            ConstraintEdit::Damping(_) => "Spring Damping",
            ConstraintEdit::BreakForce(_) => "Break Force",
            ConstraintEdit::BreakTorque(_) => "Break Torque",
            ConstraintEdit::Collide(_) => "Collide Connected",
            ConstraintEdit::Enabled(_) => "Constraint Enabled",
            ConstraintEdit::Axis(_, e) => e.label(),
            ConstraintEdit::Follow(_) => "Constraint Follows",
            ConstraintEdit::FollowRatio(_) => "Follow Ratio",
        }
    }

    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        let within = |name: &str, v: f64, limit: f64| {
            if v.is_finite() && v.abs() <= limit {
                Ok(())
            } else {
                Err(format!(
                    "{name} must be finite and at most {limit} either way"
                ))
            }
        };
        let positive = |name: &str, v: f64| {
            if v.is_finite() && (0.0..=FORCE_LIMIT).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be between 0 and {FORCE_LIMIT}"))
            }
        };
        match self {
            ConstraintEdit::Lower(v) | ConstraintEdit::Upper(v) => {
                within("A limit", *v, LIMIT_RANGE)
            }
            ConstraintEdit::MotorSpeed(v) => within("Motor Speed", *v, MOTOR_SPEED_LIMIT),
            ConstraintEdit::MotorForce(v) => positive("Motor Strength", *v),
            ConstraintEdit::Stiffness(v) => positive("Spring Stiffness", *v),
            ConstraintEdit::Damping(v) => positive("Spring Damping", *v),
            ConstraintEdit::SpringEnd(v) if !v.is_finite() => {
                Err("Spring End must be finite".into())
            }
            ConstraintEdit::RestLength(Some(v))
                if !(v.is_finite() && REST_LENGTH_RANGE.contains(v)) =>
            {
                Err(format!(
                    "Rest Length must be between {} and {}",
                    REST_LENGTH_RANGE.start(),
                    REST_LENGTH_RANGE.end()
                ))
            }
            ConstraintEdit::BreakForce(Some(v)) | ConstraintEdit::BreakTorque(Some(v))
                if !(v.is_finite() && *v > 0.0 && *v <= FORCE_LIMIT) =>
            {
                Err(format!(
                    "A break force or torque must be above 0 and at most {FORCE_LIMIT}"
                ))
            }
            ConstraintEdit::Axis(k, _) if *k >= AXIS_COUNT => {
                Err(format!("A constraint has {AXIS_COUNT} axes"))
            }
            ConstraintEdit::Axis(_, e) => e.check(),
            ConstraintEdit::FollowRatio(v) if *v == 0.0 => Err("Follow Ratio can't be 0".into()),
            ConstraintEdit::FollowRatio(v) => within("Follow Ratio", *v, FOLLOW_RATIO_LIMIT),
            _ => Ok(()),
        }
    }

    pub fn apply(&self, c: &mut PhysicsConstraint) {
        match *self {
            ConstraintEdit::Kind(v) => c.kind = v,
            ConstraintEdit::BodyA(v) => c.body_a = v,
            ConstraintEdit::BodyB(v) => c.body_b = v,
            ConstraintEdit::Limited(v) => c.limited = v,
            ConstraintEdit::Lower(v) => c.lower = v,
            ConstraintEdit::Upper(v) => c.upper = v,
            ConstraintEdit::Motor(v) => c.motor = v,
            ConstraintEdit::MotorSpeed(v) => c.motor_speed = v,
            ConstraintEdit::MotorForce(v) => c.motor_force = v,
            ConstraintEdit::SpringEnd(v) => c.spring_end = v,
            ConstraintEdit::RestLength(v) => c.rest_length = v,
            ConstraintEdit::Stiffness(v) => c.stiffness = v,
            ConstraintEdit::Damping(v) => c.damping = v,
            ConstraintEdit::BreakForce(v) => c.break_force = v,
            ConstraintEdit::BreakTorque(v) => c.break_torque = v,
            ConstraintEdit::Collide(v) => c.collide = v,
            ConstraintEdit::Enabled(v) => c.enabled = v,
            ConstraintEdit::Axis(k, e) => {
                if let Some(axis) = c.axes.get_mut(k) {
                    e.apply(axis);
                }
            }
            ConstraintEdit::Follow(v) => c.follow = v,
            ConstraintEdit::FollowRatio(v) => c.follow_ratio = v,
        }
    }
}

impl Item {
    /// A Dynamics Constraint item.
    pub fn is_physics_constraint(&self) -> bool {
        self.locator == Some(LocatorKind::DynamicsConstraint)
    }
    /// Its settings, when it is a Dynamics Constraint.
    pub fn physics_constraint(&self) -> Option<&PhysicsConstraint> {
        if !self.is_physics_constraint() {
            return None;
        }
        match self.common.physics.as_deref() {
            Some(PhysicsData::Constraint(c)) => Some(c),
            _ => None,
        }
    }
}

impl Scene {
    /// The Dynamics Constraint items, in item order.
    pub fn physics_constraints(&self) -> impl Iterator<Item = &Item> {
        self.items
            .iter()
            .filter(|i| i.physics_constraint().is_some())
    }

    /// Adds a constraint of `kind` joining `body_a` to `body_b` (the world
    /// when `None`), placed at `at` in world space with the world's turn
    /// and named after `base`. The selection is left alone.
    pub fn add_physics_constraint(
        &mut self,
        kind: ConstraintType,
        body_a: u64,
        body_b: Option<u64>,
        at: DVec3,
        base: &str,
    ) -> Result<u64> {
        let id = self.add_locator_kind(LocatorKind::DynamicsConstraint, base)?;
        let item = self.item_mut(id).expect("just added");
        item.transform = Transform {
            translation: at,
            ..Transform::default()
        };
        item.common.physics = Some(Box::new(PhysicsData::Constraint(PhysicsConstraint {
            kind,
            body_a: Some(body_a),
            body_b,
            spring_end: at,
            ..PhysicsConstraint::default()
        })));
        Ok(id)
    }
}

/// Whether a constraint in `scene` follows another one
/// (`scene-features/constraint_follow.feature`).
pub(crate) fn has_constraint_follow(scene: &Scene) -> bool {
    (scene.items.iter())
        .filter_map(|i| i.physics_constraint())
        .any(|c| c.follow.is_some())
}
