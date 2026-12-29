//! `item.channel` table for an item's physics body (the Body block of a
//! mesh or locator: rigid, kinematic or collider). Built like the solver's
//! and force's (physics_channels.rs): each set is the Properties row's
//! `PhysicsCommand::EditBody`, so one undo step with the same range
//! checks, and posing applies the same edit with no undo.
//!
//! What a key changes over time: the simulation reads bodies at the
//! solver's start frame, so a keyed body setting takes the value it has
//! there (a keyed mass doesn't change during a run).
//!
//! Left out for now: the collision group and filter (bit masks, not
//! values), and the solver and goal references (item links). Names are
//! Operandi's own and *provisional* (PHYS-Q24), prefixed `body` so they
//! can't clash with a mesh's other channels.
use glam::DVec3;

use super::physics_channels::{boolean, float, index_of, item_id, pick};
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::physics_commands::PhysicsCommand;
use crate::physics_items::{BodyEdit, BodyRole, ColliderChoice, MassMode, PhysicsBody};
use crate::{Command, Scene};

/// The words of each choice, in the order of its `ALL` (checked by a test).
pub(crate) const ROLE_WORDS: &[&str] = &["dynamic", "kinematic", "collider"];
pub(crate) const SHAPE_WORDS: &[&str] = &[
    "auto",
    "box",
    "sphere",
    "capsule",
    "convexHull",
    "mesh",
    "decomposition",
];
pub(crate) const MASS_MODE_WORDS: &[&str] = &["density", "mass"];
/// The mass modes in the order of [`MASS_MODE_WORDS`].
pub(crate) const MASS_MODES: [MassMode; 2] = [MassMode::Density, MassMode::Mass];

/// A body channel: how it reads the body (`|b| ...`) and the edit a value
/// makes (`|v| ...`, the same edit as the Properties row).
macro_rules! body {
    ($name:literal, $ty:expr, |$b:ident| $get:expr, |$v:ident| $edit:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_body,
            get: |scene, target| body(scene, target).map(|$b| $get),
            set: |_scene, target, $v| body_command(target, $edit?),
        }
    };
}

/// One axis of a start velocity or spin: `$field` read, `$edit` made.
macro_rules! axis {
    ($name:literal, $field:ident, $edit:path, $k:literal) => {
        Channel {
            name: $name,
            ty: ChannelType::Float,
            applies: is_body,
            get: |scene, target| body(scene, target).map(|b| ChannelValue::Float(b.$field[$k])),
            set: |scene, target, v| {
                let mut value: DVec3 = body(scene, target).ok_or(NOT_A_BODY)?.$field;
                value[$k] = float(v)?;
                body_command(target, $edit(value))
            },
        }
    };
}

/// The body's channels, in panel order.
pub(crate) static BODY: &[Channel] = &[
    body!(
        "bodyType",
        ChannelType::Enum(ROLE_WORDS),
        |b| ChannelValue::Enum(index_of(&BodyRole::ALL, b.role)),
        |v| pick(&BodyRole::ALL, v).map(BodyEdit::Role)
    ),
    body!(
        "bodyShape",
        ChannelType::Enum(SHAPE_WORDS),
        |b| ChannelValue::Enum(index_of(&ColliderChoice::ALL, b.shape)),
        |v| pick(&ColliderChoice::ALL, v).map(BodyEdit::Shape)
    ),
    body!(
        "bodyMassMode",
        ChannelType::Enum(MASS_MODE_WORDS),
        |b| ChannelValue::Enum(index_of(&MASS_MODES, b.mass_mode)),
        |v| pick(&MASS_MODES, v).map(BodyEdit::MassMode)
    ),
    body!(
        "bodyDensity",
        ChannelType::Float,
        |b| ChannelValue::Float(b.density),
        |v| float(v).map(BodyEdit::Density)
    ),
    body!(
        "bodyMass",
        ChannelType::Float,
        |b| ChannelValue::Float(b.mass),
        |v| float(v).map(BodyEdit::Mass)
    ),
    body!(
        "bodyFriction",
        ChannelType::Float,
        |b| ChannelValue::Float(b.friction),
        |v| float(v).map(BodyEdit::Friction)
    ),
    body!(
        "bodyBounce",
        ChannelType::Percent,
        |b| ChannelValue::Float(b.restitution),
        |v| float(v).map(BodyEdit::Restitution)
    ),
    body!(
        "bodyMargin",
        ChannelType::Distance,
        |b| ChannelValue::Float(b.margin),
        |v| float(v).map(BodyEdit::Margin)
    ),
    body!(
        "bodySize",
        ChannelType::Distance,
        |b| ChannelValue::Float(b.size),
        |v| float(v).map(BodyEdit::Size)
    ),
    axis!("bodyVelocityX", velocity, BodyEdit::Velocity, 0),
    axis!("bodyVelocityY", velocity, BodyEdit::Velocity, 1),
    axis!("bodyVelocityZ", velocity, BodyEdit::Velocity, 2),
    axis!("bodySpinX", spin, BodyEdit::Spin, 0),
    axis!("bodySpinY", spin, BodyEdit::Spin, 1),
    axis!("bodySpinZ", spin, BodyEdit::Spin, 2),
    body!(
        "bodyMaySleep",
        ChannelType::Bool,
        |b| ChannelValue::Bool(b.may_sleep),
        |v| boolean(v).map(BodyEdit::MaySleep)
    ),
    body!(
        "bodyStartAsleep",
        ChannelType::Bool,
        |b| ChannelValue::Bool(b.start_asleep),
        |v| boolean(v).map(BodyEdit::StartAsleep)
    ),
    body!(
        "bodyReshape",
        ChannelType::Bool,
        |b| ChannelValue::Bool(b.reshape),
        |v| boolean(v).map(BodyEdit::Reshape)
    ),
    body!(
        "bodyGoalStrength",
        ChannelType::Float,
        |b| ChannelValue::Float(b.goal_stiffness),
        |v| float(v).map(BodyEdit::GoalStiffness)
    ),
    body!(
        "bodyGoalDamping",
        ChannelType::Float,
        |b| ChannelValue::Float(b.goal_damping),
        |v| float(v).map(BodyEdit::GoalDamping)
    ),
    body!(
        "bodyGoalTurns",
        ChannelType::Bool,
        |b| ChannelValue::Bool(b.goal_turn),
        |v| boolean(v).map(BodyEdit::GoalTurn)
    ),
    body!(
        "bodyLinearDamping",
        ChannelType::Float,
        |b| ChannelValue::Float(b.linear_damping),
        |v| float(v).map(BodyEdit::LinearDamping)
    ),
    body!(
        "bodyAngularDamping",
        ChannelType::Float,
        |b| ChannelValue::Float(b.angular_damping),
        |v| float(v).map(BodyEdit::AngularDamping)
    ),
    body!(
        "bodyGravityScale",
        ChannelType::Float,
        |b| ChannelValue::Float(b.gravity_scale),
        |v| float(v).map(BodyEdit::GravityScale)
    ),
];

/// Applies a body edit straight to `items` with no undo step (posing
/// keys); refuses what the undoable edit refuses.
pub(crate) fn pose(scene: &mut Scene, items: &[u64], edit: &BodyEdit) -> Result<()> {
    edit.check()?;
    for &id in items {
        let body = scene
            .item_mut(id)
            .and_then(|i| i.physics_body_mut())
            .ok_or(NOT_A_BODY)?;
        edit.apply(body);
    }
    Ok(())
}

const NOT_A_BODY: &str = "Has no physics body";

fn body(scene: &Scene, target: Target) -> Option<&PhysicsBody> {
    scene.item(item_id(target)?)?.physics_body()
}

fn is_body(scene: &Scene, target: Target) -> bool {
    body(scene, target).is_some()
}

fn body_command(target: Target, edit: BodyEdit) -> Result<Command> {
    let item = item_id(target).ok_or(NOT_A_BODY)?;
    Ok(Command::Physics(PhysicsCommand::EditBody {
        items: vec![item],
        edit,
    }))
}
