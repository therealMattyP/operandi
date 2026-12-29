//! Work plane bookmarks (GS-42): a name on some of a mesh's polygons, and
//! nothing else. Using one selects those polygons and aligns the work plane
//! to them again, so the plane follows them wherever they went.
//!
//! The names are stored the way UV seam maps are (uv_seams.rs): in
//! `MeshAttributes::polygon_sets` under keys the selection set lists leave
//! out, so every edit that renumbers or removes polygons carries them.
//!
//! The reference also has a Set mode, which takes the name *off* the
//! selected polygons. It is left out until the maintainer decides.
use crate::mesh_attributes::MeshAttributes;
use crate::selection_sets::clean_name;
use crate::{Command, Editor, Mesh, Mode, Result, Scene};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

type Polygons = BTreeSet<u32>;

/// The polygon-set key prefix of a bookmark.
const BOOKMARK_PREFIX: &str = "#planebookmark:";
/// What a bookmark is called in messages.
const WHAT: &str = "work plane bookmark";

/// Whether a polygon set's key is a bookmark's, not a selection set's name.
pub fn is_bookmark_key(key: &str) -> bool {
    key.starts_with(BOOKMARK_PREFIX)
}

fn key(name: &str) -> String {
    format!("{BOOKMARK_PREFIX}{name}")
}

/// The polygon selection sets of a mesh, without the bookmarks that share
/// their storage: what every list, tag and exported file shows.
pub fn named_polygon_sets(
    attributes: &MeshAttributes,
) -> impl Iterator<Item = (&String, &Polygons)> {
    let sets = attributes.polygon_sets.iter();
    sets.filter(|(name, _)| !is_bookmark_key(name))
}

/// The bookmarks some polygon of `mesh` carries, by name.
pub fn bookmark_names(mesh: &Mesh) -> Vec<String> {
    let sets = mesh.attributes.polygon_sets.iter();
    sets.filter(|(_, polygons)| !polygons.is_empty())
        .filter_map(|(key, _)| key.strip_prefix(BOOKMARK_PREFIX))
        .map(str::to_owned)
        .collect()
}

/// Whether a scene file needs the version that knows bookmarks
/// (`scene-features/work_plane_bookmarks.feature`): an older Operandi would
/// list them as selection sets.
pub(crate) fn has_bookmarks(scene: &Scene) -> bool {
    scene.items.iter().any(|item| {
        let sets = &item.mesh.read_attributes().polygon_sets;
        sets.keys().any(|key| is_bookmark_key(key))
    })
}

/// A required name argument, trimmed.
fn name_in(a: &Map<String, Value>, argument: &str) -> Result<String> {
    let text = a.get(argument).and_then(Value::as_str).unwrap_or_default();
    clean_name(text, WHAT)
}

/// The four bookmark commands, each one undo step on every selected mesh
/// (GS-42b).
pub fn run(e: &mut Editor, command: &str, a: &Map<String, Value>) -> Result<Option<Command>> {
    e.require_idle()?;
    // With no mesh selected the last selected one counts (GS-42b, VP-04).
    let selection = e.scene.selection.clone();
    e.scene.adopt_last_mesh();
    let done = run_on_selected(e, command, a);
    if done.is_err() {
        e.scene.selection = selection;
    }
    done.map(|()| None)
}

fn run_on_selected(e: &mut Editor, command: &str, a: &Map<String, Value>) -> Result<()> {
    let name = name_in(a, "name")?;
    if e.scene.active_meshes().is_empty() {
        return Err("Select a mesh".into());
    }
    match command {
        "operandi.workPlane.addBookmark" => add(e, &name)?,
        "operandi.workPlane.removeBookmark" => remove(e, &name)?,
        "operandi.workPlane.renameBookmark" => rename(e, &name, &name_in(a, "to")?)?,
        "operandi.workPlane.useBookmark" => {
            let plane = a.get("plane").and_then(Value::as_u64).unwrap_or(0);
            use_bookmark(e, &name, u8::try_from(plane.min(2)).unwrap_or(0))?;
        }
        _ => return Err(format!("Unknown {WHAT} command {command}")),
    }
    Ok(())
}

/// The selected polygons of each selected mesh; `None` when there is no
/// selected polygon on any of them.
fn selected(e: &Editor) -> Option<BTreeMap<u64, Polygons>> {
    let selection = &e.scene.selection;
    if selection.mode != Mode::Polygon {
        return None;
    }
    let meshes = e.scene.active_meshes().into_iter();
    let picked: BTreeMap<_, _> = meshes
        .map(|id| (id, selection.faces_of(id).iter().copied().collect()))
        .collect();
    picked
        .values()
        .any(|p: &Polygons| !p.is_empty())
        .then_some(picked)
}

/// The polygons of mesh `id` that carry the bookmark.
fn carriers(e: &Editor, id: u64, name: &str) -> Polygons {
    let item = e.scene.item(id);
    item.and_then(|i| i.mesh.attributes.polygon_sets.get(&key(name)).cloned())
        .unwrap_or_default()
}

/// The selected meshes that carry the bookmark, each with its polygons.
fn found(e: &Editor, name: &str) -> Result<Vec<(u64, Polygons)>> {
    let meshes = e.scene.active_meshes().into_iter();
    let found: Vec<_> = meshes
        .map(|id| (id, carriers(e, id, name)))
        .filter(|(_, polygons)| !polygons.is_empty())
        .collect();
    if found.is_empty() {
        return Err(format!("The selected mesh has no {WHAT} named “{name}”"));
    }
    Ok(found)
}

/// Give bookmarks (mesh, name) new polygons, as one undo step. An empty
/// one goes.
fn store(e: &mut Editor, step: &str, changes: Vec<(u64, &str, Polygons)>) -> Result<()> {
    let before = e.scene.clone();
    for (id, name, polygons) in changes {
        let item = e.scene.item_mut(id).ok_or("Missing mesh")?;
        let sets = &mut item.mesh.attributes.polygon_sets;
        if polygons.is_empty() {
            sets.remove(&key(name));
        } else {
            sets.insert(key(name), polygons);
        }
    }
    if e.scene == before {
        return Ok(());
    }
    if let Err(error) = e.scene.validate() {
        e.scene = before;
        return Err(error);
    }
    e.record(step.into(), before);
    Ok(())
}

/// Name the selected polygons, or every polygon of the selected meshes
/// when none is selected on any of them.
fn add(e: &mut Editor, name: &str) -> Result<()> {
    let picked = selected(e);
    let mut changes = Vec::new();
    for id in e.scene.active_meshes() {
        let polygons = match &picked {
            Some(picked) => picked[&id].clone(),
            None => {
                let item = e.scene.item(id).ok_or("Missing mesh")?;
                (0..item.mesh.faces.len() as u32).collect()
            }
        };
        if !polygons.is_empty() {
            let mut all = carriers(e, id, name);
            all.extend(polygons);
            changes.push((id, name, all));
        }
    }
    if changes.is_empty() {
        return Err("There are no polygons to bookmark".into());
    }
    store(e, "Add Work Plane Bookmark", changes)
}

/// Take the name off the selected meshes, whatever polygons are selected.
fn remove(e: &mut Editor, name: &str) -> Result<()> {
    let found = found(e, name)?.into_iter();
    let changes = found.map(|(id, _)| (id, name, Polygons::new())).collect();
    store(e, "Remove Work Plane Bookmark", changes)
}

/// Rename the bookmark on the selected polygons, or on all that carry it
/// when none is selected.
fn rename(e: &mut Editor, name: &str, to: &str) -> Result<()> {
    let picked = selected(e);
    let mut changes = Vec::new();
    for (id, old) in found(e, name)? {
        let (moved, kept): (Polygons, Polygons) = (old.into_iter())
            .partition(|polygon| picked.as_ref().is_none_or(|p| p[&id].contains(polygon)));
        if !moved.is_empty() {
            let mut joined = carriers(e, id, to);
            joined.extend(moved);
            changes.extend([(id, name, kept), (id, to, joined)]);
        }
    }
    if changes.is_empty() {
        return Err(format!("No selected polygon carries the {WHAT} “{name}”"));
    }
    if name == to {
        return Ok(());
    }
    store(e, "Rename Work Plane Bookmark", changes)
}

/// Select the bookmark's polygons on every selected mesh and align the
/// work plane to them together, one undo step. `view_plane` is the
/// fallback when none of them can be fitted (`workplane_fit::fit_across`).
fn use_bookmark(e: &mut Editor, name: &str, view_plane: u8) -> Result<()> {
    let found: Vec<(u64, Vec<u32>)> = (found(e, name)?.into_iter())
        .map(|(id, polygons)| (id, polygons.into_iter().collect()))
        .collect();
    let before = e.scene.clone();
    e.scene.clear_active_components(Mode::Polygon);
    let selection = &mut e.scene.selection;
    for (id, polygons) in &found {
        let mut components = selection.take_components(*id);
        components.faces = polygons.clone().into();
        selection.put_components(*id, components);
    }
    selection.mode = Mode::Polygon;
    selection.tag = None;
    e.scene.workplane = crate::workplane_fit::fit_across(&e.scene, &found, view_plane);
    if e.scene != before {
        e.record("Use Work Plane Bookmark".into(), before);
    }
    Ok(())
}
