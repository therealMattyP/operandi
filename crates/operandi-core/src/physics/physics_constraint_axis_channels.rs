//! `item.channel` table for the six axes of a Custom Dynamics Constraint
//! (physics_constraint_axes.rs): `constraint<Axis><Field>`, such as
//! `constraintTurnXMode` or `constraintMoveYStiffness`. Each set is the
//! Properties row's `ConstraintEdit::Axis`, one undo step with the same
//! range checks, like the rest of the constraint's channels
//! (physics_constraint_channels.rs). Names are Operandi's own and
//! *provisional* (PHYS-Q57).
use super::physics_channels::{float, index_of, item_id, pick};
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::physics_commands::PhysicsCommand;
use crate::physics_constraint_axes::{AxisDrive, AxisEdit, AxisMode, AxisSettings};
use crate::physics_constraint_commands::ConstraintCommand;
use crate::physics_constraints::ConstraintEdit;
use crate::{Command, Scene};

/// One channel of axis `$k`: `$get` reads the axis, `$edit` makes the edit
/// from the value.
macro_rules! axis_channel {
    ($k:literal, $name:expr, $ty:expr, |$a:ident| $get:expr, |$v:ident| $edit:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_constraint,
            get: |scene, target| axis(scene, target, $k).map(|$a| $get),
            set: |_scene, target, $v| axis_command(target, $k, $edit?),
        }
    };
}

/// The nine channels of axis `$k` named `constraint$axis...`; `$unit` is
/// the type of its positions (Distance for moves, Angle for turns).
macro_rules! axis_channels {
    ($k:literal, $axis:literal, $unit:expr) => {
        [
            axis_channel!(
                $k,
                concat!("constraint", $axis, "Mode"),
                ChannelType::Enum(&AxisMode::WORDS),
                |a| ChannelValue::Enum(index_of(&AxisMode::ALL, a.mode)),
                |v| pick(&AxisMode::ALL, v).map(AxisEdit::Mode)
            ),
            axis_channel!(
                $k,
                concat!("constraint", $axis, "Lower"),
                $unit,
                |a| ChannelValue::Float(a.lower),
                |v| float(v).map(AxisEdit::Lower)
            ),
            axis_channel!(
                $k,
                concat!("constraint", $axis, "Upper"),
                $unit,
                |a| ChannelValue::Float(a.upper),
                |v| float(v).map(AxisEdit::Upper)
            ),
            axis_channel!(
                $k,
                concat!("constraint", $axis, "Drive"),
                ChannelType::Enum(&AxisDrive::WORDS),
                |a| ChannelValue::Enum(index_of(&AxisDrive::ALL, a.drive)),
                |v| pick(&AxisDrive::ALL, v).map(AxisEdit::Drive)
            ),
            axis_channel!(
                $k,
                concat!("constraint", $axis, "Velocity"),
                ChannelType::Float,
                |a| ChannelValue::Float(a.velocity),
                |v| float(v).map(AxisEdit::Velocity)
            ),
            axis_channel!(
                $k,
                concat!("constraint", $axis, "MaxForce"),
                ChannelType::Float,
                |a| ChannelValue::Float(a.max_force),
                |v| float(v).map(AxisEdit::MaxForce)
            ),
            axis_channel!(
                $k,
                concat!("constraint", $axis, "Target"),
                $unit,
                |a| ChannelValue::Float(a.target),
                |v| float(v).map(AxisEdit::Target)
            ),
            axis_channel!(
                $k,
                concat!("constraint", $axis, "Stiffness"),
                ChannelType::Float,
                |a| ChannelValue::Float(a.stiffness),
                |v| float(v).map(AxisEdit::Stiffness)
            ),
            axis_channel!(
                $k,
                concat!("constraint", $axis, "Damping"),
                ChannelType::Float,
                |a| ChannelValue::Float(a.damping),
                |v| float(v).map(AxisEdit::Damping)
            ),
        ]
    };
}

/// Channels per axis.
const PER_AXIS: usize = 9;

pub(crate) static MOVE_X: [Channel; PER_AXIS] = axis_channels!(0, "MoveX", ChannelType::Distance);
pub(crate) static MOVE_Y: [Channel; PER_AXIS] = axis_channels!(1, "MoveY", ChannelType::Distance);
pub(crate) static MOVE_Z: [Channel; PER_AXIS] = axis_channels!(2, "MoveZ", ChannelType::Distance);
pub(crate) static TURN_X: [Channel; PER_AXIS] = axis_channels!(3, "TurnX", ChannelType::Angle);
pub(crate) static TURN_Y: [Channel; PER_AXIS] = axis_channels!(4, "TurnY", ChannelType::Angle);
pub(crate) static TURN_Z: [Channel; PER_AXIS] = axis_channels!(5, "TurnZ", ChannelType::Angle);

const NOT_A_CONSTRAINT: &str = "Not a Dynamics Constraint";

fn axis(scene: &Scene, target: Target, k: usize) -> Option<&AxisSettings> {
    let c = scene.item(item_id(target)?)?.physics_constraint()?;
    c.axes.get(k)
}

fn is_constraint(scene: &Scene, target: Target) -> bool {
    axis(scene, target, 0).is_some()
}

fn axis_command(target: Target, k: usize, edit: AxisEdit) -> Result<Command> {
    let item = item_id(target).ok_or(NOT_A_CONSTRAINT)?;
    Ok(Command::Physics(PhysicsCommand::Constraint(
        ConstraintCommand::Edit {
            items: vec![item],
            edit: ConstraintEdit::Axis(k, edit),
        },
    )))
}
