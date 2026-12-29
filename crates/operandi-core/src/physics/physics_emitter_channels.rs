//! `item.channel` table for a Particle Emitter. Built like the solver's
//! and force's (physics_channels.rs): each set is the Properties row's
//! `ParticleCommand::EditEmitter`, so one undo step with the same range
//! checks, and posing applies the same edit with no undo.
//!
//! What a key changes over time: a keyed Emission Rate is read on every
//! frame of the run (physics_particle_adapter.rs, `EmitterDesc::rates`),
//! so an emitter can fade in and out. Every other keyed setting takes the
//! value it has at the solver's start frame.
//!
//! Left out for now: the start and end frames (they can follow the
//! solver's range, which a number can't say) and the system, surface and
//! event-system references (item links). Names are Operandi's own and
//! *provisional* (PHYS-Q24), prefixed `emitter`.
use super::physics_channels::{boolean, float, index_of, item_id, pick, whole};
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::physics_commands::PhysicsCommand;
use crate::physics_particle_commands::ParticleCommand;
use crate::physics_particles::{EmitterEdit, EmitterShape, ParticleEmitter};
use crate::{Command, Scene};

/// The shape words, in the order of `EmitterShape::ALL` (checked by a test).
pub(crate) const SHAPE_WORDS: &[&str] = &[
    "point", "sphere", "box", "disc", "surface", "impacts", "hits", "deaths", "breaks", "elements",
    "crests",
];

/// An emitter channel: how it reads the emitter (`|e| ...`) and the edit a
/// value makes (`|v| ...`, the same edit as the Properties row).
macro_rules! emitter {
    ($name:literal, $ty:expr, |$e:ident| $get:expr, |$v:ident| $edit:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_emitter,
            get: |scene, target| emitter(scene, target).map(|$e| $get),
            set: |_scene, target, $v| emitter_command(target, $edit?),
        }
    };
}

/// A number setting: `$field` read, `$edit` made.
macro_rules! number {
    ($name:literal, $ty:expr, $field:ident, $edit:path) => {
        emitter!($name, $ty, |e| ChannelValue::Float(e.$field), |v| float(v)
            .map($edit))
    };
}

/// One axis of the emitter shape's size, metres in the emitter's space.
macro_rules! extent_axis {
    ($name:literal, $k:literal) => {
        Channel {
            name: $name,
            ty: ChannelType::Distance,
            applies: is_emitter,
            get: |scene, target| emitter(scene, target).map(|e| ChannelValue::Float(e.extent[$k])),
            set: |scene, target, v| {
                let mut extent = emitter(scene, target).ok_or(NOT_AN_EMITTER)?.extent;
                extent[$k] = float(v)?;
                emitter_command(target, EmitterEdit::Extent(extent))
            },
        }
    };
}

/// The emitter's channels, in panel order.
pub(crate) static EMITTER: &[Channel] = &[
    emitter!(
        "emitterEnable",
        ChannelType::Bool,
        |e| ChannelValue::Bool(e.enabled),
        |v| boolean(v).map(EmitterEdit::Enabled)
    ),
    emitter!(
        "emitterShape",
        ChannelType::Enum(SHAPE_WORDS),
        |e| ChannelValue::Enum(index_of(&EmitterShape::ALL, e.shape)),
        |v| pick(&EmitterShape::ALL, v).map(EmitterEdit::Shape)
    ),
    extent_axis!("emitterSizeX", 0),
    extent_axis!("emitterSizeY", 1),
    extent_axis!("emitterSizeZ", 2),
    number!(
        "emitterMinImpulse",
        ChannelType::Float,
        min_impulse,
        EmitterEdit::MinImpulse
    ),
    number!(
        "emitterCrestFoam",
        ChannelType::Float,
        crest_foam,
        EmitterEdit::CrestFoam
    ),
    number!("emitterRate", ChannelType::Float, rate, EmitterEdit::Rate),
    emitter!(
        "emitterBurst",
        ChannelType::Int,
        |e| ChannelValue::Int(i64::from(e.burst)),
        |v| whole(v).map(EmitterEdit::Burst)
    ),
    number!(
        "emitterSpeed",
        ChannelType::Float,
        speed,
        EmitterEdit::Speed
    ),
    number!(
        "emitterSpeedRandom",
        ChannelType::Percent,
        speed_random,
        EmitterEdit::SpeedRandom
    ),
    number!(
        "emitterSpread",
        ChannelType::Float,
        spread,
        EmitterEdit::Spread
    ),
    number!(
        "emitterInherit",
        ChannelType::Percent,
        inherit,
        EmitterEdit::Inherit
    ),
    number!(
        "emitterLifetime",
        ChannelType::Float,
        lifetime,
        EmitterEdit::Lifetime
    ),
    number!(
        "emitterLifetimeRandom",
        ChannelType::Percent,
        lifetime_random,
        EmitterEdit::LifetimeRandom
    ),
    number!(
        "emitterParticleSize",
        ChannelType::Float,
        size,
        EmitterEdit::Size
    ),
    number!(
        "emitterSizeRandom",
        ChannelType::Percent,
        size_random,
        EmitterEdit::SizeRandom
    ),
    number!("emitterSpin", ChannelType::Float, spin, EmitterEdit::Spin),
    emitter!(
        "emitterRandomRotation",
        ChannelType::Bool,
        |e| ChannelValue::Bool(e.random_rotation),
        |v| boolean(v).map(EmitterEdit::RandomRotation)
    ),
];

/// Applies an emitter edit straight to `items` with no undo step (posing
/// keys); refuses what the undoable edit refuses.
pub(crate) fn pose(scene: &mut Scene, items: &[u64], edit: &EmitterEdit) -> Result<()> {
    edit.check()?;
    for &id in items {
        let emitter = scene
            .item_mut(id)
            .and_then(|i| i.particle_emitter_mut())
            .ok_or(NOT_AN_EMITTER)?;
        edit.apply(emitter);
    }
    Ok(())
}

const NOT_AN_EMITTER: &str = "Not a Particle Emitter";

fn emitter(scene: &Scene, target: Target) -> Option<&ParticleEmitter> {
    scene.item(item_id(target)?)?.particle_emitter()
}

fn is_emitter(scene: &Scene, target: Target) -> bool {
    emitter(scene, target).is_some()
}

fn emitter_command(target: Target, edit: EmitterEdit) -> Result<Command> {
    let item = item_id(target).ok_or(NOT_AN_EMITTER)?;
    Ok(Command::Physics(PhysicsCommand::Particles(
        ParticleCommand::EditEmitter {
            items: vec![item],
            edit,
        },
    )))
}
