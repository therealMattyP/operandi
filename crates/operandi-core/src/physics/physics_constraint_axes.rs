//! The six axes of a Custom constraint (physics building block 2, core
//! side): move X, Y, Z and turn X, Y, Z of the constraint item, each
//! Free, Locked or Limited, with no drive, a Motor or a Spring. Scene data
//! only; the solver side is `operandi_physics::joint_axes`.
//!
//! Units are SI like the rest of the constraint: metres and radians,
//! N or N·m. Every name, label and default is Operandi's own and
//! *provisional* (PHYS-Q57).
use serde::{Deserialize, Serialize};

use super::physics_constraints::{FORCE_LIMIT, LIMIT_RANGE, MOTOR_SPEED_LIMIT};
use crate::Result;

/// The axes in order: move X, Y, Z, turn X, Y, Z.
pub const AXIS_COUNT: usize = 6;
/// The command and channel names of the axes.
pub const AXIS_WORDS: [&str; AXIS_COUNT] = ["moveX", "moveY", "moveZ", "turnX", "turnY", "turnZ"];
/// Their Properties labels.
pub const AXIS_LABELS: [&str; AXIS_COUNT] =
    ["Move X", "Move Y", "Move Z", "Turn X", "Turn Y", "Turn Z"];
/// A new limited move goes this far each way, metres.
pub const DEFAULT_MOVE_LIMIT: f64 = 0.1;
/// A new limited turn goes this far each way, radians (45°).
pub const DEFAULT_TURN_LIMIT: f64 = std::f64::consts::FRAC_PI_4;

/// How an axis is held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AxisMode {
    Free,
    #[default]
    Locked,
    Limited,
}

impl AxisMode {
    pub const ALL: [AxisMode; 3] = [AxisMode::Free, AxisMode::Locked, AxisMode::Limited];
    pub const WORDS: [&'static str; 3] = ["free", "locked", "limited"];
    pub fn label(self) -> &'static str {
        match self {
            AxisMode::Free => "Free",
            AxisMode::Locked => "Locked",
            AxisMode::Limited => "Limited",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        let word = word.trim();
        (Self::ALL.into_iter().zip(Self::WORDS))
            .find(|(m, w)| w.eq_ignore_ascii_case(word) || m.label().eq_ignore_ascii_case(word))
            .map(|(m, _)| m)
    }
}

/// What drives an axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AxisDrive {
    #[default]
    None,
    /// Drives it at a speed with at most a force.
    Motor,
    /// Pulls it towards a target.
    Spring,
}

impl AxisDrive {
    pub const ALL: [AxisDrive; 3] = [AxisDrive::None, AxisDrive::Motor, AxisDrive::Spring];
    pub const WORDS: [&'static str; 3] = ["none", "motor", "spring"];
    pub fn label(self) -> &'static str {
        match self {
            AxisDrive::None => "None",
            AxisDrive::Motor => "Motor",
            AxisDrive::Spring => "Spring",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        let word = word.trim();
        (Self::ALL.into_iter().zip(Self::WORDS))
            .find(|(d, w)| w.eq_ignore_ascii_case(word) || d.label().eq_ignore_ascii_case(word))
            .map(|(d, _)| d)
    }
}

/// One axis of a Custom constraint.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AxisSettings {
    pub mode: AxisMode,
    /// Metres or radians from where it starts (Limited).
    pub lower: f64,
    pub upper: f64,
    pub drive: AxisDrive,
    /// m/s or rad/s (Motor).
    pub velocity: f64,
    /// N or N·m (Motor).
    pub max_force: f64,
    /// Metres or radians from where it starts (Spring).
    pub target: f64,
    /// N/m or N·m/rad (Spring).
    pub stiffness: f64,
    /// N·s/m or N·m·s/rad (Spring).
    pub damping: f64,
}

impl Default for AxisSettings {
    fn default() -> Self {
        AxisSettings::for_axis(0)
    }
}

impl AxisSettings {
    /// A new axis `k`: locked, with limits and drive values ready for
    /// when it is freed.
    pub fn for_axis(k: usize) -> AxisSettings {
        let limit = if k < 3 {
            DEFAULT_MOVE_LIMIT
        } else {
            DEFAULT_TURN_LIMIT
        };
        AxisSettings {
            mode: AxisMode::Locked,
            lower: -limit,
            upper: limit,
            drive: AxisDrive::None,
            velocity: 1.0,
            max_force: 1000.0,
            target: 0.0,
            stiffness: 1000.0,
            damping: 10.0,
        }
    }
}

/// All six axes.
pub type Axes = [AxisSettings; AXIS_COUNT];

/// Six new axes, all locked.
pub fn default_axes() -> Axes {
    std::array::from_fn(AxisSettings::for_axis)
}

/// Whether the axes are as a new constraint has them (left out of the
/// file then).
pub fn is_default_axes(axes: &Axes) -> bool {
    *axes == default_axes()
}

/// The axis named `word` (moveX ... turnZ).
pub fn axis_index(word: &str) -> Option<usize> {
    AXIS_WORDS
        .iter()
        .position(|w| w.eq_ignore_ascii_case(word.trim()))
}

/// One change to one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AxisEdit {
    Mode(AxisMode),
    Lower(f64),
    Upper(f64),
    Drive(AxisDrive),
    Velocity(f64),
    MaxForce(f64),
    Target(f64),
    Stiffness(f64),
    Damping(f64),
}

impl AxisEdit {
    /// The field words of `operandi.physics.constraint.set attr:<axis>.<field>`.
    pub const FIELDS: [&'static str; 9] = [
        "mode",
        "lower",
        "upper",
        "drive",
        "velocity",
        "maxForce",
        "target",
        "stiffness",
        "damping",
    ];

    pub fn label(&self) -> &'static str {
        match self {
            AxisEdit::Mode(_) => "Axis Mode",
            AxisEdit::Lower(_) => "Axis Lower Limit",
            AxisEdit::Upper(_) => "Axis Upper Limit",
            AxisEdit::Drive(_) => "Axis Drive",
            AxisEdit::Velocity(_) => "Axis Motor Speed",
            AxisEdit::MaxForce(_) => "Axis Motor Strength",
            AxisEdit::Target(_) => "Axis Spring Target",
            AxisEdit::Stiffness(_) => "Axis Spring Stiffness",
            AxisEdit::Damping(_) => "Axis Spring Damping",
        }
    }

    /// The edit `field` with `value` makes: `word` reads a word, `number`
    /// a number.
    pub fn parse(
        field: &str,
        word: impl FnOnce() -> Result<String>,
        number: impl FnOnce() -> Result<f64>,
    ) -> Result<AxisEdit> {
        Ok(match field {
            "mode" => AxisEdit::Mode(
                AxisMode::from_word(&word()?).ok_or("mode is free, locked or limited")?,
            ),
            "drive" => AxisEdit::Drive(
                AxisDrive::from_word(&word()?).ok_or("drive is none, motor or spring")?,
            ),
            "lower" => AxisEdit::Lower(number()?),
            "upper" => AxisEdit::Upper(number()?),
            "velocity" => AxisEdit::Velocity(number()?),
            "maxForce" => AxisEdit::MaxForce(number()?),
            "target" => AxisEdit::Target(number()?),
            "stiffness" => AxisEdit::Stiffness(number()?),
            "damping" => AxisEdit::Damping(number()?),
            other => {
                return Err(format!(
                    "Unknown axis setting {other}: use one of {}",
                    Self::FIELDS.join(", ")
                ));
            }
        })
    }

    /// Refuses a value out of range.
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
        match *self {
            AxisEdit::Lower(v) | AxisEdit::Upper(v) | AxisEdit::Target(v) => {
                within(self.label(), v, LIMIT_RANGE)
            }
            AxisEdit::Velocity(v) => within(self.label(), v, MOTOR_SPEED_LIMIT),
            AxisEdit::MaxForce(v) | AxisEdit::Stiffness(v) | AxisEdit::Damping(v) => {
                positive(self.label(), v)
            }
            AxisEdit::Mode(_) | AxisEdit::Drive(_) => Ok(()),
        }
    }

    pub fn apply(&self, a: &mut AxisSettings) {
        match *self {
            AxisEdit::Mode(v) => a.mode = v,
            AxisEdit::Lower(v) => a.lower = v,
            AxisEdit::Upper(v) => a.upper = v,
            AxisEdit::Drive(v) => a.drive = v,
            AxisEdit::Velocity(v) => a.velocity = v,
            AxisEdit::MaxForce(v) => a.max_force = v,
            AxisEdit::Target(v) => a.target = v,
            AxisEdit::Stiffness(v) => a.stiffness = v,
            AxisEdit::Damping(v) => a.damping = v,
        }
    }
}

/// The first axis whose limits are the wrong way round, if any.
pub fn flipped_limits(axes: &Axes) -> Option<usize> {
    (axes.iter()).position(|a| a.mode == AxisMode::Limited && a.lower > a.upper)
}

/// The axes as the solver takes them.
#[cfg(feature = "physics")]
pub fn solver_axes(axes: &Axes) -> operandi_physics::JointAxes {
    use operandi_physics as op;
    axes.map(|a| op::JointAxis {
        mode: match a.mode {
            AxisMode::Free => op::AxisMode::Free,
            AxisMode::Locked => op::AxisMode::Locked,
            AxisMode::Limited => op::AxisMode::Limited {
                lower: a.lower as f32,
                upper: a.upper as f32,
            },
        },
        drive: match a.drive {
            AxisDrive::None => None,
            AxisDrive::Motor => Some(op::AxisDrive::Motor {
                velocity: a.velocity as f32,
                max_force: a.max_force as f32,
            }),
            AxisDrive::Spring => Some(op::AxisDrive::Spring {
                target: a.target as f32,
                stiffness: a.stiffness as f32,
                damping: a.damping as f32,
            }),
        },
    })
}
