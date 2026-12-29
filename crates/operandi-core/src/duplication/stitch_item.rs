//! Stitch Mesh as items and commands (spec STM-04, STM-06, STM-08,
//! STM-13): a Stitch Generator (stitch.rs) with an Instancer under it.
//!
//! - `stitchPtGen.addNew` sets the pair up from what is selected.
//! - `add*` / `rem*` switch the variants, `freeze` makes one mesh.
//!
//! Clean rules for what looks like faults in the reference, as the spec
//! recommends: taking Cross, V or Baseball off turns the stitches back
//! ([`switch`]), a freeze hides the live stitches ([`freeze`]), and moving
//! the Stitch item moves its stitches once (that one comes with the
//! Instancer, `replica_carry::points_world`).
use super::generator::{Generator, GeneratorKind, blank_item};
use super::stitch::{BASEBALL_DOUBLE, Double, Pattern, Stitch};
use super::stitch_shapes::StitchShape;
use crate::command_exec::{opt_str, opt_u64};
use crate::curve_tools::edges_to_curves::{self as chains, EdgeCurveType};
use crate::{Command, Editor, Mesh, Result, Scene};
use glam::DVec3;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

type Args = Map<String, Value>;

/// The Edge Selection Set the stitched edges are kept in.
const EDGE_SET: &str = "Stitch Edges";
/// Said when nothing says which stitches a command is for.
const NEEDS_STITCHES: &str = "Select a Stitch Generator or its Instancer";

// ---------------------------------------------------------- scene

/// A new item in `scene`, with the next free id.
fn new_id(scene: &mut Scene) -> Result<u64> {
    if scene.next_id >= u64::MAX - 1 || scene.items.len() >= crate::MAX_SCENE_ITEMS {
        return Err("Scene item/identity budget exhausted".into());
    }
    scene.next_id += 1;
    Ok(scene.next_id - 1)
}

/// The Stitch Generator settings of `id`.
pub fn stitch_of(scene: &Scene, id: u64) -> Option<&Stitch> {
    scene.item(id)?.generator.as_deref()?.stitch.as_deref()
}

/// The Instancers that copy onto generator `id`'s points.
pub(super) fn instancers(scene: &Scene, id: u64) -> Vec<u64> {
    let reads = |i: &crate::Item| i.replicator.as_ref().is_some_and(|r| r.point_source == id);
    scene
        .items
        .iter()
        .filter(|i| reads(i))
        .map(|i| i.id)
        .collect()
}

/// Generator `id`'s stitch mesh changed from `was` to `is`: its Instancers
/// copy the new one. One set to copy something else is left alone.
pub(super) fn follow_shape(scene: &mut Scene, id: u64, was: u64, is: u64) {
    if was == is {
        return;
    }
    for instancer in instancers(scene, id) {
        if let Some(r) = scene
            .item_mut(instancer)
            .and_then(|i| i.replicator.as_deref_mut())
            && r.prototype == was
        {
            r.prototype = is;
        }
    }
}

/// `copy`, a duplicated branch's copy of an item of `scene`, reads the
/// copies of its stitch items (`new_id`: old to new), so a duplicated
/// Stitch item has stitches of its own.
pub(super) fn keep_together(scene: &Scene, copy: &mut crate::Item, new_id: &BTreeMap<u64, u64>) {
    let to = |id: u64| new_id.get(&id).copied().unwrap_or(id);
    if let Some(g) = copy.generator.as_deref_mut()
        && g.stitch.is_some()
    {
        g.repoint(to);
    }
    if let Some(r) = copy.replicator.as_deref_mut()
        && stitch_of(scene, r.point_source).is_some()
    {
        r.point_source = to(r.point_source);
        r.prototype = to(r.prototype);
    }
}

impl Scene {
    /// A Stitch Generator with its Instancer under it, nothing picked yet.
    /// The generator is the last item; the selection is left alone.
    /// Returns its id.
    pub fn add_stitches(&mut self) -> Result<u64> {
        let instancer = self.add_replicator()?;
        let id = self.add_generator(GeneratorKind::Stitch)?;
        if let Some(item) = self.item_mut(instancer) {
            item.parent = Some(id);
            if let Some(r) = item.replicator.as_deref_mut() {
                r.point_source = id;
            }
        }
        Ok(id)
    }
}

/// Gives generator `id` one of the built-in stitches: a hidden mesh under
/// it that can be edited like any other.
fn give_shape(scene: &mut Scene, id: u64, shape: StitchShape) -> Result<()> {
    let mesh = new_id(scene)?;
    let mut item = blank_item(mesh, scene.free_name(shape.label()));
    item.mesh = shape.mesh().into();
    item.parent = Some(id);
    item.visible = false;
    scene.items.push(crate::Item::from(item));
    use_mesh(scene, id, mesh)
}

/// Generator `id` lays copies of mesh item `mesh`.
fn use_mesh(scene: &mut Scene, id: u64, mesh: u64) -> Result<()> {
    let stitch = stitch_mut(scene, id)?;
    let was = std::mem::replace(&mut stitch.mesh, mesh);
    follow_shape(scene, id, was, mesh);
    Ok(())
}

fn generator_mut(scene: &mut Scene, id: u64) -> Result<&mut Generator> {
    scene
        .item_mut(id)
        .and_then(|i| i.generator.as_deref_mut())
        .ok_or_else(|| NEEDS_STITCHES.into())
}

fn stitch_mut(scene: &mut Scene, id: u64) -> Result<&mut Stitch> {
    generator_mut(scene, id)?
        .stitch
        .as_deref_mut()
        .ok_or_else(|| NEEDS_STITCHES.into())
}

/// The Stitch Generator the command is for: `item`, else the active item,
/// or the one an Instancer among them reads.
fn target(scene: &Scene, a: &Args) -> Result<u64> {
    let id = opt_u64(a, "item")?.or(scene.selection.item);
    let id = id.ok_or(NEEDS_STITCHES)?;
    let read = scene.item(id).and_then(|i| i.replicator.as_deref());
    [Some(id), read.map(|r| r.point_source)]
        .into_iter()
        .flatten()
        .find(|&id| stitch_of(scene, id).is_some())
        .ok_or_else(|| NEEDS_STITCHES.into())
}

// ---------------------------------------------------------- add

/// What the stitches run along.
#[derive(Clone, Copy, PartialEq)]
enum Along {
    /// The curves in the source mesh.
    Curves,
    /// The active mesh's selected edges, followed live.
    Edges,
    /// One smooth curve made from the selected edges, on its own.
    Unlinked,
    /// An empty mesh for curves still to be drawn.
    New,
}

/// What new stitches are made from.
struct Parts {
    along: Along,
    /// The mesh with the curves or edges; nothing yet for [`Along::New`].
    source: u64,
    surface: u64,
    mesh: Option<u64>,
}

/// Whether mesh `id` holds curves and no polygons.
pub fn only_curves(scene: &Scene, id: u64) -> bool {
    scene.item(id).is_some_and(|i| {
        !i.mesh.faces.is_empty()
            && (0..i.mesh.faces.len()).all(|f| crate::curve_convert::curve_of(&i.mesh, f).is_some())
    })
}

/// The parts from the arguments, the rest from the selection. In Edge mode
/// with edges selected: those edges, on the mesh they are in, and another
/// selected mesh as the stitch. Otherwise the selected mesh of curves,
/// then the alignment mesh and the stitch mesh in the order picked.
fn parts(scene: &Scene, a: &Args) -> Result<Parts> {
    let mesh_arg = |key: &str| -> Result<Option<u64>> {
        let id = opt_u64(a, key)?;
        match id {
            Some(id) if !scene.item(id).is_some_and(|i| i.is_mesh()) => {
                Err(format!("{key} is a mesh item's id"))
            }
            id => Ok(id),
        }
    };
    let (source, surface, mesh) = (
        mesh_arg("source")?,
        mesh_arg("surface")?,
        mesh_arg("stitch")?,
    );
    let edges_picked =
        scene.selection.mode == crate::Mode::Edge && !scene.selection.edges.is_empty();
    let along = match opt_str(a, "along")? {
        Some("curves") => Along::Curves,
        Some("edges") => Along::Edges,
        Some("unlinked") => Along::Unlinked,
        Some("new") => Along::New,
        Some(other) => {
            return Err(format!(
                "along is curves, edges, unlinked or new, not {other}"
            ));
        }
        None if source.is_none() && edges_picked => Along::Edges,
        None => Along::Curves,
    };
    let named = [source, surface, mesh];
    let mut picked: Vec<u64> = scene.picked_items();
    picked.retain(|&id| scene.item(id).is_some_and(|i| i.is_mesh()) && !named.contains(&Some(id)));
    if along == Along::New {
        let mut rest = picked.into_iter();
        let surface = surface.or_else(|| rest.next());
        return Ok(Parts {
            along,
            source: 0,
            surface: surface.ok_or("Select the mesh the stitches rest on")?,
            mesh: mesh.or_else(|| rest.next()),
        });
    }
    if along != Along::Curves {
        let active = scene.active().filter(|i| i.is_mesh()).map(|i| i.id);
        let source = active
            .filter(|_| edges_picked)
            .ok_or("Select the edges to stitch along first, in Edge mode")?;
        picked.retain(|&id| id != source);
        return Ok(Parts {
            along,
            source,
            surface: surface.unwrap_or(source),
            mesh: mesh.or(picked.first().copied()),
        });
    }
    let source = match source {
        Some(id) => id,
        None => {
            let at = picked.iter().position(|&id| only_curves(scene, id)).ok_or(
                "Select a mesh of curves to stitch along and the mesh to stitch on, or edges in Edge mode",
            )?;
            picked.remove(at)
        }
    };
    let mut rest = picked.into_iter();
    let surface = surface
        .or_else(|| rest.next())
        .ok_or("Select the mesh the stitches rest on as well as the curves")?;
    Ok(Parts {
        along,
        source,
        surface,
        mesh: mesh.or_else(|| rest.next()),
    })
}

/// Saves the selected edges of mesh `id` as a set of their own, on the
/// mesh it is an instance of when it is one. Returns the set's name.
fn save_edges(scene: &mut Scene, id: u64) -> Result<String> {
    let edges = scene.selection.edges.iter().copied().collect();
    let owner = scene.instance_source(id).unwrap_or(id);
    let item = scene.item_mut(owner).ok_or("Missing mesh")?;
    let sets = &mut item.mesh.attributes.edge_sets;
    let name = crate::user_defaults::free_name(EDGE_SET, |n| sets.contains_key(n));
    sets.insert(name.clone(), edges);
    scene.sync_instances(None);
    Ok(name)
}

/// The selected edges of mesh `id` as smooth curves in a mesh of their
/// own, beside the Stitch item. (Under it, as the reference has it, moving
/// the item would drag the curves along the surface.)
fn unlinked_curves(scene: &mut Scene, id: u64) -> Result<u64> {
    let world = scene.world_matrix(id)?;
    let item = scene.item(id).ok_or("Missing mesh")?;
    let edges: Vec<(u32, u32)> = scene.selection.edges.iter().copied().collect();
    let at = |v: u32| item.mesh.vertices[v as usize];
    let curves: Vec<_> = chains::edge_chains(&edges, at)
        .into_iter()
        .map(|(run, closed)| {
            let points: Vec<DVec3> = (run.into_iter())
                .map(|v| world.transform_point3(at(v)))
                .collect();
            let weight = chains::DEFAULT_BEZIER_WEIGHT;
            chains::chain_curve(&points, closed, EdgeCurveType::Spline, weight)
        })
        .collect();
    let mut mesh = Mesh::default();
    chains::add_curves(&mut mesh, &curves);
    mesh.validate()?;
    let name = item.name.clone();
    add_curve_source(scene, &name, mesh)
}

/// Adds `mesh` as the item "<name>_CurveSource" and returns its id.
fn add_curve_source(scene: &mut Scene, name: &str, mesh: Mesh) -> Result<u64> {
    let name = scene.free_name(&format!("{name}_CurveSource"));
    let curve = new_id(scene)?;
    let mut item = blank_item(curve, name);
    item.mesh = mesh.into();
    scene.items.push(crate::Item::from(item));
    Ok(curve)
}

fn add_new(e: &mut Editor, a: &Args) -> Result<()> {
    let before = e.scene.clone();
    let mut scene = e.scene.clone();
    scene.next_id = scene.next_id.max(e.next_item_id);
    let shape = opt_str(a, "shape")?.map(StitchShape::named).transpose()?;
    let mut parts = parts(&scene, a)?;
    let edges = match parts.along {
        Along::Curves => None,
        Along::Edges => Some(save_edges(&mut scene, parts.source)?),
        Along::Unlinked => {
            parts.source = unlinked_curves(&mut scene, parts.source)?;
            None
        }
        Along::New => {
            let surface = scene.item(parts.surface).ok_or("Missing mesh")?;
            let name = surface.name.clone();
            parts.source = add_curve_source(&mut scene, &name, Mesh::default())?;
            None
        }
    };
    let id = scene.add_stitches()?;
    let surface = scene.item(parts.surface).ok_or("Missing mesh")?;
    let name = match opt_str(a, "name")? {
        Some(name) if !name.trim().is_empty() => name.trim().to_owned(),
        _ => format!("{}_StitchItem", surface.name),
    };
    let name = scene.free_name(&name);
    scene.item_mut(id).ok_or(NEEDS_STITCHES)?.name = name;
    generator_mut(&mut scene, id)?.source = parts.source;
    let stitch = stitch_mut(&mut scene, id)?;
    stitch.surface = parts.surface;
    stitch.edges = edges;
    match (parts.mesh, shape) {
        (Some(mesh), None) => use_mesh(&mut scene, id, mesh)?,
        (_, shape) => give_shape(&mut scene, id, shape.unwrap_or_default())?,
    }
    let made = scene.item(id).and_then(|i| i.generator.as_deref());
    // The new mesh has no curves until some are drawn in it.
    let missing = made.and_then(|g| match parts.along {
        Along::New => super::stitch::missing_mesh(&scene, g),
        _ => super::stitch::missing(&scene, g),
    });
    if let Some(missing) = missing {
        return Err(missing);
    }
    // A new curve mesh is what comes next: it is selected, to draw in.
    let next = match parts.along {
        Along::New => parts.source,
        _ => id,
    };
    scene.select_item(Some(next));
    e.commit_replicator_edit(scene, before, "Add Stitch Mesh")
}

// ---------------------------------------------------------- variants

/// `stitch` with variant `name` switched on or off (STM-04). Double goes
/// with Cross and V; anything else is refused, as in the reference.
/// Clean rule for a reference quirk: off, the stitches turn back (there
/// they stay turned by Rotation).
fn switch(stitch: &mut Stitch, name: &str, on: bool) -> Result<()> {
    let pattern = match name {
        "Double" => {
            if on && stitch.pattern == Pattern::Baseball {
                return Err(BASEBALL_DOUBLE.into());
            }
            stitch.double = match on {
                true => Some(stitch.double.take().unwrap_or_default()),
                false => None::<Double>,
            };
            return Ok(());
        }
        "Cross" => Pattern::Cross,
        "V" => Pattern::V,
        "BBall" => Pattern::Baseball,
        _ => return Err(format!("Unknown stitch variant {name}")),
    };
    if !on {
        if stitch.pattern == pattern {
            stitch.pattern = Pattern::Straight;
        }
        return Ok(());
    }
    if stitch.pattern != pattern && stitch.pattern != Pattern::Straight {
        return Err(format!(
            "These are already {} stitches; remove that first",
            stitch.pattern.label()
        ));
    }
    if pattern == Pattern::Baseball && stitch.double.is_some() {
        return Err(BASEBALL_DOUBLE.into());
    }
    stitch.pattern = pattern;
    Ok(())
}

// ---------------------------------------------------------- freeze

/// Generator `id`'s stitches as one mesh in the world, each with its
/// polygons' materials, and the item whose smoothing it takes. `shown` is
/// the evaluated scene before copies.
fn frozen(shown: &Scene, id: u64) -> Result<(Mesh, u64)> {
    let mut pieces = Vec::new();
    let mut smoothing = 0;
    for instancer in instancers(shown, id) {
        for copy in super::replicator::copies(shown, instancer, false) {
            let source = shown.item(copy.source).filter(|i| i.is_mesh());
            let source = source.ok_or("Only stitches that are meshes can be frozen")?;
            smoothing = copy.source;
            pieces.push(super::duplicate::transformed_copy(
                &source.mesh,
                copy.world,
                false,
            ));
        }
    }
    if pieces.is_empty() {
        let g = shown.item(id).and_then(|i| i.generator.as_deref());
        return Err(g
            .and_then(|g| super::stitch::missing(shown, g))
            .unwrap_or_else(|| "There are no stitches to freeze".into()));
    }
    Ok((super::duplicate::concat(pieces)?, smoothing))
}

fn freeze(e: &mut Editor, a: &Args) -> Result<()> {
    let id = target(&e.scene, a)?;
    let (mesh, smoothing) = {
        let shown = e.before_replicators(crate::evaluate::Purpose::Final);
        frozen(&shown, id)?
    };
    let before = e.scene.clone();
    let mut scene = e.scene.clone();
    scene.next_id = scene.next_id.max(e.next_item_id);
    let name = match opt_str(a, "name")? {
        Some(name) if !name.trim().is_empty() => name.trim().to_owned(),
        _ => {
            let surface = stitch_of(&scene, id).and_then(|s| scene.item(s.surface));
            format!("Stitches_{}", surface.map_or("Mesh", |i| i.name.as_str()))
        }
    };
    let made = new_id(&mut scene)?;
    let mut item = blank_item(made, scene.free_name(&name));
    item.mesh = mesh.into();
    item.subdivision = scene.item(smoothing).and_then(|i| i.subdivision.clone());
    scene.items.push(crate::Item::from(item));
    // Clean rule for a reference quirk: the live stitches hide, so they
    // don't show through the frozen ones.
    for live in instancers(&scene, id).into_iter().chain([id]) {
        if let Some(item) = scene.item_mut(live) {
            item.visible = false;
        }
    }
    scene.select_item(Some(made));
    e.commit_replicator_edit(scene, before, "Freeze Stitches")
}

/// The script entry point of every `stitchPtGen.*` command and of
/// `operandi.stitch.shape`.
pub(crate) fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    e.require_idle()?;
    let word = name.rsplit('.').next().unwrap_or(name);
    match word {
        "addNew" => add_new(e, a)?,
        "freeze" => freeze(e, a)?,
        "shape" => {
            let id = target(&e.scene, a)?;
            let shape = StitchShape::named(crate::command_exec::req_str(a, "shape")?)?;
            let before = e.scene.clone();
            let mut scene = e.scene.clone();
            scene.next_id = scene.next_id.max(e.next_item_id);
            give_shape(&mut scene, id, shape)?;
            e.commit_replicator_edit(scene, before, "Add Stitch Shape")?;
        }
        "addEyes" | "remEyes" => {
            let id = target(&e.scene, a)?;
            let before = e.scene.clone();
            let mut scene = e.scene.clone();
            // An older file's materials join the tree on its first edit.
            scene.adopt_render_tree();
            let label = if word == "addEyes" {
                super::stitch_holes::add(&mut scene, id)?;
                "Add Stitch Holes"
            } else {
                super::stitch_holes::remove(&mut scene, id)?;
                "Remove Stitch Holes"
            };
            e.commit_replicator_edit(scene, before, label)?;
        }
        _ => {
            let (variant, on) = match (word.strip_prefix("add"), word.strip_prefix("rem")) {
                (Some(v), _) => (v, true),
                (_, Some(v)) => (v, false),
                _ => return Err(format!("Unknown stitch command {name}")),
            };
            let id = target(&e.scene, a)?;
            let before = e.scene.clone();
            let mut scene = e.scene.clone();
            let stitch = stitch_mut(&mut scene, id)?;
            let was = stitch.clone();
            switch(stitch, variant, on)?;
            if *stitch == was {
                return Ok(None);
            }
            let label = if on {
                "Add Stitch Variant"
            } else {
                "Remove Stitch Variant"
            };
            e.commit_replicator_edit(scene, before, label)?;
        }
    }
    Ok(None)
}
