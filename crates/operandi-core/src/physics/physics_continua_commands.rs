//! The material-body commands (physics stages 8 and 10, core side):
//! making meshes sand, snow, soil or liquid, and editing them. They run as
//! `operandi.physics.continuum.*` lines, like the other physics commands.
//!
//! The names are Operandi's own placeholders (docs/COMMAND_NAMES.md);
//! placement and defaults are *provisional* (PHYS-Q20).
use glam::DVec3;
use serde_json::{Map, Value, json};

use crate::physics_commands::{PhysicsCommand, boolean, id_arg, number, text, vector};
use crate::physics_continua::{
    CONTINUUM_PRESETS, ContinuumEdit, ContinuumKind, ContinuumMethod, ContinuumPreset,
    ContinuumSettings, MeltingEdit, continuum_preset,
};
use crate::physics_items::PhysicsData;
use crate::physics_values::SLEEP;
use crate::{Command, Editor, Result, physics_start_size};

type Args = Map<String, Value>;

/// An undoable material-body edit (`PhysicsCommand::Continuum`).
#[derive(Clone, Debug, PartialEq)]
pub enum ContinuumCommand {
    /// Makes mesh items material bodies of `kind` (adds a Dynamics Solver
    /// when the scene has none). A mesh that already is one changes kind.
    Make {
        items: Vec<u64>,
        kind: ContinuumKind,
    },
    /// Takes the material block off.
    Remove { items: Vec<u64> },
    Edit {
        items: Vec<u64>,
        edit: ContinuumEdit,
    },
}

const NOT_CONTINUUM: &str = "Select sand, snow, soil or liquid meshes";

impl Editor {
    pub(crate) fn physics_continuum(&mut self, cmd: ContinuumCommand) -> Result<()> {
        match cmd {
            ContinuumCommand::Make { items, kind } => {
                let items: Vec<u64> = items
                    .into_iter()
                    .filter(|&id| {
                        self.scene.item(id).is_some_and(|i| {
                            i.can_be_cloth() && (i.common.physics.is_none() || i.is_continuum())
                        })
                    })
                    .collect();
                if items.is_empty() {
                    return Err(format!(
                        "Select the meshes to make {} (meshes without other physics)",
                        kind.word()
                    ));
                }
                if let Some(id) = items
                    .iter()
                    .find(|&&id| self.scene.item(id).is_some_and(|i| i.mesh.faces.is_empty()))
                {
                    let name = &self.scene.item(*id).expect("checked").name;
                    return Err(format!("{name} has no polygons to fill"));
                }
                let before = self.scene.clone();
                if self.scene.dynamics_solvers().next().is_none() {
                    self.scene.add_dynamics_solver()?;
                }
                for id in items {
                    // As fine as the mesh is big (physics_start_size.rs).
                    let start = (self.scene.item(id))
                        .and_then(|i| self.scene.mesh_world_size(i))
                        .and_then(|size| physics_start_size::material(kind, size));
                    let restart = self.start_size_for_type(id, kind);
                    if let Some(item) = self.scene.item_mut(id) {
                        // Changing kind keeps the body's other settings.
                        let settings = match item.continuum() {
                            Some(c) => ContinuumSettings {
                                kind,
                                resolution: restart.map_or(c.resolution, |r| r.0),
                                domain_margin: restart.map_or(c.domain_margin, |r| r.1),
                                friction_angle: kind.default_friction_angle(),
                                // Turned into snow it starts as new snow.
                                hardening: match c.kind == kind {
                                    true => c.hardening,
                                    false => c.hardening.or(ContinuumSettings::of(kind).hardening),
                                },
                                ..c.clone()
                            },
                            None => {
                                let mut new = ContinuumSettings::of(kind);
                                if let Some((resolution, margin)) = start {
                                    new.resolution = resolution;
                                    new.domain_margin = margin;
                                }
                                new
                            }
                        };
                        item.common.physics = Some(Box::new(PhysicsData::Continuum(settings)));
                    }
                }
                self.record(format!("Make {}", kind.label()), before);
                Ok(())
            }
            ContinuumCommand::Remove { items } => {
                let items = self.continua_among(items)?;
                let before = self.scene.clone();
                for id in items {
                    if let Some(item) = self.scene.item_mut(id) {
                        item.common.physics = None;
                    }
                }
                self.record("Remove Material".into(), before);
                Ok(())
            }
            ContinuumCommand::Edit { items, edit } => {
                edit.check()?;
                if let ContinuumEdit::Solver(Some(id)) = edit
                    && self
                        .scene
                        .item(id)
                        .and_then(|i| i.dynamics_solver())
                        .is_none()
                {
                    return Err("That item isn't a Dynamics Solver".into());
                }
                if let ContinuumEdit::TakeFrom(Some(id)) = edit {
                    self.check_take_source(id)?;
                }
                let items = self.continua_among(items)?;
                self.check_liquid_word(&items, &edit)?;
                let before = self.scene.clone();
                for id in items {
                    let restart = match edit {
                        ContinuumEdit::Kind(kind) => self.start_size_for_type(id, kind),
                        _ => None,
                    };
                    if let Some(c) = self.scene.item_mut(id).and_then(|i| i.continuum_mut()) {
                        edit.apply(c);
                        if let Some((resolution, margin)) = restart {
                            (c.resolution, c.domain_margin) = (resolution, margin);
                        }
                    }
                }
                self.record(edit.label().into(), before);
                Ok(())
            }
        }
    }

    /// Refuses the material-point Density or Viscosity on liquids only,
    /// which read Liquid Density and Liquid Viscosity, so a script that
    /// sets them hears so instead of changing nothing.
    fn check_liquid_word(&self, items: &[u64], edit: &ContinuumEdit) -> Result<()> {
        let word = match edit {
            ContinuumEdit::Density(_) => "liquidDensity",
            ContinuumEdit::Viscosity(_) => "liquidViscosity",
            _ => return Ok(()),
        };
        let liquid = |id: &u64| {
            (self.scene.item(*id))
                .and_then(|i| i.continuum())
                .is_some_and(|c| c.kind.is_flip())
        };
        if items.iter().all(liquid) {
            return Err(format!(
                "A liquid reads {word}; this setting is for Material Bodies"
            ));
        }
        Ok(())
    }

    /// The Resolution and Domain Margin material body `id` takes when its
    /// type becomes `kind`: each one still at the old type's starting
    /// value for this mesh takes the new type's (a 10 cm sand cube's 5 mm
    /// becomes liquid's 1 cm); one the person set stays. `None` when
    /// nothing changes.
    fn start_size_for_type(&self, id: u64, kind: ContinuumKind) -> Option<(f64, f64)> {
        let item = self.scene.item(id)?;
        let c = item.continuum()?;
        if c.kind == kind {
            return None;
        }
        let size = self.scene.mesh_world_size(item)?;
        let old = physics_start_size::material(c.kind, size)?;
        let new = physics_start_size::material(kind, size)?;
        let pick = |now: f64, old: f64, new: f64| if now == old { new } else { now };
        let next = (
            pick(c.resolution, old.0, new.0),
            pick(c.domain_margin, old.1, new.1),
        );
        (next != (c.resolution, c.domain_margin)).then_some(next)
    }

    /// A liquid takes in a Particles item, a cloth or a Material Body that
    /// isn't liquid.
    fn check_take_source(&self, id: u64) -> Result<()> {
        let fits = |i: &crate::Item| {
            i.is_particles()
                || i.cloth().is_some()
                || i.continuum().is_some_and(|c| !c.kind.is_flip())
        };
        if self.scene.item(id).is_some_and(fits) {
            Ok(())
        } else {
            Err(format!(
                "Item {id} isn't a Particles item, cloth or Material Body that isn't liquid"
            ))
        }
    }

    fn continua_among(&self, items: Vec<u64>) -> Result<Vec<u64>> {
        let items: Vec<u64> = items
            .into_iter()
            .filter(|&id| self.scene.item(id).is_some_and(|i| i.is_continuum()))
            .collect();
        if items.is_empty() {
            return Err(NOT_CONTINUUM.into());
        }
        Ok(items)
    }
}

fn items_arg(e: &Editor, a: &Args) -> Result<Vec<u64>> {
    match id_arg(a, "item")? {
        Some(id) if e.scene.item(id).is_some() => Ok(vec![id]),
        Some(id) => Err(format!("There is no item {id}")),
        None => Ok(e.scene.picked_items()),
    }
}

fn optional_id(a: &Args) -> Result<Option<u64>> {
    if text(a).is_ok_and(|t| t.eq_ignore_ascii_case("none")) {
        return Ok(None);
    }
    let v = number(a)?;
    if v.fract() != 0.0 || v < 0.0 {
        return Err("value is an item id, or none".into());
    }
    Ok((v != 0.0).then_some(v as u64))
}

/// `value:auto` or six numbers, the min corner then the max.
fn domain(a: &Args) -> Result<Option<(DVec3, DVec3)>> {
    if text(a).is_ok_and(|t| t.eq_ignore_ascii_case("auto")) {
        return Ok(None);
    }
    let bad = || "value is auto, or [minX, minY, minZ, maxX, maxY, maxZ]".to_string();
    let list: Vec<f64> = match a.get("value") {
        Some(Value::Array(v)) => v
            .iter()
            .map(|x| x.as_f64().ok_or_else(bad))
            .collect::<Result<_>>()?,
        Some(Value::String(s)) => s
            .trim_matches(|c| c == '[' || c == ']')
            .split([',', ' '])
            .filter(|p| !p.is_empty())
            .map(|p| p.trim().parse().map_err(|_| bad()))
            .collect::<Result<_>>()?,
        _ => return Err(bad()),
    };
    match list[..] {
        [a, b, c, d, e, f] => Ok(Some((DVec3::new(a, b, c), DVec3::new(d, e, f)))),
        _ => Err(bad()),
    }
}

/// `operandi.physics.continuum.set attr:<name> value:<v>`'s edit.
fn continuum_edit(a: &Args) -> Result<ContinuumEdit> {
    let attr = a
        .get("attr")
        .and_then(Value::as_str)
        .ok_or("attr names the setting")?;
    if let Some(edit) = crate::physics_point_values::ColorEdit::from_command(attr, a.get("value")) {
        return edit.map(ContinuumEdit::Color);
    }
    Ok(match attr {
        "solver" => ContinuumEdit::Solver(optional_id(a)?),
        "enable" => ContinuumEdit::Enabled(boolean(a)?),
        "type" => ContinuumEdit::Kind(kind_of(&text(a)?)?),
        "resolution" => ContinuumEdit::Resolution(number(a)?),
        "domainMargin" => ContinuumEdit::DomainMargin(number(a)?),
        "domain" => ContinuumEdit::Domain(domain(a)?),
        "grow" => ContinuumEdit::Grow(boolean(a)?),
        "velocity" => ContinuumEdit::Velocity(vector(a)?),
        // Start Asleep: the `sleep` value (a liquid waits until touched).
        "asleep" => ContinuumEdit::Value(SLEEP.into(), boolean(a)?.then_some(1.0)),
        "gravityScale" => ContinuumEdit::GravityScale(number(a)?),
        "collide" => ContinuumEdit::Collide(boolean(a)?),
        "pushBodies" => ContinuumEdit::PushBodies(boolean(a)?),
        "friction" => ContinuumEdit::Friction(number(a)?),
        "frictionAngle" => ContinuumEdit::FrictionAngle(number(a)?),
        "cohesion" => ContinuumEdit::Cohesion(number(a)?),
        "stiffness" => ContinuumEdit::Stiffness(number(a)?),
        "density" => ContinuumEdit::Density(number(a)?),
        "viscosity" => ContinuumEdit::Viscosity(number(a)?),
        "splash" => ContinuumEdit::FlipRatio(number(a)?),
        "noSlip" => ContinuumEdit::NoSlip(boolean(a)?),
        "openTop" => ContinuumEdit::OpenTop(boolean(a)?),
        "apic" => ContinuumEdit::Apic(boolean(a)?),
        "reseed" => ContinuumEdit::Reseed(boolean(a)?),
        "surfaceTension" => ContinuumEdit::SurfaceTension(number(a)?),
        "liquidViscosity" => ContinuumEdit::LiquidViscosity(number(a)?),
        "liquidDensity" => ContinuumEdit::LiquidDensity(number(a)?),
        "interfaceTension" => ContinuumEdit::InterfaceTension(number(a)?),
        "separation" => ContinuumEdit::Separation(number(a)?),
        "keepFull" => ContinuumEdit::KeepFull(boolean(a)?),
        "keepFullStart" => ContinuumEdit::KeepFullStart(auto_or_frame(a)?),
        "keepFullEnd" => ContinuumEdit::KeepFullEnd(auto_or_frame(a)?),
        "narrowBand" => ContinuumEdit::NarrowBand(whole(number(a)?)?),
        "cfl" => ContinuumEdit::Cfl(number(a)?),
        "maxSubsteps" => ContinuumEdit::MaxSubsteps(whole(number(a)?)?),
        "method" => ContinuumEdit::Method(method_of(&text(a)?)?),
        "iterations" => ContinuumEdit::Iterations(whole(number(a)?)?),
        "value" => {
            let (name, v) = crate::physics_values::args(a)?;
            ContinuumEdit::Value(name, v)
        }
        "poissonRatio" => ContinuumEdit::PoissonRatio(own_or_number(a)?),
        "criticalCompression" => ContinuumEdit::CriticalCompression(own_or_number(a)?),
        "criticalStretch" => ContinuumEdit::CriticalStretch(own_or_number(a)?),
        "hardening" => ContinuumEdit::Hardening(own_or_number(a)?),
        "bulkModulus" => ContinuumEdit::BulkModulus(own_or_number(a)?),
        "fillMesh" => ContinuumEdit::FillMesh(boolean(a)?),
        "takeFrom" => ContinuumEdit::TakeFrom(optional_id(a)?),
        "takeBy" => ContinuumEdit::TakeBy(take_by(a)?),
        "preset" => ContinuumEdit::Preset(preset_of(&text(a)?)?),
        "melts" => ContinuumEdit::Melts(boolean(a)?),
        other if MeltingEdit::from_attr(other, 0.0).is_some() => {
            ContinuumEdit::Melting(MeltingEdit::from_attr(other, number(a)?).expect("checked"))
        }
        other => return Err(format!("Unknown material setting {other}")),
    })
}

/// `value:none` (no value) or a value's name.
fn take_by(a: &Args) -> Result<String> {
    let name = text(a)?;
    Ok(if name.eq_ignore_ascii_case("none") {
        String::new()
    } else {
        name
    })
}

/// A count given as a number: whole and not negative.
fn whole(v: f64) -> Result<u32> {
    if v.is_finite() && v >= 0.0 && v.fract() == 0.0 && v <= f64::from(u32::MAX) {
        Ok(v as u32)
    } else {
        Err(format!("{v} is not a whole number"))
    }
}

/// `value:auto` (the solver's own) or a whole frame.
fn auto_or_frame(a: &Args) -> Result<Option<i32>> {
    if text(a).is_ok_and(|t| t.eq_ignore_ascii_case("auto")) {
        return Ok(None);
    }
    let frame = number(a)
        .ok()
        .filter(|v| v.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(v));
    match frame {
        Some(v) => Ok(Some(v as i32)),
        None => Err("value is a frame, or auto".into()),
    }
}

/// `value:own` (the type's own value) or a number.
fn own_or_number(a: &Args) -> Result<Option<f64>> {
    if text(a).is_ok_and(|t| t.eq_ignore_ascii_case("own")) {
        return Ok(None);
    }
    number(a).map(Some)
}

fn preset_of(word: &str) -> Result<&'static ContinuumPreset> {
    continuum_preset(word).ok_or_else(|| {
        let words: Vec<&str> = CONTINUUM_PRESETS.iter().map(|p| p.word).collect();
        format!("Unknown material preset {word}: {}", words.join(", "))
    })
}

fn method_of(word: &str) -> Result<ContinuumMethod> {
    ContinuumMethod::from_word(word)
        .ok_or_else(|| format!("Unknown method {word}: mls or positionBased"))
}

fn kind_of(word: &str) -> Result<ContinuumKind> {
    ContinuumKind::from_word(word).ok_or_else(|| {
        format!("Unknown material {word}: sand, snow, soil, slurry, liquid or jelly")
    })
}

/// The handler of `operandi.physics.continuum.*`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let cmd = match name {
        "operandi.physics.continuum.make" => ContinuumCommand::Make {
            items: items_arg(e, a)?,
            kind: match a.get("type").and_then(Value::as_str) {
                None => ContinuumKind::Sand,
                Some(word) => kind_of(word)?,
            },
        },
        "operandi.physics.continuum.remove" => ContinuumCommand::Remove {
            items: items_arg(e, a)?,
        },
        "operandi.physics.continuum.set" => ContinuumCommand::Edit {
            items: items_arg(e, a)?,
            edit: continuum_edit(a)?,
        },
        _ => return Err(format!("Unknown physics command {name}")),
    };
    Ok(Some(Command::Physics(PhysicsCommand::Continuum(cmd))))
}

/// The material bodies for `operandi.physics.query`.
pub fn query(e: &Editor) -> Vec<Value> {
    e.scene
        .continua()
        .map(|item| {
            let c = item.continuum().expect("filtered");
            // The values the solver uses, the type's own filled in.
            let v = c.material_values();
            // On its own: one json! with every key passes the macro's
            // recursion limit.
            let material = json!({
                "youngsModulus": v.youngs_modulus,
                "poissonRatio": v.poisson_ratio,
                "density": v.density,
                "criticalCompression": v.critical_compression,
                "criticalStretch": v.critical_stretch,
                "hardening": v.hardening,
                "bulkModulus": v.bulk_modulus,
            });
            let mut row = json!({
                "item": item.id,
                "name": item.name,
                "enable": c.enabled,
                "solver": e.scene.solver_of_continuum(item),
                "type": c.kind.word(),
                "resolution": c.resolution,
                "domainMargin": c.domain_margin,
                "grow": c.grow,
                "domain": c.domain_min.zip(c.domain_max).map(|(lo, hi)| [lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]),
                "velocity": c.velocity.to_array(),
                "gravityScale": c.gravity_scale,
                "collide": c.collide,
                "pushBodies": c.push_bodies,
                "friction": c.friction,
                "frictionAngle": c.friction_angle,
                "cohesion": c.cohesion,
                "stiffness": c.stiffness,
                "density": c.density,
                "viscosity": c.viscosity,
                "splash": c.flip_ratio,
                "noSlip": c.no_slip,
                "openTop": c.open_top,
                "apic": c.apic,
                "reseed": c.reseed,
                "surfaceTension": c.surface_tension,
                "liquidViscosity": c.liquid_viscosity,
                "liquidDensity": c.liquid_density,
                "interfaceTension": c.interface_tension,
                "separation": c.separation,
                "keepFull": c.keep_full,
                "keepFullStart": c.keep_full_start,
                "keepFullEnd": c.keep_full_end,
                "narrowBand": c.narrow_band,
                "cfl": c.cfl,
                "maxSubsteps": c.max_substeps,
                "method": c.method.word(),
                "iterations": c.iterations,
                "values": c.values,
                "material": material,
                "simulated": e.scene.particle_points.get(item.id).is_some(),
            });
            row["melting"] = json!(c.melting);
            // Apart: one json! this long passes the macro's recursion limit.
            row["fillMesh"] = json!(c.fill_mesh);
            row["takeFrom"] = json!(c.take_from);
            row["takeBy"] = json!(c.take_by);
            row["colorBy"] = json!(c.color_by);
            row
        })
        .collect()
}
