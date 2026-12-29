//! `item.channel` table for a Particles item (the particle system: size,
//! mass, drag, collisions). Built like the solver's (physics_channels.rs):
//! each set is the Properties row's `ParticleCommand::EditSystem`, one undo
//! step with the same range checks; posing applies the same edit with no
//! undo. Keyed values are read at the solver's start frame.
//!
//! Left out: the solver link (an item reference) and the simulation values
//! (named by the user). Names are Operandi's own and *provisional*
//! (PHYS-Q24), prefixed `particles`.
use super::physics_channels::{boolean, float, item_id, whole};
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::physics_commands::PhysicsCommand;
use crate::physics_particle_commands::ParticleCommand;
use crate::physics_particles::{ParticleSystem, SystemEdit};
use crate::{Command, Scene};

/// A Particles channel: how it reads the system (`|x| ...`) and the edit a
/// value makes (`|v| ...`, the same edit as the Properties row).
macro_rules! particles {
    ($name:literal, $ty:expr, |$x:ident| $get:expr, |$v:ident| $edit:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_particles,
            get: |scene, target| particles(scene, target).map(|$x| $get),
            set: |_scene, target, $v| particles_command(target, $edit?),
        }
    };
}

/// The Particles item's channels, in panel order.
pub(crate) static PARTICLES: &[Channel] = &[
    particles!(
        "particlesEnable",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.enabled),
        |v| boolean(v).map(SystemEdit::Enabled)
    ),
    particles!(
        "particlesRadius",
        ChannelType::Distance,
        |x| ChannelValue::Float(x.radius),
        |v| float(v).map(SystemEdit::Radius)
    ),
    particles!(
        "particlesMass",
        ChannelType::Float,
        |x| ChannelValue::Float(x.mass),
        |v| float(v).map(SystemEdit::Mass)
    ),
    particles!(
        "particlesDrag",
        ChannelType::Float,
        |x| ChannelValue::Float(x.drag),
        |v| float(v).map(SystemEdit::Drag)
    ),
    particles!(
        "particlesDragBySize",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.drag_by_size),
        |v| boolean(v).map(SystemEdit::DragBySize)
    ),
    particles!(
        "particlesGravityScale",
        ChannelType::Float,
        |x| ChannelValue::Float(x.gravity_scale),
        |v| float(v).map(SystemEdit::GravityScale)
    ),
    particles!(
        "particlesCollide",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.collide),
        |v| boolean(v).map(SystemEdit::Collide)
    ),
    particles!(
        "particlesBounce",
        ChannelType::Percent,
        |x| ChannelValue::Float(x.bounce),
        |v| float(v).map(SystemEdit::Bounce)
    ),
    particles!(
        "particlesFriction",
        ChannelType::Float,
        |x| ChannelValue::Float(x.friction),
        |v| float(v).map(SystemEdit::Friction)
    ),
    particles!(
        "particlesRoll",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.roll),
        |v| boolean(v).map(SystemEdit::Roll)
    ),
    particles!(
        "particlesDieOnHit",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.die_on_hit),
        |v| boolean(v).map(SystemEdit::DieOnHit)
    ),
    particles!(
        "particlesKeepApart",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.keep_apart),
        |v| boolean(v).map(SystemEdit::KeepApart)
    ),
    particles!(
        "particlesPushBodies",
        ChannelType::Bool,
        |x| ChannelValue::Bool(x.push_bodies),
        |v| boolean(v).map(SystemEdit::PushBodies)
    ),
    particles!(
        "particlesMaxCount",
        ChannelType::Int,
        |x| ChannelValue::Int(i64::from(x.max_particles)),
        |v| whole(v).map(SystemEdit::MaxParticles)
    ),
    particles!(
        "particlesPrototypes",
        ChannelType::Int,
        |x| ChannelValue::Int(i64::from(x.prototypes)),
        |v| whole(v).map(SystemEdit::Prototypes)
    ),
    particles!(
        "particlesSeed",
        ChannelType::Int,
        |x| ChannelValue::Int(i64::from(x.seed)),
        |v| whole(v).map(SystemEdit::Seed)
    ),
];

/// Applies a Particles edit straight to `items` with no undo step
/// (posing keys); refuses what the undoable edit refuses.
pub(crate) fn pose(scene: &mut Scene, items: &[u64], edit: &SystemEdit) -> Result<()> {
    for &id in items {
        let x = scene
            .item_mut(id)
            .and_then(|i| i.particles_mut())
            .ok_or(NOT_PARTICLES)?;
        edit.check()?;
        edit.apply(x);
    }
    Ok(())
}

const NOT_PARTICLES: &str = "Not a Particles item";

fn particles(scene: &Scene, target: Target) -> Option<&ParticleSystem> {
    scene.item(item_id(target)?)?.particles()
}

fn is_particles(scene: &Scene, target: Target) -> bool {
    particles(scene, target).is_some()
}

fn particles_command(target: Target, edit: SystemEdit) -> Result<Command> {
    let item = item_id(target).ok_or(NOT_PARTICLES)?;
    Ok(Command::Physics(PhysicsCommand::Particles(
        ParticleCommand::EditSystem {
            items: vec![item],
            edit,
        },
    )))
}
