//! The six axes of a custom joint ([`ConstraintKind::Custom`]): moving
//! along and turning about the joint frame's X, Y and Z. Each axis is
//! free, locked or limited, and may have a drive: a velocity motor or a
//! spring towards a target. Hinges, sliders, wheel suspensions, door
//! closers and cylinders are all settings of this one joint.
//!
//! Moves and turns measure body A against body B (or the world), like the
//! hinge and the slider. When more than one turn is free or limited, each
//! turn is measured on its own about its frame axis (the twist parts of
//! the relative turn, as Rapier does), which is exact for one axis and an
//! approximation for large turns about several. Every name here is
//! Operandi's own and *provisional* (PHYS-Q57).
//!
//! [`ConstraintKind::Custom`]: crate::constraint::ConstraintKind::Custom

use serde::{Deserialize, Serialize};

/// The axes in their fixed order: move X, Y, Z, then turn X, Y, Z.
pub const AXIS_COUNT: usize = 6;
/// The first turning axis.
pub const FIRST_TURN: usize = 3;

/// How an axis is held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "mode")]
pub enum AxisMode {
    /// Moves or turns freely.
    Free,
    /// Held where it started.
    #[default]
    Locked,
    /// Free between `lower` and `upper` (metres or radians, 0 where it
    /// started).
    Limited { lower: f32, upper: f32 },
}

/// What drives an axis that isn't locked.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "drive")]
pub enum AxisDrive {
    /// Drives the axis at `velocity` (m/s or rad/s) with at most
    /// `max_force` (N or N·m).
    Motor { velocity: f32, max_force: f32 },
    /// Pulls the axis towards `target` (metres or radians from where it
    /// started) with `stiffness` (N/m or N·m/rad) and `damping` (N·s/m or
    /// N·m·s/rad).
    Spring {
        target: f32,
        stiffness: f32,
        damping: f32,
    },
}

/// One axis of a custom joint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct JointAxis {
    #[serde(flatten)]
    pub mode: AxisMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive: Option<AxisDrive>,
}

impl JointAxis {
    pub const LOCKED: JointAxis = JointAxis {
        mode: AxisMode::Locked,
        drive: None,
    };
    pub const FREE: JointAxis = JointAxis {
        mode: AxisMode::Free,
        drive: None,
    };

    /// The axis's limits, when it has them.
    pub fn limits(&self) -> Option<[f32; 2]> {
        match self.mode {
            AxisMode::Limited { lower, upper } => Some([lower, upper]),
            _ => None,
        }
    }

    pub fn is_locked(&self) -> bool {
        self.mode == AxisMode::Locked
    }

    /// The drive that acts: a locked axis has none.
    pub fn acting_drive(&self) -> Option<AxisDrive> {
        if self.is_locked() { None } else { self.drive }
    }

    /// Whether every number is usable; says what is wrong otherwise.
    pub fn problem(&self) -> Option<&'static str> {
        let finite = |v: &[f32]| v.iter().all(|v| v.is_finite());
        if let AxisMode::Limited { lower, upper } = self.mode
            && !(finite(&[lower, upper]) && lower <= upper)
        {
            return Some("has its lower limit above its upper");
        }
        match self.drive {
            Some(AxisDrive::Motor {
                velocity,
                max_force,
            }) if !(finite(&[velocity, max_force]) && max_force >= 0.0) => Some("has a bad motor"),
            Some(AxisDrive::Spring {
                target,
                stiffness,
                damping,
            }) if !(finite(&[target, stiffness, damping])
                && stiffness >= 0.0
                && damping >= 0.0) =>
            {
                Some("has a bad spring")
            }
            _ => None,
        }
    }
}

/// The six axes, move X, Y, Z then turn X, Y, Z.
pub type JointAxes = [JointAxis; AXIS_COUNT];

/// Whether all six axes are locked: such a joint holds like a fixed one.
pub fn all_locked(axes: &JointAxes) -> bool {
    axes.iter().all(JointAxis::is_locked)
}
