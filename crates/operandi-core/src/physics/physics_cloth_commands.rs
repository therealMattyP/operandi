//! The cloth commands (physics stage 6, core side): making meshes cloth,
//! editing it, pinning points and freezing the simulated shape into the
//! mesh. They run as `operandi.physics.cloth.*` lines, like the other
//! physics commands.
//!
//! The names are Operandi's own placeholders (docs/COMMAND_NAMES.md);
//! placement and defaults are *provisional* (PHYS-Q15).
use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::physics_cloth::{ClothEdit, ClothSettings, local_points, pinned_points, set_pins};
use crate::physics_commands::{PhysicsCommand, boolean, id_arg, number, text};
use crate::physics_items::PhysicsData;
use crate::{Command, Editor, Result};

type Args = Map<String, Value>;

/// An undoable cloth edit (`PhysicsCommand::Cloth`).
#[derive(Clone, Debug, PartialEq)]
pub enum ClothCommand {
    /// Makes mesh items cloth (adds a Dynamics Solver when the scene has
    /// none).
    Make {
        items: Vec<u64>,
        /// Starts as a soft body (`ClothSettings::soft_body`).
        soft: bool,
    },
    /// Takes the cloth block off.
    Remove {
        items: Vec<u64>,
    },
    Edit {
        items: Vec<u64>,
        edit: ClothEdit,
    },
    /// Pins (or unpins) `points` of mesh `item`.
    Pin {
        item: u64,
        points: Vec<u32>,
        pinned: bool,
    },
    /// Writes the simulated points at the current frame into the meshes
    /// and ends their cloth.
    Freeze {
        items: Vec<u64>,
    },
}

const NOT_CLOTH: &str = "Select cloth meshes";

impl Editor {
    pub(crate) fn physics_cloth(&mut self, cmd: ClothCommand) -> Result<()> {
        match cmd {
            ClothCommand::Make { items, soft } => {
                let items: Vec<u64> = items
                    .into_iter()
                    .filter(|&id| {
                        self.scene
                            .item(id)
                            .is_some_and(|i| i.can_be_cloth() && !i.is_cloth())
                    })
                    .collect();
                if items.is_empty() {
                    return Err("Select the meshes to make cloth".into());
                }
                if let Some(id) = items
                    .iter()
                    .find(|&&id| self.scene.item(id).is_some_and(|i| i.mesh.faces.is_empty()))
                {
                    let name = &self.scene.item(*id).expect("checked").name;
                    return Err(format!("{name} has no polygons or lines to be cloth"));
                }
                let before = self.scene.clone();
                if self.scene.dynamics_solvers().next().is_none() {
                    self.scene.add_dynamics_solver()?;
                }
                let settings = if soft {
                    ClothSettings::soft_body()
                } else {
                    ClothSettings::default()
                };
                for id in items {
                    if let Some(item) = self.scene.item_mut(id) {
                        item.common.physics = Some(Box::new(PhysicsData::Cloth(settings.clone())));
                    }
                }
                let label = if soft { "Make Soft Body" } else { "Make Cloth" };
                self.record(label.into(), before);
                Ok(())
            }
            ClothCommand::Remove { items } => {
                let items = self.cloths_among(items)?;
                let before = self.scene.clone();
                for id in items {
                    if let Some(item) = self.scene.item_mut(id) {
                        item.common.physics = None;
                    }
                }
                self.record("Remove Cloth".into(), before);
                Ok(())
            }
            ClothCommand::Edit { items, edit } => {
                edit.check()?;
                if let ClothEdit::Solver(Some(id)) = edit
                    && self
                        .scene
                        .item(id)
                        .and_then(|i| i.dynamics_solver())
                        .is_none()
                {
                    return Err("That item isn't a Dynamics Solver".into());
                }
                let items = self.cloths_among(items)?;
                let before = self.scene.clone();
                for id in items {
                    if let Some(c) = self.scene.item_mut(id).and_then(|i| i.cloth_mut()) {
                        edit.apply(c);
                    }
                }
                self.record(edit.label().into(), before);
                Ok(())
            }
            ClothCommand::Pin {
                item,
                points,
                pinned,
            } => {
                let mesh_item = self
                    .scene
                    .item(item)
                    .filter(|i| i.is_mesh())
                    .ok_or("Pin points of a mesh item")?;
                let count = mesh_item.mesh.vertices.len();
                let points: Vec<u32> = points
                    .into_iter()
                    .filter(|&v| (v as usize) < count)
                    .collect();
                if points.is_empty() {
                    return Err("Select the points to pin".into());
                }
                let before = self.scene.clone();
                if let Some(i) = self.scene.item_mut(item) {
                    set_pins(&mut i.mesh, &points, pinned);
                }
                let label = if pinned { "Pin Points" } else { "Unpin Points" };
                self.record(label.into(), before);
                Ok(())
            }
            ClothCommand::Freeze { items } => self.physics_freeze_cloth(items),
        }
    }

    fn cloths_among(&self, items: Vec<u64>) -> Result<Vec<u64>> {
        let items: Vec<u64> = items
            .into_iter()
            .filter(|&id| self.scene.item(id).is_some_and(|i| i.is_cloth()))
            .collect();
        if items.is_empty() {
            return Err(NOT_CLOTH.into());
        }
        Ok(items)
    }

    /// Freeze Simulation on cloth: the points simulated at the current
    /// frame become the mesh's own, and the meshes stop being cloth. One
    /// undo step. Uses the cache when it holds the frame, else simulates
    /// (physics_simulated_now.rs).
    fn physics_freeze_cloth(&mut self, items: Vec<u64>) -> Result<()> {
        let items = self.cloths_among(items)?;
        let shows = |s: &crate::Scene| items.iter().all(|&id| s.cloth_points.get(id).is_some());
        let simulated = self.physics_simulated_now(shows)?;
        let mut frozen = Vec::new();
        for &id in &items {
            let item = self.scene.item(id).expect("checked");
            let Some(points) = simulated.cloth_points.get(id) else {
                continue;
            };
            if points.len() != item.mesh.vertices.len() {
                continue;
            }
            frozen.push((id, local_points(points, self.scene.world_matrix(id)?)));
        }
        drop(simulated);
        if frozen.is_empty() {
            return Err("Simulate the cloth first: nothing is simulated at this frame".into());
        }
        let before = self.scene.clone();
        for (id, points) in &frozen {
            if let Some(item) = self.scene.item_mut(*id) {
                item.mesh.vertices = points.clone();
                item.common.physics = None;
            }
        }
        let rest: BTreeMap<u64, _> = self
            .scene
            .cloth_points
            .iter()
            .filter(|(id, _)| !frozen.iter().any(|(f, _)| f == id))
            .map(|(id, p)| (id, p.clone()))
            .collect();
        self.scene.cloth_points = crate::physics_cloth::ClothPoints::new(rest);
        self.record("Freeze Simulation".into(), before);
        Ok(())
    }
}

fn items_arg(e: &Editor, a: &Args) -> Result<Vec<u64>> {
    match id_arg(a, "item")? {
        Some(id) if e.scene.item(id).is_some() => Ok(vec![id]),
        Some(id) => Err(format!("There is no item {id}")),
        None => Ok(e.scene.picked_items()),
    }
}

fn attr(a: &Args) -> Result<&str> {
    a.get("attr")
        .and_then(Value::as_str)
        .ok_or_else(|| "attr names the setting".to_string())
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

/// A whole number `value:` for `name`.
fn whole(a: &Args, name: &str) -> Result<u32> {
    let v = number(a)?;
    if v.fract() != 0.0 || !(0.0..=f64::from(u32::MAX)).contains(&v) {
        return Err(format!("{name} is a whole number"));
    }
    Ok(v as u32)
}

/// `operandi.physics.cloth.set attr:<name> value:<v>`'s edit.
fn cloth_edit(a: &Args) -> Result<ClothEdit> {
    Ok(match attr(a)? {
        "solver" => ClothEdit::Solver(optional_id(a)?),
        "enable" => ClothEdit::Enabled(boolean(a)?),
        "mass" => ClothEdit::MassPerArea(number(a)?),
        "stretch" => ClothEdit::Stretch(number(a)?),
        "bend" => ClothEdit::Bend(number(a)?),
        "strainLimit" => ClothEdit::StrainLimit(number(a)?),
        "tethers" => ClothEdit::Tethers(boolean(a)?),
        "pressure" => ClothEdit::Pressure(number(a)?),
        "drag" => ClothEdit::Drag(number(a)?),
        "dragAlong" => ClothEdit::DragAlong(number(a)?),
        "damping" => ClothEdit::Damping(number(a)?),
        "gravityScale" => ClothEdit::GravityScale(number(a)?),
        "collide" => ClothEdit::Collide(boolean(a)?),
        "thickness" => ClothEdit::Thickness(number(a)?),
        "friction" => ClothEdit::Friction(number(a)?),
        "selfCollide" => ClothEdit::SelfCollide(boolean(a)?),
        "shape" => ClothEdit::Shape(number(a)?),
        "massPerLength" => ClothEdit::MassPerLength(number(a)?),
        "substeps" => ClothEdit::Substeps(whole(a, "substeps")?),
        "passes" => ClothEdit::Passes(whole(a, "passes")?),
        "method" => {
            let name = a.get("value").and_then(|v| v.as_str()).unwrap_or_default();
            ClothEdit::Method(
                crate::physics_cloth::ClothMethod::from_name(name)
                    .ok_or("method is xpbd or vbd")?,
            )
        }
        other => return Err(format!("Unknown cloth setting {other}")),
    })
}

/// The mesh to pin points of and which: `item:` or the selected mesh, and
/// `points:[...]` or its selected points.
fn pin_command(e: &Editor, a: &Args) -> Result<ClothCommand> {
    let item = match id_arg(a, "item")? {
        Some(id) => id,
        None => e
            .scene
            .selection
            .item
            .ok_or("Select the points of a mesh to pin")?,
    };
    let bad = || "points is a list of point indices".to_string();
    let index = |v: f64| {
        (v.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&v))
            .then_some(v as u32)
            .ok_or_else(bad)
    };
    let points = match a.get("points") {
        Some(Value::Array(list)) => list
            .iter()
            .map(|v| v.as_f64().ok_or_else(bad).and_then(index))
            .collect::<Result<Vec<u32>>>()?,
        // A command line hands the list over as text: "[0,8]".
        Some(Value::String(s)) => s
            .trim_matches(|c| c == '[' || c == ']')
            .split([',', ' '])
            .filter(|p| !p.is_empty())
            .map(|p| p.trim().parse::<f64>().map_err(|_| bad()).and_then(index))
            .collect::<Result<Vec<u32>>>()?,
        Some(_) => return Err(bad()),
        None => {
            let mesh = &e.scene.item(item).ok_or("There is no such item")?.mesh;
            if e.scene.selection.item == Some(item) {
                e.scene.selection.points(mesh).into_iter().collect()
            } else {
                Vec::new()
            }
        }
    };
    let pinned = match a.get("pinned") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err("pinned is true or false".into()),
    };
    Ok(ClothCommand::Pin {
        item,
        points,
        pinned,
    })
}

/// The handler of `operandi.physics.cloth.*`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let cmd = match name {
        "operandi.physics.cloth.make" => ClothCommand::Make {
            items: items_arg(e, a)?,
            soft: match a.get("preset").and_then(Value::as_str) {
                None | Some("cloth") => false,
                Some("softBody") => true,
                Some(other) => return Err(format!("Unknown cloth preset {other}")),
            },
        },
        "operandi.physics.cloth.remove" => ClothCommand::Remove {
            items: items_arg(e, a)?,
        },
        "operandi.physics.cloth.set" => ClothCommand::Edit {
            items: items_arg(e, a)?,
            edit: cloth_edit(a)?,
        },
        "operandi.physics.cloth.pin" => pin_command(e, a)?,
        "operandi.physics.cloth.freeze" => ClothCommand::Freeze {
            items: items_arg(e, a)?,
        },
        _ => return Err(format!("Unknown physics command {name}")),
    };
    Ok(Some(Command::Physics(PhysicsCommand::Cloth(cmd))))
}

/// The cloth items for `operandi.physics.query`.
pub fn query(e: &Editor) -> Vec<Value> {
    e.scene
        .cloths()
        .map(|item| {
            let c = item.cloth().expect("filtered");
            json!({
                "item": item.id,
                "name": item.name,
                "enable": c.enabled,
                "solver": e.scene.solver_of_cloth(item),
                "mass": c.mass_per_area,
                "stretch": c.stretch,
                "bend": c.bend,
                "strainLimit": c.strain_limit,
                "tethers": c.tethers,
                "pressure": c.pressure,
                "drag": c.drag,
                "dragAlong": c.drag_along,
                "damping": c.damping,
                "gravityScale": c.gravity_scale,
                "collide": c.collide,
                "thickness": c.thickness,
                "friction": c.friction,
                "selfCollide": c.self_collide,
                "substeps": c.substeps,
                "shape": c.shape,
                "massPerLength": c.mass_per_length,
                "method": c.method.name(),
                "passes": c.passes,
                "pinned": pinned_points(&item.mesh),
                "simulated": e.scene.cloth_points.get(item.id).is_some(),
            })
        })
        .collect()
}
