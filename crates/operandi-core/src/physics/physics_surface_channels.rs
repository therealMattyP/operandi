//! `item.channel` table for a Particle Surface. Built like the solver's
//! (physics_channels.rs): each set is the Properties row's
//! `SurfaceCommand::Edit`, one undo step with the same range checks;
//! posing applies the same edit with no undo. The surface is built from
//! the shown particles, so a keyed value changes it on every frame.
//!
//! Left out: the source (an item reference) and the material (a name).
//! Names are Operandi's own and *provisional* (PHYS-Q24), prefixed
//! `surface`.
use super::physics_channels::{boolean, float, index_of, item_id, pick, whole};
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::physics::physics_surface_commands::SurfaceCommand;
use crate::physics_commands::PhysicsCommand;
use crate::physics_surface::{BlobShape, ParticleSurface, SurfaceEdit};
use crate::{Command, Scene};

/// A Particle Surface channel: how it reads the settings (`|x| ...`) and the
/// edit a value makes (`|v| ...`, the same edit as the Properties row).
macro_rules! surface {
    ($name:literal, $ty:expr, |$x:ident| $get:expr, |$v:ident| $edit:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_surface,
            get: |scene, target| surface(scene, target).map(|$x| $get),
            set: |_scene, target, $v| surface_command(target, $edit?),
        }
    };
}

/// The Particle Surface's channels, in panel order.
pub(crate) static SURFACE: &[Channel] = &[
    surface!(
        "surfaceEnable",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.enabled),
        |v| boolean(v).map(SurfaceEdit::Enabled)
    ),
    surface!(
        "surfaceRadius",
        ChannelType::Distance,
        |x| ChannelValue::Float(x.radius),
        |v| float(v).map(SurfaceEdit::Radius)
    ),
    surface!(
        "surfaceVoxelSize",
        ChannelType::Distance,
        |x| ChannelValue::Float(x.voxel_size),
        |v| float(v).map(SurfaceEdit::VoxelSize)
    ),
    surface!(
        "surfaceReach",
        ChannelType::Float,
        |x| ChannelValue::Float(x.reach),
        |v| float(v).map(SurfaceEdit::Reach)
    ),
    surface!(
        "surfaceSmoothing",
        ChannelType::Int,
        |x| ChannelValue::Int(i64::from(x.smoothing)),
        |v| whole(v).map(SurfaceEdit::Smoothing)
    ),
    surface!(
        "surfaceUseSizes",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.use_sizes),
        |v| boolean(v).map(SurfaceEdit::UseSizes)
    ),
    surface!(
        "surfacePointSmoothing",
        ChannelType::Float,
        |x| ChannelValue::Float(x.point_smoothing),
        |v| float(v).map(SurfaceEdit::PointSmoothing)
    ),
    surface!(
        "surfaceBlobShape",
        ChannelType::Enum(BLOB_SHAPE_WORDS),
        |x| ChannelValue::Enum(index_of(&BlobShape::ALL, x.blob_shape)),
        |v| pick(&BlobShape::ALL, v).map(SurfaceEdit::BlobShape)
    ),
    surface!(
        "surfaceStretch",
        ChannelType::Float,
        |x| ChannelValue::Float(x.stretch),
        |v| float(v).map(SurfaceEdit::Stretch)
    ),
];

/// Blob Shape's words, in `BlobShape::ALL` order.
const BLOB_SHAPE_WORDS: &[&str] = &["round", "stretched"];

/// Applies a Particle Surface edit straight to `items` with no undo step
/// (posing keys); refuses what the undoable edit refuses.
pub(crate) fn pose(scene: &mut Scene, items: &[u64], edit: &SurfaceEdit) -> Result<()> {
    for &id in items {
        let x = scene
            .item_mut(id)
            .and_then(|i| i.particle_surface_mut())
            .ok_or(NOT_A_SURFACE)?;
        edit.check()?;
        edit.apply(x);
    }
    Ok(())
}

const NOT_A_SURFACE: &str = "Not a Particle Surface";

fn surface(scene: &Scene, target: Target) -> Option<&ParticleSurface> {
    scene.item(item_id(target)?)?.particle_surface()
}

fn is_surface(scene: &Scene, target: Target) -> bool {
    surface(scene, target).is_some()
}

fn surface_command(target: Target, edit: SurfaceEdit) -> Result<Command> {
    let item = item_id(target).ok_or(NOT_A_SURFACE)?;
    Ok(Command::Physics(PhysicsCommand::Surface(
        SurfaceCommand::Edit {
            items: vec![item],
            edit,
        },
    )))
}
