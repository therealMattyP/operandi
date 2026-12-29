//! Export Selected Layers: which items go into the file, and in what shape
//! (spec `export-selected-layers`, rules X, S, H, D, T, M, F and N).
//!
//! Every rule works on a cut-down copy of the evaluated scene, which the
//! normal writers then write, so no format needs code of its own here.
//!
//! Three measured results lose data (spec section 9) and are built the
//! other way on purpose: items keep their place ([`KEEP_PLACE`]), a lone
//! instance keeps its mesh, and hidden meshes keep theirs.
use super::{ExportFormat, ExportReport, GltfExportType, IoOptions, export};
use super::{io_options, set_io_options};
use crate::camera_light::{self, LightSettings};
use crate::item_delete::{ChildrenOnDelete, NOTHING_SELECTED, unplaced_note};
use crate::shader_tree::{NodeId, NodeKind};
use crate::{Result, Scene};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// An item written without its parent stays where it is in the scene. Off,
/// it keeps its local transform and so moves, as measured (T1).
const KEEP_PLACE: bool = true;

/// The dialog's settings (X2) besides the format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectedOptions {
    /// Every mesh layer, whatever is selected (S5).
    pub all_layers: bool,
    /// A file per layer, named after it (N2).
    pub separate: bool,
    /// Leave out children, material settings and the default camera and
    /// light (H2, D2, M2).
    pub just_layers: bool,
}

/// One file to write: the items picked for it, and where it goes.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerFile {
    pub items: Vec<u64>,
    pub path: PathBuf,
}

/// The files an export writes. `path` is the file, or with `separate` the
/// folder. Lets the app ask before replacing files that exist.
pub fn files(
    scene: &Scene,
    selected: &[u64],
    path: &Path,
    format: ExportFormat,
    options: SelectedOptions,
) -> Result<Vec<LayerFile>> {
    let picked: HashSet<u64> = selected.iter().copied().collect();
    let items: Vec<u64> = scene
        .items
        .iter()
        .filter(|i| match options.all_layers {
            true => i.is_mesh() && i.instance_of.is_none(),
            false => picked.contains(&i.id),
        })
        .map(|i| i.id)
        .collect();
    if items.is_empty() {
        return Err(match options.all_layers {
            true => "The scene has no mesh layers to export".into(),
            false => NOTHING_SELECTED.into(),
        });
    }
    if !options.separate {
        return Ok(vec![LayerFile {
            items,
            path: path.to_path_buf(),
        }]);
    }
    // N3: equal names are numbered. Letter case doesn't tell files apart on
    // a Mac or on Windows.
    let mut taken: HashSet<String> = HashSet::new();
    Ok(items
        .into_iter()
        .map(|id| {
            let name = scene.item(id).map_or("", |i| i.name.as_str());
            let free = std::iter::once(name.to_owned())
                .chain((2..).map(|n| format!("{name} ({n})")))
                .find(|n| taken.insert(n.to_lowercase()))
                .unwrap_or_default();
            LayerFile {
                items: vec![id],
                // A name with a slash is refused before it is written.
                path: path.join(format!("{free}.{}", format.extension())),
            }
        })
        .collect())
}

/// The items one file holds, from the ones picked for it (H1 to H4, F1).
fn contents(
    scene: &Scene,
    file: &[u64],
    format: ExportFormat,
    o: SelectedOptions,
) -> BTreeSet<u64> {
    let alone = file.len() == 1 && (o.separate || !o.all_layers);
    let children = if alone && !o.just_layers && format != ExportFormat::Obj {
        ChildrenOnDelete::Delete
    } else {
        ChildrenOnDelete::MoveToRoot
    };
    let mut keep = scene.deleted_with(file, children);
    scene.keep_copies(&mut keep);
    keep
}

/// Whether `format`'s writer keeps hidden items and marks them hidden. The
/// others leave hidden items out, so those are written shown.
fn marks_hidden(format: ExportFormat) -> bool {
    use ExportFormat::{Lwo, Lwo3, Lws, Lxo};
    format.is_usd() || matches!(format, Lxo | Lwo | Lwo3 | Lws)
}

/// A copy of `scene` holding only `keep`. An item whose direct parent
/// stays behind goes to the top level (H5 to H7).
fn cut_down(scene: &Scene, keep: &BTreeSet<u64>, notes: &mut Vec<String>) -> Result<Scene> {
    let mut out = scene.clone();
    // USD samples animation from the whole document, so that an item still
    // follows an animated parent that isn't written.
    if out.animation.rig.source.is_none() && !out.animation.channels.is_empty() {
        out.animation.rig.source = Some(Arc::new(scene.clone()));
    }
    if !KEEP_PLACE {
        for item in scene.items.iter().filter(|i| keep.contains(&i.id)) {
            if item.parent.is_some_and(|p| !keep.contains(&p)) {
                out.set_parent(item.id, None, false)?;
            }
        }
    }
    let doomed: Vec<u64> = (scene.items.iter())
        .map(|i| i.id)
        .filter(|id| !keep.contains(id))
        .collect();
    if !doomed.is_empty() {
        let locators = out.environment_locators(&doomed);
        let unplaced = out.delete_items(&doomed, ChildrenOnDelete::MoveToRoot)?;
        out.drop_environment_locators(&locators);
        notes.extend(unplaced_note(&unplaced));
        out.share_among_orphans(scene);
    }
    Ok(out)
}

/// Shows every item, for writers that leave hidden ones out.
fn show_hidden(scene: &mut Scene, notes: &mut Vec<String>) {
    let mut hidden = 0;
    for item in &mut scene.items {
        hidden += usize::from(!item.visible && item.is_mesh());
        item.visible = true;
        item.hides_children = false;
    }
    if hidden > 0 {
        notes.push(format!(
            "{hidden} hidden layer(s) written as visible: this format can't mark them hidden"
        ));
    }
}

/// LXO files can't hold an empty item above others yet (LXE-Q04): takes
/// such groups out and leaves their children where they are.
fn drop_empty_parents(scene: &mut Scene, notes: &mut Vec<String>) -> Result<()> {
    let parents: BTreeSet<u64> = scene.items.iter().filter_map(|i| i.parent).collect();
    let empty: Vec<u64> = (scene.items.iter())
        .filter(|i| i.mesh.faces.is_empty() && parents.contains(&i.id))
        .map(|i| i.id)
        .collect();
    if !empty.is_empty() {
        let unplaced = scene.delete_items(&empty, ChildrenOnDelete::MoveToRoot)?;
        notes.extend(unplaced_note(&unplaced));
        notes.push(format!(
            "{} group(s) left out, their contents kept in place",
            empty.len()
        ));
    }
    Ok(())
}

/// M2: polygons keep their material names; the settings go.
fn strip_materials(scene: &mut Scene) -> Result<()> {
    scene.materials.clear();
    let tree = &mut scene.shader_tree;
    let gone: Vec<NodeId> = (tree.nodes.iter())
        .filter(|n| n.parent.is_none())
        .filter(|n| {
            matches!(
                n.kind,
                NodeKind::Group(_)
                    | NodeKind::Folder
                    | NodeKind::Texture(_)
                    | NodeKind::NodeMaterial(_)
            )
        })
        .map(|n| n.id)
        .collect();
    if !gone.is_empty() {
        tree.remove(&gone)?;
    }
    Ok(())
}

/// D1: the new default camera and light, in the formats measured to have
/// them that Operandi writes cameras or lights to.
fn add_defaults(scene: &mut Scene, format: ExportFormat) -> Result<()> {
    let gltf = matches!(format, ExportFormat::Gltf | ExportFormat::Glb);
    if gltf || format.is_usd() {
        scene.add_camera(
            camera_light::new_scene_camera_settings(),
            camera_light::new_scene_camera_transform(),
        )?;
    }
    if format.is_usd() {
        scene.add_light(
            LightSettings::default(),
            camera_light::new_scene_light_transform(),
        )?;
    }
    Ok(())
}

/// Runs `write` with the File I/O preferences changed by `change`, then
/// puts them back.
fn with_options<T>(change: impl FnOnce(&mut IoOptions), write: impl FnOnce() -> T) -> T {
    let before = io_options();
    let mut options = before.clone();
    // The scene is the selection already: glTF's Export Type must not
    // narrow it a second time.
    options.gltf_export = GltfExportType::All;
    change(&mut options);
    set_io_options(options);
    let result = write();
    set_io_options(before);
    result
}

/// `scene.saveAs selected:true`: only `ids`, everything under them and the
/// items above them (`Scene::only_items`).
pub fn export_only(
    path: &Path,
    scene: &Scene,
    ids: &[u64],
    format: ExportFormat,
) -> Result<ExportReport> {
    let only = scene.only_items(ids)?;
    with_options(|_| {}, || export(path, &only, format))
}

/// One file of an Export Selected Layers.
fn write_file(
    scene: &Scene,
    file: &LayerFile,
    format: ExportFormat,
    options: SelectedOptions,
) -> Result<ExportReport> {
    let mut notes = Vec::new();
    let keep = contents(scene, &file.items, format, options);
    let mut only = cut_down(scene, &keep, &mut notes)?;
    if !marks_hidden(format) {
        show_hidden(&mut only, &mut notes);
    }
    if format == ExportFormat::Lxo {
        drop_empty_parents(&mut only, &mut notes)?;
    }
    if options.just_layers {
        strip_materials(&mut only)?;
    } else {
        add_defaults(&mut only, format)?;
    }
    let mut report = with_options(
        |o| o.obj_mtl_colors = !options.just_layers,
        || export(&file.path, &only, format),
    )?;
    report.notes.splice(0..0, notes);
    Ok(report)
}

/// What the writers' refusals of a scene without geometry start with.
const NOTHING_TO_WRITE: &str = "Nothing to export";

/// Export Selected Layers: write `scene` (as evaluated) by the rules above.
/// With separate files, one that fails stops the rest; the files before it
/// stay (N4). Items the format has nothing to write for (a camera as OBJ)
/// are skipped and listed.
pub fn export_layers(
    scene: &Scene,
    selected: &[u64],
    path: &Path,
    format: ExportFormat,
    options: SelectedOptions,
) -> Result<LayersReport> {
    let mut report = LayersReport::default();
    let mut skipped = Vec::new();
    let mut nothing = None;
    for file in files(scene, selected, path, format, options)? {
        let name = || {
            let item = file.items.first().and_then(|id| scene.item(*id));
            item.map_or_else(String::new, |i| i.name.clone())
        };
        if options.separate && name().contains(['/', '\\']) {
            return Err(format!(
                "\u{201c}{}\u{201d} can't be a file name: rename the layer. {} file(s) already written",
                name(),
                report.files
            ));
        }
        match write_file(scene, &file, format, options) {
            Ok(one) => {
                report.files += 1;
                report.items += one.items;
                report.polygons += one.polygons;
                for note in one.notes {
                    if !report.notes.contains(&note) {
                        report.notes.push(note);
                    }
                }
            }
            Err(e) if options.separate && e.starts_with(NOTHING_TO_WRITE) => {
                skipped.push(name());
                nothing = Some(e);
            }
            Err(e) if options.separate => {
                return Err(format!(
                    "\u{201c}{}\u{201d}: {e}. {} file(s) already written",
                    name(),
                    report.files
                ));
            }
            Err(e) => return Err(e),
        }
    }
    if let (0, Some(e)) = (report.files, nothing) {
        return Err(e);
    }
    if !skipped.is_empty() {
        report.notes.push(format!(
            "Skipped, nothing this format can hold: {}",
            skipped.join(", ")
        ));
    }
    Ok(report)
}

/// What [`export_layers`] wrote, over all its files.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayersReport {
    pub files: usize,
    pub items: usize,
    pub polygons: usize,
    pub notes: Vec<String>,
}

#[cfg(test)]
mod tests;
