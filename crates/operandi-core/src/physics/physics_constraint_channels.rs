//! `item.channel` table for a Dynamics Constraint. Built like the
//! solver's (physics_channels.rs): each set is the Properties row's
//! `ConstraintCommand::Edit`, one undo step with the same range checks;
//! posing applies the same edit with no undo. Keyed values are read at
//! the solver's start frame.
//!
//! Left out: bodies A and B (item references), and Rest Length, Break
//! Force and Break Torque (each can be "none", which a number can't say).
//! Names are Operandi's own and *provisional* (PHYS-Q24), prefixed
//! `constraint`.
use super::physics_channels::{boolean, float, index_of, item_id, pick};
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::physics_commands::PhysicsCommand;
use crate::physics_constraint_commands::ConstraintCommand;
use crate::physics_constraints::{ConstraintEdit, ConstraintType, PhysicsConstraint};
use crate::physics_items::PhysicsData;
use crate::{Command, Scene};

/// The type words, in the order of `ConstraintType::ALL` (checked by a test).
pub(crate) const TYPE_WORDS: &[&str] = &[
    "fixed", "ball", "hinge", "slider", "spring", "bond", "custom",
];

/// A constraint channel: how it reads the constraint (`|x| ...`) and the
/// edit a value makes (`|v| ...`, the same edit as the Properties row).
macro_rules! constraint {
    ($name:literal, $ty:expr, |$x:ident| $get:expr, |$v:ident| $edit:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_constraint,
            get: |scene, target| constraint(scene, target).map(|$x| $get),
            set: |_scene, target, $v| constraint_command(target, $edit?),
        }
    };
}

/// One axis of a vector setting: `$field` read, `$edit` made with the
/// other two axes kept.
macro_rules! constraint_axis {
    ($name:literal, $field:ident, $edit:path, $k:literal, $ty:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_constraint,
            get: |scene, target| {
                constraint(scene, target).map(|x| ChannelValue::Float(x.$field[$k]))
            },
            set: |scene, target, v| {
                let mut value = constraint(scene, target).ok_or(NOT_A_CONSTRAINT)?.$field;
                value[$k] = float(v)?;
                constraint_command(target, $edit(value))
            },
        }
    };
}

/// The constraint's channels, in panel order.
pub(crate) static CONSTRAINT: &[Channel] = &[
    constraint!(
        "constraintType",
        ChannelType::Enum(TYPE_WORDS),
        |x| ChannelValue::Enum(index_of(&ConstraintType::ALL, x.kind)),
        |v| pick(&ConstraintType::ALL, v).map(ConstraintEdit::Kind)
    ),
    constraint!(
        "constraintLimited",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.limited),
        |v| boolean(v).map(ConstraintEdit::Limited)
    ),
    constraint!(
        "constraintLower",
        ChannelType::Float,
        |x| ChannelValue::Float(x.lower),
        |v| float(v).map(ConstraintEdit::Lower)
    ),
    constraint!(
        "constraintUpper",
        ChannelType::Float,
        |x| ChannelValue::Float(x.upper),
        |v| float(v).map(ConstraintEdit::Upper)
    ),
    constraint!(
        "constraintMotor",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.motor),
        |v| boolean(v).map(ConstraintEdit::Motor)
    ),
    constraint!(
        "constraintMotorSpeed",
        ChannelType::Float,
        |x| ChannelValue::Float(x.motor_speed),
        |v| float(v).map(ConstraintEdit::MotorSpeed)
    ),
    constraint!(
        "constraintMotorForce",
        ChannelType::Float,
        |x| ChannelValue::Float(x.motor_force),
        |v| float(v).map(ConstraintEdit::MotorForce)
    ),
    constraint_axis!(
        "constraintSpringEndX",
        spring_end,
        ConstraintEdit::SpringEnd,
        0,
        ChannelType::Distance
    ),
    constraint_axis!(
        "constraintSpringEndY",
        spring_end,
        ConstraintEdit::SpringEnd,
        1,
        ChannelType::Distance
    ),
    constraint_axis!(
        "constraintSpringEndZ",
        spring_end,
        ConstraintEdit::SpringEnd,
        2,
        ChannelType::Distance
    ),
    constraint!(
        "constraintStiffness",
        ChannelType::Float,
        |x| ChannelValue::Float(x.stiffness),
        |v| float(v).map(ConstraintEdit::Stiffness)
    ),
    constraint!(
        "constraintDamping",
        ChannelType::Float,
        |x| ChannelValue::Float(x.damping),
        |v| float(v).map(ConstraintEdit::Damping)
    ),
    constraint!(
        "constraintCollide",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.collide),
        |v| boolean(v).map(ConstraintEdit::Collide)
    ),
    constraint!(
        "constraintEnabled",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.enabled),
        |v| boolean(v).map(ConstraintEdit::Enabled)
    ),
    constraint!(
        "constraintFollowRatio",
        ChannelType::Float,
        |x| ChannelValue::Float(x.follow_ratio),
        |v| float(v).map(ConstraintEdit::FollowRatio)
    ),
];

/// Applies a constraint edit straight to `items` with no undo step
/// (posing keys); refuses what the undoable edit refuses.
pub(crate) fn pose(scene: &mut Scene, items: &[u64], edit: &ConstraintEdit) -> Result<()> {
    for &id in items {
        let x = constraint_mut(scene, id).ok_or(NOT_A_CONSTRAINT)?;
        edit.check()?;
        edit.apply(x);
    }
    Ok(())
}

const NOT_A_CONSTRAINT: &str = "Not a Dynamics Constraint";

fn constraint(scene: &Scene, target: Target) -> Option<&PhysicsConstraint> {
    scene.item(item_id(target)?)?.physics_constraint()
}

fn is_constraint(scene: &Scene, target: Target) -> bool {
    constraint(scene, target).is_some()
}

fn constraint_command(target: Target, edit: ConstraintEdit) -> Result<Command> {
    let item = item_id(target).ok_or(NOT_A_CONSTRAINT)?;
    Ok(Command::Physics(PhysicsCommand::Constraint(
        ConstraintCommand::Edit {
            items: vec![item],
            edit,
        },
    )))
}

/// The constraint block of item `id`, to change it.
fn constraint_mut(scene: &mut Scene, id: u64) -> Option<&mut PhysicsConstraint> {
    let item = scene.item_mut(id)?;
    if !item.is_physics_constraint() {
        return None;
    }
    match item.common.physics.as_deref_mut() {
        Some(PhysicsData::Constraint(c)) => Some(c),
        _ => None,
    }
}
