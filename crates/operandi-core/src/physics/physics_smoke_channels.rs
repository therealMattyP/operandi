//! `item.channel` tables for a Smoke Domain and a smoke or fire source.
//! Built like the solver's (physics_channels.rs): each set is the
//! Properties row's `SmokeCommand::EditDomain` / `EditSource`, one undo
//! step with the same range checks; posing applies the same edit with no
//! undo. Keyed values are read at the solver's start frame.
//!
//! Left out: the solver and domain links, a source's Emit From and Emit by
//! Value, and its Start and End frames (each can be "none"). Names are
//! Operandi's own and *provisional* (PHYS-Q24), prefixed `smoke` (domain)
//! and `smokeSource`.
use super::physics_channels::{boolean, float, index_of, item_id, pick, whole};
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::physics_commands::PhysicsCommand;
use crate::physics_smoke::{BurnMode, DomainEdit, SmokeDomain, SmokeSource, SourceEdit};
use crate::physics_smoke_commands::SmokeCommand;
use crate::{Command, Scene};

/// The Burn Mode channel's words, in `BurnMode::ALL` order.
pub(crate) const BURN_WORDS: &[&str] = &["proportional", "fixed"];

/// A Smoke Domain channel: how it reads the domain (`|x| ...`) and the
/// edit a value makes (`|v| ...`, the same edit as the Properties row).
macro_rules! domain {
    ($name:literal, $ty:expr, |$x:ident| $get:expr, |$v:ident| $edit:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_domain,
            get: |scene, target| domain(scene, target).map(|$x| $get),
            set: |_scene, target, $v| domain_command(target, $edit?),
        }
    };
}

/// One axis of a vector setting: `$field` read, `$edit` made with the
/// other two axes kept.
macro_rules! domain_axis {
    ($name:literal, $field:ident, $edit:path, $k:literal, $ty:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_domain,
            get: |scene, target| domain(scene, target).map(|x| ChannelValue::Float(x.$field[$k])),
            set: |scene, target, v| {
                let mut value = domain(scene, target).ok_or(NOT_A_DOMAIN)?.$field;
                value[$k] = float(v)?;
                domain_command(target, $edit(value))
            },
        }
    };
}

/// The Smoke Domain's channels, in panel order.
pub(crate) static DOMAIN: &[Channel] = &[
    domain!(
        "smokeEnable",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.enabled),
        |v| boolean(v).map(DomainEdit::Enabled)
    ),
    domain!(
        "smokeVoxelSize",
        ChannelType::Distance,
        |x| ChannelValue::Float(x.voxel_size),
        |v| float(v).map(DomainEdit::VoxelSize)
    ),
    domain_axis!(
        "smokeSizeX",
        size,
        DomainEdit::Size,
        0,
        ChannelType::Distance
    ),
    domain_axis!(
        "smokeSizeY",
        size,
        DomainEdit::Size,
        1,
        ChannelType::Distance
    ),
    domain_axis!(
        "smokeSizeZ",
        size,
        DomainEdit::Size,
        2,
        ChannelType::Distance
    ),
    domain!(
        "smokeBuoyancy",
        ChannelType::Float,
        |x| ChannelValue::Float(x.buoyancy),
        |v| float(v).map(DomainEdit::Buoyancy)
    ),
    domain!(
        "smokeWeight",
        ChannelType::Float,
        |x| ChannelValue::Float(x.weight),
        |v| float(v).map(DomainEdit::Weight)
    ),
    domain!(
        "smokeFade",
        ChannelType::Float,
        |x| ChannelValue::Float(x.fade),
        |v| float(v).map(DomainEdit::Fade)
    ),
    domain!(
        "smokeCooling",
        ChannelType::Float,
        |x| ChannelValue::Float(x.cooling),
        |v| float(v).map(DomainEdit::Cooling)
    ),
    domain!(
        "smokeSwirl",
        ChannelType::Float,
        |x| ChannelValue::Float(x.swirl),
        |v| float(v).map(DomainEdit::Swirl)
    ),
    domain!(
        "smokeCollide",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.collide),
        |v| boolean(v).map(DomainEdit::Collide)
    ),
    domain!(
        "smokeClosedFloor",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.closed_floor),
        |v| boolean(v).map(DomainEdit::ClosedFloor)
    ),
    domain!(
        "smokeGrow",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.grow),
        |v| boolean(v).map(DomainEdit::Grow)
    ),
    domain!(
        "smokeIgnition",
        ChannelType::Float,
        |x| ChannelValue::Float(x.ignition),
        |v| float(v).map(DomainEdit::Ignition)
    ),
    domain!(
        "smokeBurnRate",
        ChannelType::Float,
        |x| ChannelValue::Float(x.burn_rate),
        |v| float(v).map(DomainEdit::BurnRate)
    ),
    domain!(
        "smokeFlameHeat",
        ChannelType::Float,
        |x| ChannelValue::Float(x.flame_heat),
        |v| float(v).map(DomainEdit::FlameHeat)
    ),
    domain!(
        "smokeFlameSmoke",
        ChannelType::Float,
        |x| ChannelValue::Float(x.flame_smoke),
        |v| float(v).map(DomainEdit::FlameSmoke)
    ),
    domain!(
        "smokeExpansion",
        ChannelType::Float,
        |x| ChannelValue::Float(x.expansion),
        |v| float(v).map(DomainEdit::Expansion)
    ),
    domain!(
        "smokeBurnMode",
        ChannelType::Enum(BURN_WORDS),
        |x| ChannelValue::Enum(index_of(&BurnMode::ALL, x.burn_mode)),
        |v| pick(&BurnMode::ALL, v).map(DomainEdit::BurnMode)
    ),
    domain!(
        "smokeRichLimit",
        ChannelType::Float,
        |x| ChannelValue::Float(x.rich_limit),
        |v| float(v).map(DomainEdit::RichLimit)
    ),
    domain!(
        "smokeFlameLife",
        ChannelType::Float,
        |x| ChannelValue::Float(x.flame_life),
        |v| float(v).map(DomainEdit::FlameLife)
    ),
    domain!(
        "smokeFlameSpeed",
        ChannelType::Float,
        |x| ChannelValue::Float(x.flame_speed),
        |v| float(v).map(DomainEdit::FlameSpeed)
    ),
    domain!(
        "smokeSubsteps",
        ChannelType::Int,
        |x| ChannelValue::Int(i64::from(x.substeps)),
        |v| whole(v).map(DomainEdit::Substeps)
    ),
    domain!(
        "smokeCfl",
        ChannelType::Float,
        |x| ChannelValue::Float(x.cfl),
        |v| float(v).map(DomainEdit::Cfl)
    ),
    domain!(
        "smokeMaxSubsteps",
        ChannelType::Int,
        |x| ChannelValue::Int(i64::from(x.max_substeps)),
        |v| whole(v).map(DomainEdit::MaxSubsteps)
    ),
];

/// A smoke source channel: how it reads the source (`|x| ...`) and the
/// edit a value makes (`|v| ...`, the same edit as the Properties row).
macro_rules! source {
    ($name:literal, $ty:expr, |$x:ident| $get:expr, |$v:ident| $edit:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_source,
            get: |scene, target| source(scene, target).map(|$x| $get),
            set: |_scene, target, $v| source_command(target, $edit?),
        }
    };
}

/// One axis of a vector setting: `$field` read, `$edit` made with the
/// other two axes kept.
macro_rules! source_axis {
    ($name:literal, $field:ident, $edit:path, $k:literal, $ty:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_source,
            get: |scene, target| source(scene, target).map(|x| ChannelValue::Float(x.$field[$k])),
            set: |scene, target, v| {
                let mut value = source(scene, target).ok_or(NOT_A_SOURCE)?.$field;
                value[$k] = float(v)?;
                source_command(target, $edit(value))
            },
        }
    };
}

/// The smoke source's channels, in panel order.
pub(crate) static SOURCE: &[Channel] = &[
    source!(
        "smokeSourceEnable",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.enabled),
        |v| boolean(v).map(SourceEdit::Enabled)
    ),
    source!(
        "smokeSourceDensity",
        ChannelType::Float,
        |x| ChannelValue::Float(x.density),
        |v| float(v).map(SourceEdit::Density)
    ),
    source!(
        "smokeSourceTemperature",
        ChannelType::Float,
        |x| ChannelValue::Float(x.temperature),
        |v| float(v).map(SourceEdit::Temperature)
    ),
    source!(
        "smokeSourceFuel",
        ChannelType::Float,
        |x| ChannelValue::Float(x.fuel),
        |v| float(v).map(SourceEdit::Fuel)
    ),
    source_axis!(
        "smokeSourceVelocityX",
        velocity,
        SourceEdit::Velocity,
        0,
        ChannelType::Float
    ),
    source_axis!(
        "smokeSourceVelocityY",
        velocity,
        SourceEdit::Velocity,
        1,
        ChannelType::Float
    ),
    source_axis!(
        "smokeSourceVelocityZ",
        velocity,
        SourceEdit::Velocity,
        2,
        ChannelType::Float
    ),
    source!(
        "smokeSourceRadius",
        ChannelType::Distance,
        |x| ChannelValue::Float(x.radius),
        |v| float(v).map(SourceEdit::Radius)
    ),
    source!(
        "smokeSourceThickness",
        ChannelType::Distance,
        |x| ChannelValue::Float(x.thickness),
        |v| float(v).map(SourceEdit::Thickness)
    ),
    source!(
        "smokeSourceInherit",
        ChannelType::Percent,
        |x| ChannelValue::Float(x.inherit),
        |v| float(v).map(SourceEdit::Inherit)
    ),
];

/// Applies a Smoke Domain edit straight to `items` with no undo step
/// (posing keys); refuses what the undoable edit refuses.
pub(crate) fn pose(scene: &mut Scene, items: &[u64], edit: &DomainEdit) -> Result<()> {
    for &id in items {
        let x = scene
            .item_mut(id)
            .and_then(|i| i.smoke_domain_mut())
            .ok_or(NOT_A_DOMAIN)?;
        edit.check(x)?;
        edit.apply(x);
    }
    Ok(())
}

/// Applies a smoke source edit straight to `items` with no undo step
/// (posing keys); refuses what the undoable edit refuses.
pub(crate) fn pose_source(scene: &mut Scene, items: &[u64], edit: &SourceEdit) -> Result<()> {
    for &id in items {
        let x = scene
            .item_mut(id)
            .and_then(|i| i.smoke_source_mut())
            .ok_or(NOT_A_SOURCE)?;
        edit.check()?;
        edit.apply(x);
    }
    Ok(())
}

const NOT_A_DOMAIN: &str = "Not a Smoke Domain";

fn domain(scene: &Scene, target: Target) -> Option<&SmokeDomain> {
    scene.item(item_id(target)?)?.smoke_domain()
}

fn is_domain(scene: &Scene, target: Target) -> bool {
    domain(scene, target).is_some()
}

fn domain_command(target: Target, edit: DomainEdit) -> Result<Command> {
    let item = item_id(target).ok_or(NOT_A_DOMAIN)?;
    Ok(Command::Physics(PhysicsCommand::Smoke(
        SmokeCommand::EditDomain {
            items: vec![item],
            edit,
        },
    )))
}

const NOT_A_SOURCE: &str = "Not a smoke or fire source";

fn source(scene: &Scene, target: Target) -> Option<&SmokeSource> {
    scene.item(item_id(target)?)?.smoke_source()
}

fn is_source(scene: &Scene, target: Target) -> bool {
    source(scene, target).is_some()
}

fn source_command(target: Target, edit: SourceEdit) -> Result<Command> {
    let item = item_id(target).ok_or(NOT_A_SOURCE)?;
    Ok(Command::Physics(PhysicsCommand::Smoke(
        SmokeCommand::EditSource {
            items: vec![item],
            edit,
        },
    )))
}
