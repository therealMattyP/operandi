//! The force commands (physics stage 3, core side): adding a Dynamics
//! Force, editing one, and reading a solver's events. They run as
//! `operandi.physics.force.*` and `operandi.physics.events` lines, like the
//! other physics commands.
//!
//! The names are Operandi's own placeholders (docs/COMMAND_NAMES.md);
//! placement and defaults are *provisional* (PHYS-Q12).
use glam::DVec3;
use serde_json::{Map, Value};

use crate::physics_commands::{PhysicsCommand, boolean, id_arg, number, text, vector};
use crate::physics_forces::{
    FORCE_NAME, FalloffCurve, FalloffKind, ForceEdit, ForceType, PhysicsForce,
};
use crate::scene::Transform;
use crate::{Command, Editor, Result};

type Args = Map<String, Value>;

/// An undoable force edit (`PhysicsCommand::Force`).
#[derive(Clone, Debug, PartialEq)]
pub enum ForceCommand {
    /// Adds a force of `kind` at `at` (world), axis up, and selects it.
    /// A Smoke Flow force reads the picked Smoke Domain, else the first.
    Add {
        kind: ForceType,
        at: DVec3,
    },
    Edit {
        items: Vec<u64>,
        edit: ForceEdit,
    },
}

const NOT_A_FORCE: &str = "Select Dynamics Forces";

impl Editor {
    pub(crate) fn physics_force(&mut self, cmd: ForceCommand) -> Result<()> {
        match cmd {
            ForceCommand::Add { kind, at } => {
                if !at.is_finite() {
                    return Err("A force's place must be finite".into());
                }
                let before = self.scene.clone();
                let transform = Transform {
                    translation: at,
                    ..Transform::default()
                };
                let domain = (kind == ForceType::Flow)
                    .then(|| self.flow_domain())
                    .flatten();
                let water = (kind == ForceType::Water)
                    .then(|| self.picked_ocean())
                    .flatten();
                let id = self.scene.add_physics_force(kind, transform, FORCE_NAME)?;
                if let Some(f) = self.force_mut(id) {
                    f.domain = domain;
                    f.water = water;
                }
                self.scene.select_item(Some(id));
                self.record(format!("Add {} Force", kind.label()), before);
                Ok(())
            }
            ForceCommand::Edit { items, edit } => {
                edit.check()?;
                if let ForceEdit::Bodies(bodies) = &edit
                    && let Some(id) = bodies.iter().find(|&&id| {
                        self.scene.item(id).is_none_or(|i| {
                            i.physics_body().is_none() && !i.is_particles() && !i.is_whitewater()
                        })
                    })
                {
                    return Err(format!(
                        "Item {id} isn't a physics body, Particles or Whitewater item"
                    ));
                }
                let items: Vec<u64> = items
                    .into_iter()
                    .filter(|&id| self.scene.item(id).is_some_and(|i| i.is_physics_force()))
                    .collect();
                if items.is_empty() {
                    return Err(NOT_A_FORCE.into());
                }
                let before = self.scene.clone();
                for id in items {
                    if let Some(f) = self.force_mut(id) {
                        edit.apply(f);
                    }
                }
                self.record(edit.label().into(), before);
                Ok(())
            }
        }
    }

    /// The Smoke Domain a new Smoke Flow force reads: a picked one, else
    /// the scene's first.
    fn flow_domain(&self) -> Option<u64> {
        let picked = self.scene.picked_items();
        let mut domains = self.scene.smoke_domains().map(|i| i.id);
        let first = domains.next();
        (picked.iter().copied())
            .find(|id| {
                self.scene
                    .item(*id)
                    .is_some_and(|i| i.smoke_domain().is_some())
            })
            .or(first)
    }

    /// The sea a new Water force floats bodies on: a picked item with an
    /// Ocean op, else none (flat water at the force).
    #[cfg(feature = "physics")]
    fn picked_ocean(&self) -> Option<u64> {
        (self.scene.picked_items().into_iter()).find(|id| {
            (self.scene.item(*id)).is_some_and(|i| {
                crate::physics::physics_ocean::ocean_of(&self.scene, i, *id).is_some()
            })
        })
    }

    #[cfg(not(feature = "physics"))]
    fn picked_ocean(&self) -> Option<u64> {
        None
    }

    fn force_mut(&mut self, id: u64) -> Option<&mut PhysicsForce> {
        self.scene.item_mut(id)?.physics_force_mut()
    }
}

/// The forces `item` names, or the selected ones.
fn forces_arg(e: &Editor, a: &Args) -> Result<Vec<u64>> {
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

/// A list of item ids: `[1, 2]`, `"1 2"`, or none / all for every body.
fn id_list(a: &Args) -> Result<Vec<u64>> {
    let bad = || "value is a list of item ids, or all".to_string();
    match a.get("value") {
        Some(Value::Array(v)) => v.iter().map(|x| x.as_u64().ok_or_else(bad)).collect(),
        Some(Value::String(s)) => {
            let s = s
                .trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim();
            if ["all", "none"].contains(&s.to_ascii_lowercase().as_str()) {
                return Ok(Vec::new());
            }
            s.split([',', ' '])
                .filter(|p| !p.is_empty())
                .map(|p| p.parse().map_err(|_| bad()))
                .collect()
        }
        Some(Value::Number(n)) => n.as_u64().map(|v| vec![v]).ok_or_else(bad),
        _ => Err(bad()),
    }
}

/// `operandi.physics.force.set attr:<name> value:<v>`'s edit.
fn force_edit(a: &Args) -> Result<ForceEdit> {
    let attr = a
        .get("attr")
        .and_then(Value::as_str)
        .ok_or("attr names the setting")?;
    Ok(match attr {
        "type" => ForceEdit::Kind(ForceType::from_word(&text(a)?).ok_or(
            "type is directional, wind, radial, newton, drag, vortex, turbulence, surface or flow",
        )?),
        "strength" => ForceEdit::Strength(number(a)?),
        "ignoreMass" => ForceEdit::PerMass(boolean(a)?),
        "speed" => ForceEdit::Speed(number(a)?),
        "softening" => ForceEdit::Softening(number(a)?),
        "spinDrag" => ForceEdit::SpinDrag(number(a)?),
        "inward" => ForceEdit::Inward(number(a)?),
        "frequency" => ForceEdit::Frequency(number(a)?),
        "octaves" => ForceEdit::Octaves(whole_u32(a, "octaves")?),
        "seed" => ForceEdit::Seed(whole_u32(a, "seed")?),
        "falloff" => ForceEdit::Falloff(
            FalloffKind::from_word(&text(a)?)
                .ok_or("falloff is none, sphere, box, cylinder or linear")?,
        ),
        "falloffSize" => ForceEdit::FalloffSize(vector(a)?.to_array()),
        "curve" => ForceEdit::Curve(
            FalloffCurve::from_word(&text(a)?)
                .ok_or("curve is linear, easeIn, easeOut or smooth")?,
        ),
        "invert" => ForceEdit::Invert(boolean(a)?),
        "bodies" => ForceEdit::Bodies(id_list(a)?),
        "enable" => ForceEdit::Enabled(boolean(a)?),
        "surface" => ForceEdit::Surface(match a.get("value") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if s.eq_ignore_ascii_case("none") => None,
            _ => id_arg(a, "value")?,
        }),
        "domain" => ForceEdit::Domain(match a.get("value") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if s.eq_ignore_ascii_case("none") => None,
            _ => id_arg(a, "value")?,
        }),
        "water" => ForceEdit::Water(match a.get("value") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if s.eq_ignore_ascii_case("none") => None,
            _ => id_arg(a, "value")?,
        }),
        "waterDensity" => ForceEdit::WaterDensity(number(a)?),
        "waterDrag" => ForceEdit::WaterDrag(number(a)?),
        "wake" => ForceEdit::Wake(boolean(a)?),
        "wakeSize" => ForceEdit::WakeSize(number(a)?),
        "wakeCell" => ForceEdit::WakeCell(number(a)?),
        "wakeDamping" => ForceEdit::WakeDamping(number(a)?),
        "byValue" => ForceEdit::ByValue(match a.get("value") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if s.trim().is_empty() || s.eq_ignore_ascii_case("none") => None,
            Some(Value::String(s)) => Some(s.trim().to_string()),
            _ => return Err("byValue is a value's name, or none".into()),
        }),
        other => return Err(format!("Unknown force setting {other}")),
    })
}

/// Where a new force goes: `at` when given, else the middle of the
/// selected items, else the origin.
fn place(e: &Editor, a: &Args) -> Result<DVec3> {
    if a.contains_key("position") {
        let mut only = Args::new();
        only.insert("value".into(), a["position"].clone());
        return vector(&only);
    }
    let picked = e.scene.picked_items();
    let points: Vec<DVec3> = picked
        .iter()
        .filter_map(|&id| e.scene.world_matrix(id).ok())
        .map(|m| m.w_axis.truncate())
        .collect();
    if points.is_empty() {
        return Ok(DVec3::ZERO);
    }
    Ok(points.iter().sum::<DVec3>() / points.len() as f64)
}

/// The handler of `operandi.physics.force.*`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let cmd = match name {
        "operandi.physics.force.add" => ForceCommand::Add {
            kind: match a.get("type") {
                None | Some(Value::Null) => ForceType::Directional,
                Some(v) => ForceType::from_word(v.as_str().unwrap_or_default()).ok_or(
                    "type is directional, wind, radial, newton, drag, vortex, turbulence, surface or flow",
                )?,
            },
            at: place(e, a)?,
        },
        "operandi.physics.force.set" => ForceCommand::Edit {
            items: forces_arg(e, a)?,
            edit: force_edit(a)?,
        },
        _ => return Err(format!("Unknown physics command {name}")),
    };
    Ok(Some(Command::Physics(PhysicsCommand::Force(cmd))))
}

/// The forces for `operandi.physics.query`.
pub fn query(e: &Editor) -> Vec<Value> {
    e.scene
        .physics_forces()
        .map(|item| {
            let f = item.physics_force().expect("filtered");
            let p = item.transform.translation;
            serde_json::json!({
                "item": item.id,
                "name": item.name,
                "type": f.kind.word(),
                "enable": f.enabled,
                "position": [p.x, p.y, p.z],
                "strength": f.strength,
                "ignoreMass": f.per_mass,
                "speed": f.speed,
                "softening": f.softening,
                "spinDrag": f.spin_drag,
                "inward": f.inward,
                "frequency": f.frequency,
                "octaves": f.octaves,
                "seed": f.seed,
                "falloff": f.falloff.word(),
                "falloffSize": f.falloff_size,
                "curve": f.curve.word(),
                "invert": f.invert,
                "bodies": f.bodies,
                "surface": f.surface,
                "byValue": f.by_value,
                "water": f.water,
                "waterDensity": f.water_density,
                "waterDrag": f.water_drag,
                "wake": f.wake,
            })
        })
        .collect()
}

/// Impacts weaker than this (N·s) aren't events unless the command says.
pub const DEFAULT_EVENT_IMPULSE: f64 = 1.0;

/// `operandi.physics.events`: what happened in the simulated frames, per
/// solver, as JSON.
pub fn events_answer(e: &Editor, a: &Args) -> Result<String> {
    let min = match a.get("minImpulse") {
        None | Some(Value::Null) => DEFAULT_EVENT_IMPULSE,
        Some(v) => {
            let mut only = Args::new();
            only.insert("value".into(), v.clone());
            let n = number(&only)?;
            if !(n.is_finite() && n >= 0.0) {
                return Err("minImpulse is 0 or more, N·s".into());
            }
            n
        }
    };
    let events: Vec<Value> = e
        .physics_events(min)
        .into_iter()
        .map(|ev| match ev.kind {
            crate::physics_forces::EventKind::Impact { bodies, impulse } => {
                serde_json::json!({
                    "solver": ev.solver,
                    "frame": ev.frame,
                    "type": "impact",
                    "items": bodies,
                    "impulse": impulse,
                    "position": ev.at,
                })
            }
            crate::physics_forces::EventKind::Broke { constraint } => serde_json::json!({
                "solver": ev.solver,
                "frame": ev.frame,
                "type": "broke",
                "constraint": constraint,
            }),
        })
        .collect();
    Ok(serde_json::json!({ "events": events }).to_string())
}
