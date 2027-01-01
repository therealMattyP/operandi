//! The cloth commands (physics stage 6, core side): making meshes cloth,
//! editing it, pinning points, attaching points to rigid bodies and
//! freezing the simulated shape into the mesh. They run as `operandi.physics.cloth.*` lines, like the other
//! physics commands.
//!
//! The names are Operandi's own placeholders (docs/COMMAND_NAMES.md);
//! placement and defaults are *provisional* (PHYS-Q15).

use serde_json::{Map, Value, json};

use crate::physics_cloth::{
    ClothAttach, ClothEdit, ClothSettings, attach_map, local_points, pinned_points, set_pins,
    set_weights, weighted_points,
};
use crate::physics_cloth_solid::SolidEdit;
use crate::physics_commands::{PhysicsCommand, boolean, id_arg, number, text, vector};
use crate::physics_items::PhysicsData;
use crate::physics_strands::StrandEdit;
use crate::{Command, Editor, Result};

type Args = Map<String, Value>;

/// An undoable cloth edit (`PhysicsCommand::Cloth`).
#[derive(Clone, Debug, PartialEq)]
pub enum ClothCommand {
    /// Makes mesh items cloth (adds a Dynamics Solver when the scene has
    /// none).
    Make {
        items: Vec<u64>,
        /// What it starts as.
        preset: ClothPreset,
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
    /// Attaches `points` of cloth `item` to rigid body item `body` through
    /// weight map `map` (or takes them off it; no points takes them all
    /// off). Attached points stop being pinned.
    Attach {
        item: u64,
        body: u64,
        map: Option<String>,
        points: Vec<u32>,
        attached: bool,
    },
    /// Writes the simulated points at the current frame into the meshes
    /// and ends their cloth. With `duplicate`, new mesh items take the
    /// simulated shape and the cloths stay as they are.
    Freeze {
        items: Vec<u64>,
        duplicate: bool,
    },
}

/// What Make Cloth starts a mesh as (`preset:` of
/// `operandi.physics.cloth.make`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClothPreset {
    /// Plain cloth (`ClothSettings::default`).
    #[default]
    Cloth,
    /// A skin that keeps its shape (`ClothSettings::soft_body`).
    SoftBody,
    /// Filled with tetrahedra (`ClothSettings::solid_body`); needs a
    /// closed mesh.
    SolidBody,
}

impl ClothPreset {
    /// The name `preset:` takes.
    pub fn name(self) -> &'static str {
        match self {
            ClothPreset::Cloth => "cloth",
            ClothPreset::SoftBody => "softBody",
            ClothPreset::SolidBody => "solidBody",
        }
    }

    fn parse(name: Option<&str>) -> Result<Self> {
        [
            ClothPreset::Cloth,
            ClothPreset::SoftBody,
            ClothPreset::SolidBody,
        ]
        .into_iter()
        .find(|p| name.is_none_or(|n| n == p.name()))
        .ok_or_else(|| format!("Unknown cloth preset {}", name.unwrap_or_default()))
    }

    fn label(self) -> &'static str {
        match self {
            ClothPreset::Cloth => "Make Cloth",
            ClothPreset::SoftBody => "Make Soft Body",
            ClothPreset::SolidBody => "Make Solid Body",
        }
    }
}

const NOT_CLOTH: &str = "Select cloth meshes";

impl Editor {
    /// Makes `items` cloth started as `preset` (`ClothCommand::Make`).
    fn make_cloth(&mut self, items: Vec<u64>, preset: ClothPreset) -> Result<()> {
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
        for &id in &items {
            let item = self.scene.item(id).expect("filtered");
            if item.mesh.faces.is_empty() {
                return Err(format!(
                    "{} has no polygons or lines to be cloth",
                    item.name
                ));
            }
            if preset == ClothPreset::SolidBody && !item.mesh.is_closed() {
                return Err(format!(
                    "{} isn't closed: a solid body needs a closed mesh",
                    item.name
                ));
            }
        }
        let before = self.scene.clone();
        if self.scene.dynamics_solvers().next().is_none() {
            self.scene.add_dynamics_solver()?;
        }
        for id in items {
            if let Some(item) = self.scene.item_mut(id) {
                let settings = match preset {
                    ClothPreset::Cloth => ClothSettings::default(),
                    ClothPreset::SoftBody => ClothSettings::soft_body(),
                    ClothPreset::SolidBody => ClothSettings::solid_body(item.mesh.vertices.len()),
                };
                item.common.physics = Some(Box::new(PhysicsData::Cloth(settings)));
            }
        }
        self.record(preset.label().into(), before);
        Ok(())
    }

    pub(crate) fn physics_cloth(&mut self, cmd: ClothCommand) -> Result<()> {
        match cmd {
            ClothCommand::Make { items, preset } => self.make_cloth(items, preset),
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
                if let ClothEdit::RideOn(Some(id)) = edit
                    && !self.scene.item(id).is_some_and(|i| i.is_mesh())
                {
                    return Err("A cloth rides on a mesh item".into());
                }
                let items = self.cloths_among(items)?;
                if let ClothEdit::RideOn(Some(id)) = edit
                    && items.contains(&id)
                {
                    return Err("A cloth can't ride on itself".into());
                }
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
            ClothCommand::Attach {
                item,
                body,
                map,
                points,
                attached,
            } => self.physics_attach_cloth(item, body, map, points, attached),
            ClothCommand::Freeze { items, duplicate } => {
                self.physics_freeze_cloth(items, duplicate)
            }
        }
    }

    /// [`ClothCommand::Attach`]: one undo step.
    fn physics_attach_cloth(
        &mut self,
        item: u64,
        body: u64,
        map: Option<String>,
        points: Vec<u32>,
        attached: bool,
    ) -> Result<()> {
        let cloth = self
            .scene
            .item(item)
            .filter(|i| i.is_cloth())
            .ok_or(NOT_CLOTH)?;
        if self
            .scene
            .item(body)
            .and_then(|b| b.physics_body())
            .is_none()
        {
            return Err("Attach to a rigid body item".into());
        }
        let c = cloth.cloth().expect("checked");
        let known = c
            .attachments
            .iter()
            .find(|a| a.body == body)
            .map(|a| a.map.clone());
        let map = map.or(known).unwrap_or_else(|| attach_map(body));
        let count = cloth.mesh.vertices.len();
        let points: Vec<u32> = points
            .into_iter()
            .filter(|&v| (v as usize) < count)
            .collect();
        if attached && points.is_empty() {
            return Err("Select the points to attach".into());
        }
        let before = self.scene.clone();
        let i = self.scene.item_mut(item).expect("checked");
        if attached {
            // A point hangs on one body: off the others, and unpinned.
            let others: Vec<String> = (i.cloth().expect("checked").attachments.iter())
                .filter(|a| a.body != body)
                .map(|a| a.map.clone())
                .collect();
            for other in &others {
                set_weights(&mut i.mesh, other, &points, false);
            }
            set_weights(&mut i.mesh, &map, &points, true);
            set_pins(&mut i.mesh, &points, false);
        } else if points.is_empty() {
            i.mesh.attributes.typed_maps.remove(&map);
        } else {
            set_weights(&mut i.mesh, &map, &points, false);
        }
        let mesh = i.mesh.clone();
        let c = i.cloth_mut().expect("checked");
        c.attachments.retain(|a| a.body != body);
        c.attachments.push(ClothAttach { body, map });
        c.attachments
            .retain(|a| !weighted_points(&mesh, &a.map).is_empty());
        let label = if attached {
            "Attach Points"
        } else {
            "Detach Points"
        };
        self.record(label.into(), before);
        Ok(())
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
    /// (physics_simulated_now.rs). With `duplicate` it is Duplicate and
    /// Freeze instead (`physics_duplicate_frozen`).
    fn physics_freeze_cloth(&mut self, items: Vec<u64>, duplicate: bool) -> Result<()> {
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
            let cut = simulated.cloth_points.cut(id).cloned();
            frozen.push((id, local_points(points, self.scene.world_matrix(id)?), cut));
        }
        drop(simulated);
        if frozen.is_empty() {
            return Err("Simulate the cloth first: nothing is simulated at this frame".into());
        }
        if duplicate {
            return self.physics_duplicate_frozen(frozen);
        }
        let before = self.scene.clone();
        for (id, points, cut) in &frozen {
            if let Some(item) = self.scene.item_mut(*id) {
                item.mesh.vertices = points.clone();
                if let Some(cut) = cut {
                    crate::physics_cloth::drop_cut(&mut item.mesh, cut)?;
                }
                item.common.physics = None;
            }
        }
        let gone: Vec<u64> = frozen.iter().map(|f| f.0).collect();
        self.scene.cloth_points = self.scene.cloth_points.without(&gone);
        self.record("Freeze Simulation".into(), before);
        Ok(())
    }

    /// Duplicate and Freeze on cloth (#2645): each cloth in `frozen` (its
    /// id, simulated points in its own space and what the simulation cut)
    /// gets a new mesh item right after it with that shape and no cloth,
    /// like the Mesh Stack's Duplicate and Freeze. The cloths and their
    /// simulation stay as they are; the new items are selected. One undo
    /// step.
    fn physics_duplicate_frozen(&mut self, frozen: Vec<Frozen>) -> Result<()> {
        if self.scene.next_id >= u64::MAX - frozen.len() as u64
            || self.scene.items.len() + frozen.len() > crate::MAX_SCENE_ITEMS
        {
            return Err("Scene item/identity budget exhausted".into());
        }
        let before = self.scene.clone();
        let mut copies = Vec::new();
        for (id, points, cut) in frozen {
            let item = self.scene.item(id).expect("checked");
            let mut mesh = (*item.mesh).clone();
            mesh.vertices = points;
            if let Some(cut) = &cut {
                crate::physics_cloth::drop_cut(&mut mesh, cut)?;
            }
            let taken = |n: &str| self.scene.items.iter().any(|i| i.name == n);
            let name = crate::user_defaults::free_name(&item.name, taken);
            let copy_id = self.scene.next_id;
            let mut copy = crate::ItemData {
                id: copy_id,
                name,
                mesh: mesh.into(),
                elements: Default::default(),
                source_id: None,
                ..crate::ItemData::clone(item)
            };
            copy.common.physics = None;
            self.scene.next_id += 1;
            let at = self
                .scene
                .item_index(id)
                .map_or(self.scene.items.len(), |p| p + 1);
            self.scene.items.insert(at, crate::Item::from(copy));
            copies.push(copy_id);
        }
        let primary = copies.pop();
        self.scene.selection = crate::Selection {
            item: primary,
            also: copies.into_iter().collect(),
            mode: self.scene.selection.mode,
            ..Default::default()
        };
        self.record("Duplicate and Freeze".into(), before);
        Ok(())
    }
}

/// A cloth to freeze: its id, its simulated points in its own space and
/// what the simulation tore or burnt.
type Frozen = (
    u64,
    Vec<glam::DVec3>,
    Option<std::sync::Arc<crate::physics_cloth::ClothCut>>,
);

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
        "rideOn" => ClothEdit::RideOn(optional_id(a)?),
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
        "pushBodies" => ClothEdit::PushBodies(boolean(a)?),
        "meetCloths" => ClothEdit::MeetCloths(boolean(a)?),
        "shape" => ClothEdit::Shape(number(a)?),
        "massPerLength" => ClothEdit::MassPerLength(number(a)?),
        "substeps" => ClothEdit::Substeps(whole(a, "substeps")?),
        "passes" => ClothEdit::Passes(whole(a, "passes")?),
        "solid" => ClothEdit::Solid(SolidEdit::On(boolean(a)?)),
        "tetSize" => ClothEdit::Solid(SolidEdit::TetSize(number(a)?)),
        "density" => ClothEdit::Solid(SolidEdit::Density(number(a)?)),
        "stiffness" => ClothEdit::Solid(SolidEdit::Stiffness(number(a)?)),
        "poisson" => ClothEdit::Solid(SolidEdit::Poisson(number(a)?)),
        "cage" => ClothEdit::Solid(SolidEdit::Cage(boolean(a)?)),
        "strands" => ClothEdit::Strand(StrandEdit::Enabled(boolean(a)?)),
        "strandTwist" => ClothEdit::Strand(StrandEdit::TwistScale(number(a)?)),
        "rootsFollow" => ClothEdit::Strand(StrandEdit::RootsFollow(boolean(a)?)),
        "styleHold" => ClothEdit::Strand(StrandEdit::StyleHold(number(a)?)),
        "styleTip" => ClothEdit::Strand(StrandEdit::StyleTip(number(a)?)),
        "strandVolume" => ClothEdit::Strand(StrandEdit::Volume(boolean(a)?)),
        "volumeCell" => ClothEdit::Strand(StrandEdit::VolumeCell(number(a)?)),
        "volumeFriction" => ClothEdit::Strand(StrandEdit::VolumeFriction(number(a)?)),
        "volumeRepulsion" => ClothEdit::Strand(StrandEdit::VolumeRepulsion(number(a)?)),
        "tubeSides" => ClothEdit::Strand(StrandEdit::TubeSides(whole(a, "tubeSides")?)),
        "velocity" => ClothEdit::Velocity(vector(a)?),
        "value" => {
            let (name, v) = crate::physics_values::args(a)?;
            ClothEdit::Value(name, v)
        }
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
    let points = points_arg(e, a, item)?;
    Ok(ClothCommand::Pin {
        item,
        points,
        pinned: flag(a, "pinned")?,
    })
}

/// `operandi.physics.cloth.attach body:<item>`: the cloth (`item:` or the
/// selected mesh), its points (`points:[...]` or the selected ones), the
/// weight map (`map:`) and `attached:false` to take them off.
fn attach_command(e: &Editor, a: &Args) -> Result<ClothCommand> {
    let item = match id_arg(a, "item")? {
        Some(id) => id,
        None => e
            .scene
            .selection
            .item
            .ok_or("Select the points of a cloth to attach")?,
    };
    let body = id_arg(a, "body")?.ok_or("body names the rigid body item")?;
    let map = match a.get("map") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Some(_) => return Err("map is a weight map's name".into()),
    };
    Ok(ClothCommand::Attach {
        item,
        body,
        map,
        points: points_arg(e, a, item)?,
        attached: flag(a, "attached")?,
    })
}

/// A true-or-false argument that is true when left out.
fn flag(a: &Args, name: &str) -> Result<bool> {
    match a.get(name) {
        None | Some(Value::Null) => Ok(true),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(format!("{name} is true or false")),
    }
}

/// `points:[...]` or, without it, the selected points of mesh `item`.
fn points_arg(e: &Editor, a: &Args, item: u64) -> Result<Vec<u32>> {
    let bad = || "points is a list of point indices".to_string();
    let index = |v: f64| {
        (v.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&v))
            .then_some(v as u32)
            .ok_or_else(bad)
    };
    Ok(match a.get("points") {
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
    })
}

/// The handler of `operandi.physics.cloth.*`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let cmd = match name {
        "operandi.physics.cloth.make" => ClothCommand::Make {
            items: items_arg(e, a)?,
            preset: ClothPreset::parse(a.get("preset").and_then(Value::as_str))?,
        },
        "operandi.physics.cloth.remove" => ClothCommand::Remove {
            items: items_arg(e, a)?,
        },
        "operandi.physics.cloth.set" => ClothCommand::Edit {
            items: items_arg(e, a)?,
            edit: cloth_edit(a)?,
        },
        "operandi.physics.cloth.pin" => pin_command(e, a)?,
        "operandi.physics.cloth.attach" => attach_command(e, a)?,
        "operandi.physics.cloth.freeze" => ClothCommand::Freeze {
            items: items_arg(e, a)?,
            duplicate: match a.get("duplicate") {
                None | Some(Value::Null) => false,
                Some(Value::Bool(b)) => *b,
                Some(_) => return Err("duplicate is true or false".into()),
            },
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
                "pushBodies": c.push_bodies,
                "meetCloths": c.meet_cloths,
                "substeps": c.substeps,
                "shape": c.shape,
                "massPerLength": c.mass_per_length,
                "method": c.method.name(),
                "passes": c.passes,
                "fill": crate::physics_cloth_solid::SolidEdit::json(&c.solid),
                "strands": c.strands,
                "velocity": c.velocity.to_array(),
                "pinned": pinned_points(&item.mesh),
                "attachments": c.attachments.iter().map(|a| json!({
                    "body": a.body,
                    "map": a.map,
                    "points": weighted_points(&item.mesh, &a.map),
                })).collect::<Vec<_>>(),
                "simulated": e.scene.cloth_points.get(item.id).is_some(),
            })
        })
        .collect()
}
