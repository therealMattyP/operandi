//! `item.channel` table for a cloth (the Cloth block of a mesh). Built
//! like the solver's (physics_channels.rs): each set is the Properties
//! row's `ClothCommand::Edit`, one undo step with the same range checks;
//! posing applies the same edit with no undo. Keyed values are read at
//! the solver's start frame.
//!
//! Left out: the solver link (an item reference) and the simulation values
//! (named by the user). Names are Operandi's own and *provisional*
//! (PHYS-Q24), prefixed `cloth`.
use super::physics_channels::{boolean, float, index_of, item_id, pick, whole};
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::physics_cloth::{ClothEdit, ClothMethod, ClothSettings};
use crate::physics_cloth_commands::ClothCommand;
use crate::physics_cloth_solid::SolidEdit;
use crate::physics_commands::PhysicsCommand;
use crate::physics_strands::StrandEdit;
use crate::{Command, Scene};

/// The method words, in the order of `ClothMethod::ALL` (checked by a test).
pub(crate) const METHOD_WORDS: &[&str] = &["xpbd", "vbd"];

/// A cloth channel: how it reads the cloth (`|x| ...`) and the edit a value
/// makes (`|v| ...`, the same edit as the Properties row).
macro_rules! cloth {
    ($name:literal, $ty:expr, |$x:ident| $get:expr, |$v:ident| $edit:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_cloth,
            get: |scene, target| cloth(scene, target).map(|$x| $get),
            set: |_scene, target, $v| cloth_command(target, $edit?),
        }
    };
}

/// One axis of the cloth's Start Velocity.
macro_rules! cloth_axis {
    ($name:literal, $k:literal) => {
        Channel {
            name: $name,
            ty: ChannelType::Float,
            applies: is_cloth,
            get: |scene, target| cloth(scene, target).map(|x| ChannelValue::Float(x.velocity[$k])),
            set: |scene, target, v| {
                let mut value = cloth(scene, target).ok_or(NOT_A_CLOTH)?.velocity;
                value[$k] = float(v)?;
                cloth_command(target, ClothEdit::Velocity(value))
            },
        }
    };
}

/// The cloth's channels, in panel order.
pub(crate) static CLOTH: &[Channel] = &[
    cloth!(
        "clothEnable",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.enabled),
        |v| boolean(v).map(ClothEdit::Enabled)
    ),
    cloth!(
        "clothMethod",
        ChannelType::Enum(METHOD_WORDS),
        |x| ChannelValue::Enum(index_of(&ClothMethod::ALL, x.method)),
        |v| pick(&ClothMethod::ALL, v).map(ClothEdit::Method)
    ),
    cloth!(
        "clothMassPerArea",
        ChannelType::Float,
        |x| ChannelValue::Float(x.mass_per_area),
        |v| float(v).map(ClothEdit::MassPerArea)
    ),
    cloth!(
        "clothMassPerLength",
        ChannelType::Float,
        |x| ChannelValue::Float(x.mass_per_length),
        |v| float(v).map(ClothEdit::MassPerLength)
    ),
    cloth!(
        "clothStretch",
        ChannelType::Float,
        |x| ChannelValue::Float(x.stretch),
        |v| float(v).map(ClothEdit::Stretch)
    ),
    cloth!(
        "clothBend",
        ChannelType::Float,
        |x| ChannelValue::Float(x.bend),
        |v| float(v).map(ClothEdit::Bend)
    ),
    cloth!(
        "clothStrainLimit",
        ChannelType::Float,
        |x| ChannelValue::Float(x.strain_limit),
        |v| float(v).map(ClothEdit::StrainLimit)
    ),
    cloth!(
        "clothTethers",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.tethers),
        |v| boolean(v).map(ClothEdit::Tethers)
    ),
    cloth!(
        "clothPressure",
        ChannelType::Float,
        |x| ChannelValue::Float(x.pressure),
        |v| float(v).map(ClothEdit::Pressure)
    ),
    cloth!(
        "clothKeepShape",
        ChannelType::Percent,
        |x| ChannelValue::Float(x.shape),
        |v| float(v).map(ClothEdit::Shape)
    ),
    cloth!(
        "clothDrag",
        ChannelType::Float,
        |x| ChannelValue::Float(x.drag),
        |v| float(v).map(ClothEdit::Drag)
    ),
    cloth!(
        "clothDragAlong",
        ChannelType::Float,
        |x| ChannelValue::Float(x.drag_along),
        |v| float(v).map(ClothEdit::DragAlong)
    ),
    cloth!(
        "clothDamping",
        ChannelType::Float,
        |x| ChannelValue::Float(x.damping),
        |v| float(v).map(ClothEdit::Damping)
    ),
    cloth!(
        "clothGravityScale",
        ChannelType::Float,
        |x| ChannelValue::Float(x.gravity_scale),
        |v| float(v).map(ClothEdit::GravityScale)
    ),
    cloth_axis!("clothVelocityX", 0),
    cloth_axis!("clothVelocityY", 1),
    cloth_axis!("clothVelocityZ", 2),
    cloth!(
        "clothCollide",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.collide),
        |v| boolean(v).map(ClothEdit::Collide)
    ),
    cloth!(
        "clothThickness",
        ChannelType::Distance,
        |x| ChannelValue::Float(x.thickness),
        |v| float(v).map(ClothEdit::Thickness)
    ),
    cloth!(
        "clothFriction",
        ChannelType::Float,
        |x| ChannelValue::Float(x.friction),
        |v| float(v).map(ClothEdit::Friction)
    ),
    cloth!(
        "clothSelfCollide",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.self_collide),
        |v| boolean(v).map(ClothEdit::SelfCollide)
    ),
    cloth!(
        "clothPushBodies",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.push_bodies),
        |v| boolean(v).map(ClothEdit::PushBodies)
    ),
    cloth!(
        "clothMeetCloths",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.meet_cloths),
        |v| boolean(v).map(ClothEdit::MeetCloths)
    ),
    cloth!(
        "clothSubsteps",
        ChannelType::Int,
        |x| ChannelValue::Int(i64::from(x.substeps)),
        |v| whole(v).map(ClothEdit::Substeps)
    ),
    cloth!(
        "clothPasses",
        ChannelType::Int,
        |x| ChannelValue::Int(i64::from(x.passes)),
        |v| whole(v).map(ClothEdit::Passes)
    ),
    cloth!(
        "clothSolid",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.solid.on),
        |v| boolean(v).map(|v| ClothEdit::Solid(SolidEdit::On(v)))
    ),
    cloth!(
        "clothTetSize",
        ChannelType::Distance,
        |x| ChannelValue::Float(x.solid.tet_size),
        |v| float(v).map(|v| ClothEdit::Solid(SolidEdit::TetSize(v)))
    ),
    cloth!(
        "clothDensity",
        ChannelType::Float,
        |x| ChannelValue::Float(x.solid.density),
        |v| float(v).map(|v| ClothEdit::Solid(SolidEdit::Density(v)))
    ),
    cloth!(
        "clothStiffness",
        ChannelType::Float,
        |x| ChannelValue::Float(x.solid.stiffness),
        |v| float(v).map(|v| ClothEdit::Solid(SolidEdit::Stiffness(v)))
    ),
    cloth!(
        "clothPoisson",
        ChannelType::Float,
        |x| ChannelValue::Float(x.solid.poisson),
        |v| float(v).map(|v| ClothEdit::Solid(SolidEdit::Poisson(v)))
    ),
    cloth!(
        "clothCage",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.solid.cage),
        |v| boolean(v).map(|v| ClothEdit::Solid(SolidEdit::Cage(v)))
    ),
    cloth!(
        "clothStrands",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.strands.enabled),
        |v| boolean(v).map(|v| ClothEdit::Strand(StrandEdit::Enabled(v)))
    ),
    cloth!(
        "clothStrandTwist",
        ChannelType::Float,
        |x| ChannelValue::Float(x.strands.twist_scale),
        |v| float(v).map(|v| ClothEdit::Strand(StrandEdit::TwistScale(v)))
    ),
    cloth!(
        "clothStrandRootsFollow",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.strands.roots_follow),
        |v| boolean(v).map(|v| ClothEdit::Strand(StrandEdit::RootsFollow(v)))
    ),
    cloth!(
        "clothStyleHold",
        ChannelType::Percent,
        |x| ChannelValue::Float(x.strands.style_hold),
        |v| float(v).map(|v| ClothEdit::Strand(StrandEdit::StyleHold(v)))
    ),
    cloth!(
        "clothStyleTip",
        ChannelType::Percent,
        |x| ChannelValue::Float(x.strands.style_tip),
        |v| float(v).map(|v| ClothEdit::Strand(StrandEdit::StyleTip(v)))
    ),
    cloth!(
        "clothStrandVolume",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.strands.volume),
        |v| boolean(v).map(|v| ClothEdit::Strand(StrandEdit::Volume(v)))
    ),
    cloth!(
        "clothVolumeCell",
        ChannelType::Float,
        |x| ChannelValue::Float(x.strands.volume_cell),
        |v| float(v).map(|v| ClothEdit::Strand(StrandEdit::VolumeCell(v)))
    ),
    cloth!(
        "clothVolumeFriction",
        ChannelType::Percent,
        |x| ChannelValue::Float(x.strands.volume_friction),
        |v| float(v).map(|v| ClothEdit::Strand(StrandEdit::VolumeFriction(v)))
    ),
    cloth!(
        "clothVolumeRepulsion",
        ChannelType::Percent,
        |x| ChannelValue::Float(x.strands.volume_repulsion),
        |v| float(v).map(|v| ClothEdit::Strand(StrandEdit::VolumeRepulsion(v)))
    ),
    cloth!(
        "clothTubeSides",
        ChannelType::Int,
        |x| ChannelValue::Int(i64::from(x.strands.tube_sides)),
        |v| whole(v).map(|v| ClothEdit::Strand(StrandEdit::TubeSides(v)))
    ),
];

/// Applies a cloth edit straight to `items` with no undo step
/// (posing keys); refuses what the undoable edit refuses.
pub(crate) fn pose(scene: &mut Scene, items: &[u64], edit: &ClothEdit) -> Result<()> {
    for &id in items {
        let x = scene
            .item_mut(id)
            .and_then(|i| i.cloth_mut())
            .ok_or(NOT_A_CLOTH)?;
        edit.check()?;
        edit.apply(x);
    }
    Ok(())
}

const NOT_A_CLOTH: &str = "Not a cloth";

fn cloth(scene: &Scene, target: Target) -> Option<&ClothSettings> {
    scene.item(item_id(target)?)?.cloth()
}

fn is_cloth(scene: &Scene, target: Target) -> bool {
    cloth(scene, target).is_some()
}

fn cloth_command(target: Target, edit: ClothEdit) -> Result<Command> {
    let item = item_id(target).ok_or(NOT_A_CLOTH)?;
    Ok(Command::Physics(PhysicsCommand::Cloth(
        ClothCommand::Edit {
            items: vec![item],
            edit,
        },
    )))
}
