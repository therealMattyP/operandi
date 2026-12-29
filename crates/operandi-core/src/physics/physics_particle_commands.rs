//! The particle commands (physics stage 4, core side): adding a particle
//! system with its first emitter, adding more emitters, editing either,
//! and putting a Replicator on the particles. They run as
//! `operandi.physics.particles.*` and `operandi.physics.emitter.*` lines,
//! like the other physics commands.
//!
//! The names are Operandi's own placeholders (docs/COMMAND_NAMES.md);
//! placement and defaults are *provisional* (PHYS-Q13).
use glam::DVec3;
use serde_json::{Map, Value, json};

use crate::physics_commands::{PhysicsCommand, boolean, id_arg, number, text, vector};
use crate::physics_particles::{EmitterEdit, EmitterShape, SystemEdit};
use crate::replicator::{Variant, VariantPick};
use crate::scene::Transform;
use crate::{Command, Editor, Result};

type Args = Map<String, Value>;

/// An undoable particle edit (`PhysicsCommand::Particles`).
#[derive(Clone, Debug, PartialEq)]
pub enum ParticleCommand {
    /// Adds a Particles item and an emitter of `shape` at `at` (world),
    /// axis up; a Surface emitter emits from `surface`. Adds a Dynamics
    /// Solver when the scene has none, and selects the Particles item.
    Add {
        shape: EmitterShape,
        at: DVec3,
        surface: Option<u64>,
    },
    /// Adds an emitter feeding `system` (the first Particles item when
    /// `None`) and selects it.
    AddEmitter {
        shape: EmitterShape,
        at: DVec3,
        surface: Option<u64>,
        system: Option<u64>,
    },
    EditSystem {
        items: Vec<u64>,
        edit: SystemEdit,
    },
    EditEmitter {
        items: Vec<u64>,
        edit: EmitterEdit,
    },
    /// A Replicator whose points are `system`'s particles and whose
    /// prototypes are `prototypes` (each particle picks one); sets the
    /// system's Prototypes to their number and selects the Replicator.
    Replicate {
        system: u64,
        prototypes: Vec<u64>,
    },
}

const NOT_PARTICLES: &str = "Select Particles items";
const NOT_AN_EMITTER: &str = "Select Particle Emitters";

impl Editor {
    pub(crate) fn physics_particles(&mut self, cmd: ParticleCommand) -> Result<()> {
        match cmd {
            ParticleCommand::Add { shape, at, surface } => {
                self.check_new_emitter(shape, at, surface)?;
                let before = self.scene.clone();
                if self.scene.dynamics_solvers().next().is_none() {
                    self.scene.add_dynamics_solver()?;
                }
                let system = self.scene.add_particles()?;
                let emitter = self
                    .scene
                    .add_particle_emitter(shape, placed(at), Some(system))?;
                self.set_surface(emitter, surface);
                self.scene.select_item(Some(system));
                self.record("Add Particles".into(), before);
                Ok(())
            }
            ParticleCommand::AddEmitter {
                shape,
                at,
                surface,
                system,
            } => {
                self.check_new_emitter(shape, at, surface)?;
                if let Some(id) = system
                    && !self.scene.item(id).is_some_and(|i| i.is_particles())
                {
                    return Err(format!("Item {id} isn't a Particles item"));
                }
                if system.is_none() && self.scene.particle_systems().next().is_none() {
                    return Err("Add Particles first: an emitter needs a Particles item".into());
                }
                let before = self.scene.clone();
                let emitter = self.scene.add_particle_emitter(shape, placed(at), system)?;
                self.set_surface(emitter, surface);
                self.scene.select_item(Some(emitter));
                self.record("Add Particle Emitter".into(), before);
                Ok(())
            }
            ParticleCommand::EditSystem { items, edit } => {
                edit.check()?;
                if let SystemEdit::Solver(Some(id)) = edit
                    && self
                        .scene
                        .item(id)
                        .and_then(|i| i.dynamics_solver())
                        .is_none()
                {
                    return Err("That item isn't a Dynamics Solver".into());
                }
                let items: Vec<u64> = items
                    .into_iter()
                    .filter(|&id| self.scene.item(id).is_some_and(|i| i.is_particles()))
                    .collect();
                if items.is_empty() {
                    return Err(NOT_PARTICLES.into());
                }
                let before = self.scene.clone();
                for id in items {
                    if let Some(s) = self.scene.item_mut(id).and_then(|i| i.particles_mut()) {
                        edit.apply(s);
                    }
                }
                self.record(edit.label().into(), before);
                Ok(())
            }
            ParticleCommand::EditEmitter { items, edit } => {
                edit.check()?;
                self.check_emitter_edit(&edit)?;
                let items: Vec<u64> = items
                    .into_iter()
                    .filter(|&id| self.scene.item(id).is_some_and(|i| i.is_particle_emitter()))
                    .collect();
                if items.is_empty() {
                    return Err(NOT_AN_EMITTER.into());
                }
                let before = self.scene.clone();
                for id in items {
                    if let Some(e) = self
                        .scene
                        .item_mut(id)
                        .and_then(|i| i.particle_emitter_mut())
                    {
                        edit.apply(e);
                    }
                }
                self.record(edit.label().into(), before);
                Ok(())
            }
            ParticleCommand::Replicate { system, prototypes } => {
                self.physics_replicate(system, &prototypes)
            }
        }
    }

    fn check_new_emitter(
        &self,
        shape: EmitterShape,
        at: DVec3,
        surface: Option<u64>,
    ) -> Result<()> {
        if !at.is_finite() {
            return Err("An emitter's place must be finite".into());
        }
        if shape == EmitterShape::Surface {
            let id = surface.ok_or("Select the mesh a Surface emitter emits from")?;
            self.check_surface(id)?;
        }
        if shape == EmitterShape::Crests {
            let id = surface.ok_or("Select the sea a Water Crests emitter emits from")?;
            self.check_surface(id)?;
        }
        Ok(())
    }

    fn check_surface(&self, id: u64) -> Result<()> {
        if self
            .scene
            .item(id)
            .is_some_and(|i| i.is_mesh() && !i.is_particles())
        {
            Ok(())
        } else {
            Err(format!("Item {id} isn't a mesh item"))
        }
    }

    /// An Event System or the item an Element Values emitter emits from:
    /// a Particles item, a cloth, a Material Body, a Whitewater, a rigid
    /// body or a Dynamics Solver (the adapter says when it doesn't fit the
    /// type).
    fn check_event_source(&self, id: u64) -> Result<()> {
        let fits = |i: &crate::Item| {
            i.is_particles()
                || i.cloth().is_some()
                || i.continuum().is_some()
                || i.whitewater().is_some()
                || i.physics_body().is_some()
                || i.dynamics_solver().is_some()
        };
        if self.scene.item(id).is_some_and(fits) {
            Ok(())
        } else {
            Err(format!(
                "Item {id} isn't a Particles item, cloth, Material Body, Whitewater, body or Dynamics Solver"
            ))
        }
    }

    fn check_emitter_edit(&self, edit: &EmitterEdit) -> Result<()> {
        let particles = |id: u64| {
            if self.scene.item(id).is_some_and(|i| i.is_particles()) {
                Ok(())
            } else {
                Err(format!("Item {id} isn't a Particles item"))
            }
        };
        match edit {
            EmitterEdit::System(Some(id)) => particles(*id),
            EmitterEdit::EventsFrom(Some(id)) => self.check_event_source(*id),
            EmitterEdit::Surface(Some(id)) => self.check_surface(*id),
            EmitterEdit::Start(Some(a)) | EmitterEdit::End(Some(a))
                if i32::try_from(*a).is_err() =>
            {
                Err("That frame is out of range".into())
            }
            _ => Ok(()),
        }
    }

    fn set_surface(&mut self, emitter: u64, surface: Option<u64>) {
        if let Some(e) = self
            .scene
            .item_mut(emitter)
            .and_then(|i| i.particle_emitter_mut())
        {
            e.surface = surface;
        }
    }

    fn physics_replicate(&mut self, system: u64, prototypes: &[u64]) -> Result<()> {
        if !self.scene.item(system).is_some_and(|i| i.is_particles()) {
            return Err("Select a Particles item and the meshes to put on its particles".into());
        }
        let mut meshes: Vec<u64> = Vec::new();
        for &id in prototypes {
            let ok = self
                .scene
                .item(id)
                .is_some_and(|i| i.is_mesh() && !i.is_particles() && i.replicator.is_none());
            if ok && !meshes.contains(&id) {
                meshes.push(id);
            }
        }
        let Some(&first) = meshes.first() else {
            return Err("Select the meshes to put on the particles too".into());
        };
        if meshes.len() > crate::physics_particles::MAX_PROTOTYPES as usize {
            return Err("Too many prototypes".into());
        }
        let before = self.scene.clone();
        let rep_id = self.scene.add_replicator()?;
        let name = self.scene.item(system).map(|i| i.name.clone());
        if let Some(name) = name {
            let free = self.scene.free_name(&format!("{name} (Instancer)"));
            if let Some(item) = self.scene.item_mut(rep_id) {
                item.name = free;
            }
        }
        let rep = self
            .scene
            .item_mut(rep_id)
            .and_then(|i| i.replicator.as_deref_mut())
            .expect("just added");
        rep.point_source = system;
        rep.prototype = first;
        if meshes.len() > 1 {
            rep.variants = meshes
                .iter()
                .map(|&item| Variant {
                    item,
                    ..Variant::default()
                })
                .collect();
            rep.pick = VariantPick::PointMap;
        }
        if let Some(s) = self.scene.item_mut(system).and_then(|i| i.particles_mut()) {
            s.prototypes = meshes.len() as u32;
        }
        self.scene.select_item(Some(rep_id));
        self.record("Replicate on Particles".into(), before);
        Ok(())
    }
}

/// A new emitter's transform: at `at`, its Y axis up.
fn placed(at: DVec3) -> Transform {
    Transform {
        translation: at,
        ..Transform::default()
    }
}

/// The items `item` names, or the selected ones.
fn items_arg(e: &Editor, a: &Args) -> Result<Vec<u64>> {
    match id_arg(a, "item")? {
        Some(id) if e.scene.item(id).is_some() => Ok(vec![id]),
        Some(id) => Err(format!("There is no item {id}")),
        None => Ok(e.scene.picked_items()),
    }
}

fn whole_u32(a: &Args, name: &str) -> Result<u32> {
    let v = number(a)?;
    if v.fract() != 0.0 || v < 0.0 || v > f64::from(u32::MAX) {
        return Err(format!("{name} is a whole number of 0 or more"));
    }
    Ok(v as u32)
}

/// An item id, or none / 0 for "not set".
fn optional_id(a: &Args) -> Result<Option<u64>> {
    if text(a).is_ok_and(|t| ["none", "off", "auto", ""].contains(&t.to_ascii_lowercase().as_str()))
    {
        return Ok(None);
    }
    let v = number(a)?;
    if v.fract() != 0.0 || v < 0.0 {
        return Err("value is an item id, or none".into());
    }
    Ok((v != 0.0).then_some(v as u64))
}

/// A frame, or auto (follow the solver's range).
fn optional_frame(a: &Args) -> Result<Option<i64>> {
    if text(a).is_ok_and(|t| t.eq_ignore_ascii_case("auto")) {
        return Ok(None);
    }
    let v = number(a)?;
    if v.fract() != 0.0 {
        return Err("value is a whole frame, or auto".into());
    }
    Ok(Some(v as i64))
}

fn attr(a: &Args) -> Result<&str> {
    a.get("attr")
        .and_then(Value::as_str)
        .ok_or_else(|| "attr names the setting".to_string())
}

/// `operandi.physics.particles.set attr:<name> value:<v>`'s edit.
fn system_edit(a: &Args) -> Result<SystemEdit> {
    let name = attr(a)?;
    if let Some(edit) = crate::physics_point_values::ColorEdit::from_command(name, a.get("value")) {
        return edit.map(SystemEdit::Color);
    }
    Ok(match name {
        "solver" => SystemEdit::Solver(optional_id(a)?),
        "enable" => SystemEdit::Enabled(boolean(a)?),
        "radius" => SystemEdit::Radius(number(a)?),
        "mass" => SystemEdit::Mass(number(a)?),
        "drag" => SystemEdit::Drag(number(a)?),
        "dragBySize" => SystemEdit::DragBySize(boolean(a)?),
        "gravityScale" => SystemEdit::GravityScale(number(a)?),
        "collide" => SystemEdit::Collide(boolean(a)?),
        "bounce" => SystemEdit::Bounce(number(a)?),
        "friction" => SystemEdit::Friction(number(a)?),
        "roll" => SystemEdit::Roll(boolean(a)?),
        "dieOnHit" => SystemEdit::DieOnHit(boolean(a)?),
        "keepApart" => SystemEdit::KeepApart(boolean(a)?),
        "pushBodies" => SystemEdit::PushBodies(boolean(a)?),
        "displaySize" => SystemEdit::DisplaySize(number(a)?),
        "maxParticles" => SystemEdit::MaxParticles(whole_u32(a, "maxParticles")?),
        "prototypes" => SystemEdit::Prototypes(whole_u32(a, "prototypes")?),
        "seed" => SystemEdit::Seed(whole_u32(a, "seed")?),
        other => return Err(format!("Unknown particles setting {other}")),
    })
}

const SHAPES: &str =
    "type is point, sphere, box, disc, surface, impacts, hits, deaths, breaks or elements";

fn shape_word(v: &str) -> Result<EmitterShape> {
    EmitterShape::from_word(v).ok_or_else(|| SHAPES.to_string())
}

/// `operandi.physics.emitter.set attr:<name> value:<v>`'s edit.
fn emitter_edit(a: &Args) -> Result<EmitterEdit> {
    Ok(match attr(a)? {
        "system" => EmitterEdit::System(optional_id(a)?),
        "enable" => EmitterEdit::Enabled(boolean(a)?),
        "type" => EmitterEdit::Shape(shape_word(&text(a)?)?),
        "size" => EmitterEdit::Extent(vector(a)?.to_array()),
        "surface" => EmitterEdit::Surface(optional_id(a)?),
        "eventSystem" => EmitterEdit::EventsFrom(optional_id(a)?),
        "byValue" => EmitterEdit::ByValue(match text(a)?.trim() {
            "" | "none" => None,
            name => Some(name.to_string()),
        }),
        "inheritValues" => EmitterEdit::InheritValues(boolean(a)?),
        "minImpulse" => EmitterEdit::MinImpulse(number(a)?),
        "crestFoam" => EmitterEdit::CrestFoam(number(a)?),
        "rate" => EmitterEdit::Rate(number(a)?),
        "burst" => EmitterEdit::Burst(whole_u32(a, "burst")?),
        "start" => EmitterEdit::Start(optional_frame(a)?),
        "end" => EmitterEdit::End(optional_frame(a)?),
        "speed" => EmitterEdit::Speed(number(a)?),
        "speedRandom" => EmitterEdit::SpeedRandom(number(a)?),
        "spread" => EmitterEdit::Spread(number(a)?),
        "inherit" => EmitterEdit::Inherit(number(a)?),
        "lifetime" => EmitterEdit::Lifetime(number(a)?),
        "lifetimeRandom" => EmitterEdit::LifetimeRandom(number(a)?),
        "particleSize" => EmitterEdit::Size(number(a)?),
        "sizeRandom" => EmitterEdit::SizeRandom(number(a)?),
        "spin" => EmitterEdit::Spin(number(a)?),
        "randomRotation" => EmitterEdit::RandomRotation(boolean(a)?),
        "value" => {
            let (name, v) = crate::physics_values::args(a)?;
            EmitterEdit::Value(name, v)
        }
        other => return Err(format!("Unknown emitter setting {other}")),
    })
}

/// Where a new emitter goes and what it emits from: `position` when
/// given, else the middle of the selected items, else the origin. A
/// Surface emitter takes the selected mesh (or `surface:`).
fn place(e: &Editor, a: &Args, shape: EmitterShape) -> Result<(DVec3, Option<u64>)> {
    let surface = match id_arg(a, "surface")? {
        Some(id) => Some(id),
        None if matches!(shape, EmitterShape::Surface | EmitterShape::Crests) => {
            e.scene.picked_items().into_iter().find(|&id| {
                e.scene
                    .item(id)
                    .is_some_and(|i| i.is_mesh() && !i.is_particles())
            })
        }
        None => None,
    };
    if a.contains_key("position") {
        let mut only = Args::new();
        only.insert("value".into(), a["position"].clone());
        return Ok((vector(&only)?, surface));
    }
    let points: Vec<DVec3> = e
        .scene
        .picked_items()
        .iter()
        .filter_map(|&id| e.scene.world_matrix(id).ok())
        .map(|m| m.w_axis.truncate())
        .collect();
    if points.is_empty() {
        return Ok((DVec3::ZERO, surface));
    }
    Ok((points.iter().sum::<DVec3>() / points.len() as f64, surface))
}

fn shape_arg(a: &Args) -> Result<EmitterShape> {
    match a.get("type") {
        None | Some(Value::Null) => Ok(EmitterShape::Point),
        Some(v) => shape_word(v.as_str().unwrap_or_default()),
    }
}

/// The handler of `operandi.physics.particles.*` and
/// `operandi.physics.emitter.*`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let cmd = match name {
        "operandi.physics.particles.add" => {
            let shape = shape_arg(a)?;
            let (at, surface) = place(e, a, shape)?;
            ParticleCommand::Add { shape, at, surface }
        }
        "operandi.physics.emitter.add" => {
            let shape = shape_arg(a)?;
            let (at, surface) = place(e, a, shape)?;
            let system = match id_arg(a, "system")? {
                Some(id) => Some(id),
                None => e
                    .scene
                    .picked_items()
                    .into_iter()
                    .find(|&id| e.scene.item(id).is_some_and(|i| i.is_particles())),
            };
            ParticleCommand::AddEmitter {
                shape,
                at,
                surface,
                system,
            }
        }
        "operandi.physics.particles.set" => ParticleCommand::EditSystem {
            items: items_arg(e, a)?,
            edit: system_edit(a)?,
        },
        "operandi.physics.emitter.set" => ParticleCommand::EditEmitter {
            items: items_arg(e, a)?,
            edit: emitter_edit(a)?,
        },
        "operandi.physics.particles.replicate" => {
            let picked = e.scene.picked_items();
            let system = match id_arg(a, "item")? {
                Some(id) => id,
                None => picked
                    .iter()
                    .copied()
                    .find(|&id| e.scene.item(id).is_some_and(|i| i.is_particles()))
                    .ok_or("Select a Particles item and the meshes to put on its particles")?,
            };
            ParticleCommand::Replicate {
                system,
                prototypes: picked.into_iter().filter(|&id| id != system).collect(),
            }
        }
        _ => return Err(format!("Unknown physics command {name}")),
    };
    Ok(Some(Command::Physics(PhysicsCommand::Particles(cmd))))
}

/// The Particles items and emitters for `operandi.physics.query`, with
/// how many particles each system shows at the current frame.
pub fn query(e: &Editor) -> (Vec<Value>, Vec<Value>) {
    let systems = e
        .scene
        .particle_systems()
        .map(|item| {
            let s = item.particles().expect("filtered");
            let shown = e
                .scene
                .particle_points
                .get(item.id)
                .map_or(0, |p| p.data.len());
            json!({
                "item": item.id,
                "name": item.name,
                "enable": s.enabled,
                "solver": e.scene.solver_of_particles(item),
                "radius": s.radius,
                "mass": s.mass,
                "drag": s.drag,
                "dragBySize": s.drag_by_size,
                "gravityScale": s.gravity_scale,
                "collide": s.collide,
                "bounce": s.bounce,
                "friction": s.friction,
                "roll": s.roll,
                "dieOnHit": s.die_on_hit,
                "keepApart": s.keep_apart,
                "pushBodies": s.push_bodies,
                "displaySize": s.display_size,
                "colorBy": s.color_by,
                "maxParticles": s.max_particles,
                "prototypes": s.prototypes,
                "seed": s.seed,
                "particles": shown,
            })
        })
        .collect();
    let emitters = e
        .scene
        .particle_emitters()
        .map(|item| {
            let m = item.particle_emitter().expect("filtered");
            let p = item.transform.translation;
            json!({
                "item": item.id,
                "name": item.name,
                "enable": m.enabled,
                "system": e.scene.system_of_emitter(item),
                "type": m.shape.word(),
                "position": [p.x, p.y, p.z],
                "size": m.extent,
                "surface": m.surface,
                "eventSystem": m.events_from,
                "byValue": m.by_value,
                "inheritValues": m.inherit_values,
                "minImpulse": m.min_impulse,
                "crestFoam": m.crest_foam,
                "rate": m.rate,
                "burst": m.burst,
                "start": m.start,
                "end": m.end,
                "speed": m.speed,
                "speedRandom": m.speed_random,
                "spread": m.spread,
                "inherit": m.inherit,
                "lifetime": m.lifetime,
                "lifetimeRandom": m.lifetime_random,
                "particleSize": m.size,
                "sizeRandom": m.size_random,
                "spin": m.spin,
                "randomRotation": m.random_rotation,
                "values": m.values,
            })
        })
        .collect();
    (systems, emitters)
}
