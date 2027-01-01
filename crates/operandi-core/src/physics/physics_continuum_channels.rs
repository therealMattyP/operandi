//! `item.channel` table for a Material Body (sand, snow, soil, slurry,
//! liquid). Built like the solver's (physics_channels.rs): each set is the
//! Properties row's `ContinuumCommand::Edit`, one undo step with the same
//! range checks; posing applies the same edit with no undo. Keyed values
//! are read at the solver's start frame.
//!
//! Left out: the solver link, the domain corners (automatic or two
//! points), Keep Full's Start and End (a frame or Auto), the law values
//! that can be "the type's own" (Poisson's Ratio,
//! Critical Compression and Stretch, Hardening, Bulk Modulus) and the
//! simulation values. Names are Operandi's own and *provisional*
//! (PHYS-Q24), prefixed `continuum`.
use super::physics_channels::{boolean, float, index_of, item_id, pick, whole};
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::physics_commands::PhysicsCommand;
use crate::{Command, Scene};

use crate::physics_continua::{ContinuumEdit, ContinuumKind, ContinuumMethod, ContinuumSettings};
use crate::physics_continua_commands::ContinuumCommand;

/// The type and method words, in the order of each `ALL` (checked by a
/// test).
pub(crate) const KIND_WORDS: &[&str] = &["sand", "snow", "soil", "slurry", "liquid", "jelly"];
pub(crate) const METHOD_WORDS: &[&str] = &["mls", "positionBased"];

/// A Material Body channel: how it reads the settings (`|x| ...`) and the
/// edit a value makes (`|v| ...`, the same edit as the Properties row).
macro_rules! continuum {
    ($name:literal, $ty:expr, |$x:ident| $get:expr, |$v:ident| $edit:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_continuum,
            get: |scene, target| continuum(scene, target).map(|$x| $get),
            set: |_scene, target, $v| continuum_command(target, $edit?),
        }
    };
}

/// One axis of a vector setting: `$field` read, `$edit` made with the
/// other two axes kept.
macro_rules! continuum_axis {
    ($name:literal, $field:ident, $edit:path, $k:literal, $ty:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_continuum,
            get: |scene, target| {
                continuum(scene, target).map(|x| ChannelValue::Float(x.$field[$k]))
            },
            set: |scene, target, v| {
                let mut value = continuum(scene, target).ok_or(NOT_A_CONTINUUM)?.$field;
                value[$k] = float(v)?;
                continuum_command(target, $edit(value))
            },
        }
    };
}

/// The Material Body's channels, in panel order.
pub(crate) static CONTINUUM: &[Channel] = &[
    continuum!(
        "continuumEnable",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.enabled),
        |v| boolean(v).map(ContinuumEdit::Enabled)
    ),
    continuum!(
        "continuumType",
        ChannelType::Enum(KIND_WORDS),
        |x| ChannelValue::Enum(index_of(&ContinuumKind::ALL, x.kind)),
        |v| pick(&ContinuumKind::ALL, v).map(ContinuumEdit::Kind)
    ),
    continuum!(
        "continuumMethod",
        ChannelType::Enum(METHOD_WORDS),
        |x| ChannelValue::Enum(index_of(&ContinuumMethod::ALL, x.method)),
        |v| pick(&ContinuumMethod::ALL, v).map(ContinuumEdit::Method)
    ),
    continuum!(
        "continuumResolution",
        ChannelType::Distance,
        |x| ChannelValue::Float(x.resolution),
        |v| float(v).map(ContinuumEdit::Resolution)
    ),
    continuum!(
        "continuumDomainMargin",
        ChannelType::Distance,
        |x| ChannelValue::Float(x.domain_margin),
        |v| float(v).map(ContinuumEdit::DomainMargin)
    ),
    continuum!(
        "continuumGrow",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.grow),
        |v| boolean(v).map(ContinuumEdit::Grow)
    ),
    continuum_axis!(
        "continuumVelocityX",
        velocity,
        ContinuumEdit::Velocity,
        0,
        ChannelType::Float
    ),
    continuum_axis!(
        "continuumVelocityY",
        velocity,
        ContinuumEdit::Velocity,
        1,
        ChannelType::Float
    ),
    continuum_axis!(
        "continuumVelocityZ",
        velocity,
        ContinuumEdit::Velocity,
        2,
        ChannelType::Float
    ),
    continuum!(
        "continuumGravityScale",
        ChannelType::Float,
        |x| ChannelValue::Float(x.gravity_scale),
        |v| float(v).map(ContinuumEdit::GravityScale)
    ),
    continuum!(
        "continuumCollide",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.collide),
        |v| boolean(v).map(ContinuumEdit::Collide)
    ),
    continuum!(
        "continuumPushBodies",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.push_bodies),
        |v| boolean(v).map(ContinuumEdit::PushBodies)
    ),
    continuum!(
        "continuumFriction",
        ChannelType::Float,
        |x| ChannelValue::Float(x.friction),
        |v| float(v).map(ContinuumEdit::Friction)
    ),
    continuum!(
        "continuumFrictionAngle",
        ChannelType::Float,
        |x| ChannelValue::Float(x.friction_angle),
        |v| float(v).map(ContinuumEdit::FrictionAngle)
    ),
    continuum!(
        "continuumCohesion",
        ChannelType::Float,
        |x| ChannelValue::Float(x.cohesion),
        |v| float(v).map(ContinuumEdit::Cohesion)
    ),
    continuum!(
        "continuumStiffness",
        ChannelType::Float,
        |x| ChannelValue::Float(x.stiffness),
        |v| float(v).map(ContinuumEdit::Stiffness)
    ),
    continuum!(
        "continuumDensity",
        ChannelType::Float,
        |x| ChannelValue::Float(x.density),
        |v| float(v).map(ContinuumEdit::Density)
    ),
    continuum!(
        "continuumViscosity",
        ChannelType::Float,
        |x| ChannelValue::Float(x.viscosity),
        |v| float(v).map(ContinuumEdit::Viscosity)
    ),
    continuum!(
        "continuumSplashiness",
        ChannelType::Percent,
        |x| ChannelValue::Float(x.flip_ratio),
        |v| float(v).map(ContinuumEdit::FlipRatio)
    ),
    continuum!(
        "continuumNoSlip",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.no_slip),
        |v| boolean(v).map(ContinuumEdit::NoSlip)
    ),
    continuum!(
        "continuumOpenTop",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.open_top),
        |v| boolean(v).map(ContinuumEdit::OpenTop)
    ),
    continuum!(
        "continuumKeepSwirls",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.apic),
        |v| boolean(v).map(ContinuumEdit::Apic)
    ),
    continuum!(
        "continuumEvenParticles",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.reseed),
        |v| boolean(v).map(ContinuumEdit::Reseed)
    ),
    continuum!(
        "continuumSurfaceTension",
        ChannelType::Float,
        |x| ChannelValue::Float(x.surface_tension),
        |v| float(v).map(ContinuumEdit::SurfaceTension)
    ),
    continuum!(
        "continuumLiquidViscosity",
        ChannelType::Float,
        |x| ChannelValue::Float(x.liquid_viscosity),
        |v| float(v).map(ContinuumEdit::LiquidViscosity)
    ),
    continuum!(
        "continuumInterfaceTension",
        ChannelType::Float,
        |x| ChannelValue::Float(x.interface_tension),
        |v| float(v).map(ContinuumEdit::InterfaceTension)
    ),
    continuum!(
        "continuumSeparation",
        ChannelType::Float,
        |x| ChannelValue::Float(x.separation),
        |v| float(v).map(ContinuumEdit::Separation)
    ),
    continuum!(
        "continuumLiquidDensity",
        ChannelType::Float,
        |x| ChannelValue::Float(x.liquid_density),
        |v| float(v).map(ContinuumEdit::LiquidDensity)
    ),
    continuum!(
        "continuumKeepFull",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.keep_full),
        |v| boolean(v).map(ContinuumEdit::KeepFull)
    ),
    continuum!(
        "continuumNarrowBand",
        ChannelType::Int,
        |x| ChannelValue::Int(i64::from(x.narrow_band)),
        |v| whole(v).map(ContinuumEdit::NarrowBand)
    ),
    continuum!(
        "continuumCfl",
        ChannelType::Float,
        |x| ChannelValue::Float(x.cfl),
        |v| float(v).map(ContinuumEdit::Cfl)
    ),
    continuum!(
        "continuumMaxSubsteps",
        ChannelType::Int,
        |x| ChannelValue::Int(i64::from(x.max_substeps)),
        |v| whole(v).map(ContinuumEdit::MaxSubsteps)
    ),
    continuum!(
        "continuumIterations",
        ChannelType::Int,
        |x| ChannelValue::Int(i64::from(x.iterations)),
        |v| whole(v).map(ContinuumEdit::Iterations)
    ),
];

/// Applies a Material Body edit straight to `items` with no undo step
/// (posing keys); refuses what the undoable edit refuses.
pub(crate) fn pose(scene: &mut Scene, items: &[u64], edit: &ContinuumEdit) -> Result<()> {
    for &id in items {
        let x = scene
            .item_mut(id)
            .and_then(|i| i.continuum_mut())
            .ok_or(NOT_A_CONTINUUM)?;
        edit.check()?;
        edit.apply(x);
    }
    Ok(())
}

const NOT_A_CONTINUUM: &str = "Not a Material Body";

fn continuum(scene: &Scene, target: Target) -> Option<&ContinuumSettings> {
    scene.item(item_id(target)?)?.continuum()
}

fn is_continuum(scene: &Scene, target: Target) -> bool {
    continuum(scene, target).is_some()
}

fn continuum_command(target: Target, edit: ContinuumEdit) -> Result<Command> {
    let item = item_id(target).ok_or(NOT_A_CONTINUUM)?;
    Ok(Command::Physics(PhysicsCommand::Continuum(
        ContinuumCommand::Edit {
            items: vec![item],
            edit,
        },
    )))
}
