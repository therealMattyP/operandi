//! `item.channel` tables for physics items (pilot: the Dynamics Solver and
//! the Dynamics Force; bodies and emitters in their own files). Their
//! settings become channels like a light's:
//! they hold keys (animation.rs), show in the Channels list, can be mapped
//! on a Schematic item node with a typed port (rig_port_types.rs), and
//! scripts read and set them by name.
//!
//! Every set is the edit the item's Properties rows already make
//! (`PhysicsCommand::EditSolver`, `ForceCommand::Edit`), so one undo step
//! with the same range checks; posing applies the same edit straight to
//! the item ([`pose`], no undo).
//!
//! What a key changes over time: the simulation reads its setup at the
//! solver's start frame (physics_adapter.rs), so a keyed solver setting
//! takes the value it has there. A keyed force strength is read on every
//! frame of the range (physics_force_adapter.rs, `ForceTrack`).
//!
//! Left out for now: the solver's start and end frames (they can follow
//! the scene's range, which a number can't say) and a force's body list
//! (a list, not a value). Channel names are Operandi's own and
//! *provisional* (PHYS-Q01), prefixed by the block so a later body or
//! cloth channel on the same mesh can't clash with them.
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::physics::physics_surface_commands::SurfaceCommand;
use crate::physics_cloth_commands::ClothCommand;
use crate::physics_commands::PhysicsCommand;
use crate::physics_constraint_commands::ConstraintCommand;
use crate::physics_continua_commands::ContinuumCommand;
use crate::physics_force_commands::ForceCommand;
use crate::physics_forces::{FalloffCurve, FalloffKind, ForceEdit, ForceType, PhysicsForce};
use crate::physics_items::{DynamicsSolver, SolverCompute, SolverEdit, SolverMethod};
use crate::physics_particle_commands::ParticleCommand;
use crate::physics_smoke_commands::SmokeCommand;
use crate::{Command, Scene};

/// The words of each choice, in the order of its `ALL` (checked by a test).
pub(crate) const METHOD_WORDS: &[&str] = &["rapier", "avbd"];
pub(crate) const COMPUTE_WORDS: &[&str] = &["cpu", "gpu"];
pub(crate) const FORCE_TYPE_WORDS: &[&str] = &[
    "directional",
    "wind",
    "radial",
    "newton",
    "drag",
    "vortex",
    "turbulence",
    "surface",
    "flow",
    "water",
];
pub(crate) const FALLOFF_WORDS: &[&str] = &["none", "sphere", "box", "cylinder", "linear"];
pub(crate) const CURVE_WORDS: &[&str] = &["linear", "easeIn", "easeOut", "smooth"];

/// A solver channel: how it reads the solver (`|s| ...`) and the edit a
/// value makes (`|v| ...`, the same edit as the Properties row).
macro_rules! solver {
    ($name:literal, $ty:expr, |$s:ident| $get:expr, |$v:ident| $edit:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_solver,
            get: |scene, target| solver(scene, target).map(|$s| $get),
            set: |_scene, target, $v| solver_command(target, $edit?),
        }
    };
}

/// One axis of the solver's gravity, m/s².
macro_rules! gravity_axis {
    ($name:literal, $k:literal) => {
        Channel {
            name: $name,
            ty: ChannelType::Float,
            applies: is_solver,
            get: |scene, target| solver(scene, target).map(|s| ChannelValue::Float(s.gravity[$k])),
            set: |scene, target, v| {
                let mut gravity = solver(scene, target).ok_or(NOT_A_SOLVER)?.gravity;
                gravity[$k] = float(v)?;
                solver_command(target, SolverEdit::Gravity(gravity))
            },
        }
    };
}

/// A force channel, like [`solver!`].
macro_rules! force {
    ($name:literal, $ty:expr, |$f:ident| $get:expr, |$v:ident| $edit:expr) => {
        Channel {
            name: $name,
            ty: $ty,
            applies: is_force,
            get: |scene, target| force(scene, target).map(|$f| $get),
            set: |_scene, target, $v| force_command(target, $edit?),
        }
    };
}

/// One axis of a force's falloff size, metres in the item's space.
macro_rules! falloff_axis {
    ($name:literal, $k:literal) => {
        Channel {
            name: $name,
            ty: ChannelType::Distance,
            applies: is_force,
            get: |scene, target| {
                force(scene, target).map(|f| ChannelValue::Float(f.falloff_size[$k]))
            },
            set: |scene, target, v| {
                let mut size = force(scene, target).ok_or(NOT_A_FORCE)?.falloff_size;
                size[$k] = float(v)?;
                force_command(target, ForceEdit::FalloffSize(size))
            },
        }
    };
}

/// The Dynamics Solver's channels, in panel order.
pub(crate) static SOLVER: &[Channel] = &[
    solver!(
        "solverEnable",
        ChannelType::Bool,
        |s| ChannelValue::Bool(s.enabled),
        |v| { boolean(v).map(SolverEdit::Enabled) }
    ),
    solver!(
        "solverSubsteps",
        ChannelType::Int,
        |s| ChannelValue::Int(i64::from(s.substeps)),
        |v| { whole(v).map(SolverEdit::Substeps) }
    ),
    solver!(
        "solverIterations",
        ChannelType::Int,
        |s| ChannelValue::Int(i64::from(s.iterations)),
        |v| whole(v).map(SolverEdit::Iterations)
    ),
    gravity_axis!("solverGravityX", 0),
    gravity_axis!("solverGravityY", 1),
    gravity_axis!("solverGravityZ", 2),
    solver!(
        "solverSeed",
        ChannelType::Int,
        |s| ChannelValue::Int(i64::try_from(s.seed).unwrap_or(i64::MAX)),
        |v| whole(v).map(|n| SolverEdit::Seed(u64::from(n)))
    ),
    solver!(
        "solverCheckpoint",
        ChannelType::Int,
        |s| ChannelValue::Int(i64::from(s.checkpoint_interval)),
        |v| whole(v).map(SolverEdit::CheckpointInterval)
    ),
    solver!(
        "solverMethod",
        ChannelType::Enum(METHOD_WORDS),
        |s| ChannelValue::Enum(index_of(&SolverMethod::ALL, s.method)),
        |v| pick(&SolverMethod::ALL, v).map(SolverEdit::Method)
    ),
    solver!(
        "solverTimeScale",
        ChannelType::Float,
        |s| ChannelValue::Float(s.time_scale),
        |v| float(v).map(SolverEdit::TimeScale)
    ),
    solver!(
        "solverCompute",
        ChannelType::Enum(COMPUTE_WORDS),
        |s| ChannelValue::Enum(index_of(&SolverCompute::ALL, s.compute)),
        |v| pick(&SolverCompute::ALL, v).map(SolverEdit::Compute)
    ),
];

/// The Dynamics Force's channels, in panel order.
pub(crate) static FORCE: &[Channel] = &[
    force!(
        "forceType",
        ChannelType::Enum(FORCE_TYPE_WORDS),
        |f| ChannelValue::Enum(index_of(&ForceType::ALL, f.kind)),
        |v| pick(&ForceType::ALL, v).map(ForceEdit::Kind)
    ),
    force!(
        "forceStrength",
        ChannelType::Float,
        |f| ChannelValue::Float(f.strength),
        |v| { float(v).map(ForceEdit::Strength) }
    ),
    force!(
        "forceIgnoreMass",
        ChannelType::Bool,
        |f| ChannelValue::Bool(f.per_mass),
        |v| { boolean(v).map(ForceEdit::PerMass) }
    ),
    force!(
        "forceSpeed",
        ChannelType::Float,
        |f| ChannelValue::Float(f.speed),
        |v| { float(v).map(ForceEdit::Speed) }
    ),
    force!(
        "forceSoftening",
        ChannelType::Distance,
        |f| ChannelValue::Float(f.softening),
        |v| { float(v).map(ForceEdit::Softening) }
    ),
    force!(
        "forceSpinDrag",
        ChannelType::Float,
        |f| ChannelValue::Float(f.spin_drag),
        |v| { float(v).map(ForceEdit::SpinDrag) }
    ),
    force!(
        "forceInward",
        ChannelType::Percent,
        |f| ChannelValue::Float(f.inward),
        |v| { float(v).map(ForceEdit::Inward) }
    ),
    force!(
        "forceFrequency",
        ChannelType::Float,
        |f| ChannelValue::Float(f.frequency),
        |v| { float(v).map(ForceEdit::Frequency) }
    ),
    force!(
        "forceOctaves",
        ChannelType::Int,
        |f| ChannelValue::Int(i64::from(f.octaves)),
        |v| { whole(v).map(ForceEdit::Octaves) }
    ),
    force!(
        "forceSeed",
        ChannelType::Int,
        |f| ChannelValue::Int(i64::from(f.seed)),
        |v| { whole(v).map(ForceEdit::Seed) }
    ),
    force!(
        "forceWaterDensity",
        ChannelType::Float,
        |f| ChannelValue::Float(f.water_density),
        |v| { float(v).map(ForceEdit::WaterDensity) }
    ),
    force!(
        "forceWaterDrag",
        ChannelType::Float,
        |f| ChannelValue::Float(f.water_drag),
        |v| { float(v).map(ForceEdit::WaterDrag) }
    ),
    force!(
        "forceFalloff",
        ChannelType::Enum(FALLOFF_WORDS),
        |f| ChannelValue::Enum(index_of(&FalloffKind::ALL, f.falloff)),
        |v| pick(&FalloffKind::ALL, v).map(ForceEdit::Falloff)
    ),
    falloff_axis!("forceFalloffSizeX", 0),
    falloff_axis!("forceFalloffSizeY", 1),
    falloff_axis!("forceFalloffSizeZ", 2),
    force!(
        "forceCurve",
        ChannelType::Enum(CURVE_WORDS),
        |f| ChannelValue::Enum(index_of(&FalloffCurve::ALL, f.curve)),
        |v| pick(&FalloffCurve::ALL, v).map(ForceEdit::Curve)
    ),
    force!(
        "forceInvert",
        ChannelType::Bool,
        |f| ChannelValue::Bool(f.invert),
        |v| { boolean(v).map(ForceEdit::Invert) }
    ),
    force!(
        "forceEnable",
        ChannelType::Bool,
        |f| ChannelValue::Bool(f.enabled),
        |v| { boolean(v).map(ForceEdit::Enabled) }
    ),
];

/// Applies a physics channel's command straight to the scene, with no
/// undo step (posing keys, animation.rs). The same checks as the undoable
/// edit: a value out of range is refused and changes nothing.
pub(crate) fn pose(scene: &mut Scene, command: PhysicsCommand) -> Result<()> {
    match command {
        PhysicsCommand::EditSolver { item, edit } => {
            edit.check()?;
            let solver = scene
                .item_mut(item)
                .and_then(|i| i.dynamics_solver_mut())
                .ok_or(NOT_A_SOLVER)?;
            edit.apply(solver);
            Ok(())
        }
        PhysicsCommand::Force(ForceCommand::Edit { items, edit }) => {
            edit.check()?;
            for id in items {
                let force = scene
                    .item_mut(id)
                    .and_then(|i| i.physics_force_mut())
                    .ok_or(NOT_A_FORCE)?;
                edit.apply(force);
            }
            Ok(())
        }
        PhysicsCommand::EditBody { items, edit } => {
            super::physics_body_channels::pose(scene, &items, &edit)
        }
        PhysicsCommand::Particles(ParticleCommand::EditEmitter { items, edit }) => {
            super::physics_emitter_channels::pose(scene, &items, &edit)
        }
        PhysicsCommand::Particles(ParticleCommand::EditSystem { items, edit }) => {
            super::physics_particles_channels::pose(scene, &items, &edit)
        }
        PhysicsCommand::Constraint(ConstraintCommand::Edit { items, edit }) => {
            super::physics_constraint_channels::pose(scene, &items, &edit)
        }
        PhysicsCommand::Cloth(ClothCommand::Edit { items, edit }) => {
            super::physics_cloth_channels::pose(scene, &items, &edit)
        }
        PhysicsCommand::Continuum(ContinuumCommand::Edit { items, edit }) => {
            super::physics_continuum_channels::pose(scene, &items, &edit)
        }
        PhysicsCommand::Smoke(SmokeCommand::EditDomain { items, edit }) => {
            super::physics_smoke_channels::pose(scene, &items, &edit)
        }
        PhysicsCommand::Smoke(SmokeCommand::EditSource { items, edit }) => {
            super::physics_smoke_channels::pose_source(scene, &items, &edit)
        }
        PhysicsCommand::Surface(SurfaceCommand::Edit { items, edit }) => {
            super::physics_surface_channels::pose(scene, &items, &edit)
        }
        _ => Err("This channel can't hold keys yet".into()),
    }
}

/// Whether `command` is one [`pose`] applies (`animation::keyable`).
pub(crate) fn posable(command: &Command) -> bool {
    matches!(
        command,
        Command::Physics(
            PhysicsCommand::EditSolver { .. }
                | PhysicsCommand::Force(ForceCommand::Edit { .. })
                | PhysicsCommand::EditBody { .. }
                | PhysicsCommand::Particles(
                    ParticleCommand::EditEmitter { .. } | ParticleCommand::EditSystem { .. }
                )
                | PhysicsCommand::Constraint(ConstraintCommand::Edit { .. })
                | PhysicsCommand::Cloth(ClothCommand::Edit { .. })
                | PhysicsCommand::Continuum(ContinuumCommand::Edit { .. })
                | PhysicsCommand::Smoke(
                    SmokeCommand::EditDomain { .. } | SmokeCommand::EditSource { .. }
                )
                | PhysicsCommand::Surface(SurfaceCommand::Edit { .. })
        )
    )
}

// ------------------------------------------------------------ helpers

const NOT_A_SOLVER: &str = "Not a Dynamics Solver";
const NOT_A_FORCE: &str = "Not a Dynamics Force";

pub(super) fn item_id(target: Target) -> Option<u64> {
    match target {
        Target::Item(id) => Some(id),
        _ => None,
    }
}

fn solver(scene: &Scene, target: Target) -> Option<&DynamicsSolver> {
    scene.item(item_id(target)?)?.dynamics_solver()
}

fn is_solver(scene: &Scene, target: Target) -> bool {
    solver(scene, target).is_some()
}

fn solver_command(target: Target, edit: SolverEdit) -> Result<Command> {
    let item = item_id(target).ok_or(NOT_A_SOLVER)?;
    Ok(Command::Physics(PhysicsCommand::EditSolver { item, edit }))
}

fn force(scene: &Scene, target: Target) -> Option<&PhysicsForce> {
    scene.item(item_id(target)?)?.physics_force()
}

fn is_force(scene: &Scene, target: Target) -> bool {
    force(scene, target).is_some()
}

fn force_command(target: Target, edit: ForceEdit) -> Result<Command> {
    let item = item_id(target).ok_or(NOT_A_FORCE)?;
    Ok(Command::Physics(PhysicsCommand::Force(
        ForceCommand::Edit {
            items: vec![item],
            edit,
        },
    )))
}

pub(super) fn float(v: ChannelValue) -> Result<f64> {
    match v {
        ChannelValue::Float(f) => Ok(f),
        ChannelValue::Int(i) => Ok(i as f64),
        _ => Err("Expected a number".into()),
    }
}

pub(super) fn whole(v: ChannelValue) -> Result<u32> {
    match v {
        ChannelValue::Int(i) => {
            u32::try_from(i).map_err(|_| "Expected a whole number 0 or more".into())
        }
        _ => Err("Expected a whole number".into()),
    }
}

pub(super) fn boolean(v: ChannelValue) -> Result<bool> {
    match v {
        ChannelValue::Bool(b) => Ok(b),
        _ => Err("Expected true or false".into()),
    }
}

/// The choice at a channel's index.
pub(super) fn pick<T: Copy>(all: &[T], v: ChannelValue) -> Result<T> {
    match v {
        ChannelValue::Enum(i) => all.get(i).copied().ok_or_else(|| "No such choice".into()),
        _ => Err("Expected a choice".into()),
    }
}

/// A choice's index for its channel.
pub(super) fn index_of<T: PartialEq>(all: &[T], value: T) -> usize {
    all.iter().position(|t| *t == value).unwrap_or(0)
}

#[cfg(test)]
#[path = "physics_channels_tests.rs"]
mod tests;
