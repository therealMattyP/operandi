//! `item.channel` table for VDB Volume items (volume.rs;
//! docs/COMMAND_REGISTRY.md, "How to add channels").
//!
//! The names are the ones Leonard Billeke's VDBKit for Modo gives its
//! channels (`vdbDensity`, `vdbShadow`...), so scripts written for that
//! kit carry over (provisional, VDB-Q1). Every set is one
//! `Command::EditVolume` (one undo step).
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::volume::{AxisOrder, Volume};
use crate::{Command, Scene};

fn volume(scene: &Scene, target: Target) -> Option<&Volume> {
    match target {
        Target::Item(id) => scene.item(id)?.volume.as_deref(),
        _ => None,
    }
}

fn is_volume(scene: &Scene, target: Target) -> bool {
    volume(scene, target).is_some()
}

/// The command that sets `target`'s settings to `edit` of them.
fn edit(
    scene: &Scene,
    target: Target,
    edit: impl FnOnce(&mut Volume) -> Result<()>,
) -> Result<Command> {
    let Target::Item(item) = target else {
        return Err("Not a VDB Volume".into());
    };
    let mut v = volume(scene, target).ok_or("Not a VDB Volume")?.clone();
    edit(&mut v)?;
    Ok(Command::EditVolume {
        item,
        volume: Box::new(v),
    })
}

fn float(v: ChannelValue) -> Result<f64> {
    match v {
        ChannelValue::Float(f) => Ok(f),
        ChannelValue::Int(i) => Ok(i as f64),
        _ => Err("Expected a number".into()),
    }
}

fn int(v: ChannelValue) -> Result<u32> {
    match v {
        ChannelValue::Int(i) => {
            u32::try_from(i).map_err(|_| "Expected a whole number 0 or more".into())
        }
        _ => Err("Expected a whole number".into()),
    }
}

fn boolean(v: ChannelValue) -> Result<bool> {
    match v {
        ChannelValue::Bool(b) => Ok(b),
        _ => Err("Expected true or false".into()),
    }
}

fn text(v: ChannelValue) -> Result<String> {
    match v {
        ChannelValue::Text(t) => Ok(t),
        _ => Err("Expected text".into()),
    }
}

fn colour(v: ChannelValue) -> Result<[f64; 3]> {
    match v {
        ChannelValue::Colour(c) => Ok(c),
        _ => Err("Expected r,g,b".into()),
    }
}

/// One channel per field: its name, type, field and how its value is
/// turned into and out of the field.
macro_rules! channel {
    ($name:literal, Float, $field:ident) => {
        Channel {
            name: $name,
            ty: ChannelType::Float,
            applies: is_volume,
            get: |s, t| volume(s, t).map(|v| ChannelValue::Float(v.$field)),
            set: |s, t, x| edit(s, t, |v| Ok(v.$field = float(x)?)),
        }
    };
    ($name:literal, Percent, $field:ident) => {
        Channel {
            name: $name,
            ty: ChannelType::Percent,
            applies: is_volume,
            get: |s, t| volume(s, t).map(|v| ChannelValue::Float(v.$field)),
            set: |s, t, x| edit(s, t, |v| Ok(v.$field = float(x)?)),
        }
    };
    ($name:literal, Int, $field:ident) => {
        Channel {
            name: $name,
            ty: ChannelType::Int,
            applies: is_volume,
            get: |s, t| volume(s, t).map(|v| ChannelValue::Int(i64::from(v.$field))),
            set: |s, t, x| edit(s, t, |v| Ok(v.$field = int(x)?)),
        }
    };
    ($name:literal, Bool, $field:ident) => {
        Channel {
            name: $name,
            ty: ChannelType::Bool,
            applies: is_volume,
            get: |s, t| volume(s, t).map(|v| ChannelValue::Bool(v.$field)),
            set: |s, t, x| edit(s, t, |v| Ok(v.$field = boolean(x)?)),
        }
    };
    ($name:literal, Text, $field:ident) => {
        Channel {
            name: $name,
            ty: ChannelType::Text,
            applies: is_volume,
            get: |s, t| volume(s, t).map(|v| ChannelValue::Text(v.$field.clone())),
            set: |s, t, x| edit(s, t, |v| Ok(v.$field = text(x)?.trim().to_owned())),
        }
    };
    ($name:literal, Colour, $field:ident) => {
        Channel {
            name: $name,
            ty: ChannelType::Colour,
            applies: is_volume,
            get: |s, t| volume(s, t).map(|v| ChannelValue::Colour(v.$field)),
            set: |s, t, x| edit(s, t, |v| Ok(v.$field = colour(x)?)),
        }
    };
}

/// One component of Light Direction.
macro_rules! light_axis {
    ($name:literal, $k:literal) => {
        Channel {
            name: $name,
            ty: ChannelType::Float,
            applies: is_volume,
            get: |s, t| volume(s, t).map(|v| ChannelValue::Float(v.light_dir[$k])),
            set: |s, t, x| {
                edit(s, t, |v| {
                    v.light_dir[$k] = float(x)?;
                    Ok(())
                })
            },
        }
    };
}

/// A VDB Volume's channels, in panel order.
pub(crate) static ITEM: &[Channel] = &[
    channel!("vdbFile", Text, file),
    channel!("vdbDensityGrid", Text, density_grid),
    channel!("vdbTemperatureGrid", Text, temperature_grid),
    channel!("vdbCutoff", Float, cutoff),
    channel!("vdbMaxMemory", Int, max_memory),
    channel!("vdbSequence", Bool, sequence),
    Channel {
        name: "vdbFrameOffset",
        ty: ChannelType::Int,
        applies: is_volume,
        get: |s, t| volume(s, t).map(|v| ChannelValue::Int(v.frame_offset)),
        set: |s, t, x| {
            edit(s, t, |v| {
                let ChannelValue::Int(i) = x else {
                    return Err("Expected a whole number".into());
                };
                v.frame_offset = i;
                Ok(())
            })
        },
    },
    channel!("vdbCacheFrames", Int, cache_frames),
    channel!("vdbUnitScale", Float, unit_scale),
    channel!("vdbCenter", Bool, center),
    Channel {
        name: "vdbAxisOrder",
        ty: ChannelType::Enum(AxisOrder::NAMES),
        applies: is_volume,
        get: |s, t| volume(s, t).map(|v| ChannelValue::Enum(v.axis_order.index())),
        set: |s, t, x| {
            edit(s, t, |v| {
                let ChannelValue::Enum(i) = x else {
                    return Err("Expected one of the names".into());
                };
                v.axis_order = *AxisOrder::ALL.get(i).ok_or("Unknown axis order")?;
                Ok(())
            })
        },
    },
    channel!("vdbSteps", Int, steps),
    channel!("vdbStepScale", Float, step_scale),
    channel!("vdbDensity", Float, density),
    channel!("vdbOpacity", Percent, opacity),
    channel!("vdbSmokeColor", Colour, smoke_color),
    light_axis!("vdbLightDirX", 0),
    light_axis!("vdbLightDirY", 1),
    light_axis!("vdbLightDirZ", 2),
    channel!("vdbLightColor", Colour, light_color),
    channel!("vdbAmbient", Percent, ambient),
    channel!("vdbSceneLights", Bool, scene_lights),
    channel!("vdbShadow", Float, shadow),
    channel!("vdbShadowSteps", Int, shadow_steps),
    channel!("vdbShadowReach", Float, shadow_reach),
    channel!("vdbEmission", Float, emission),
    channel!("vdbTempMin", Percent, temp_min),
    channel!("vdbTempMax", Percent, temp_max),
    channel!("vdbBlackbody", Percent, blackbody),
    channel!("vdbFlameCore", Percent, core),
    channel!("vdbCoreColor", Colour, core_color),
    channel!("vdbExposure", Float, exposure),
    channel!("vdbGamma", Float, gamma),
    channel!("vdbJitter", Bool, jitter),
];
