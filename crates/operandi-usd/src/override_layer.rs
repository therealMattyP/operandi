//! Overrides-only USD export (USD roadmap step 5, #229): only what changed
//! in Operandi, written as a .usda layer that sublayers the files the
//! scene's items came from (their USD origins, usd_origin.rs).
//!
//! The scene is compared with a fresh import of each origin file (default
//! options, so the file's own units and up axis), item by item through the
//! prim each item stands for:
//!
//! - a moved item gets an `over` with its new local matrix;
//! - a hidden or shown item gets `visibility`;
//! - a mesh whose points moved (same polygons) gets new `points`;
//! - a mesh given one material the file uses gets a `material:binding`;
//! - a deleted item's prim is deactivated (`active = false`);
//! - an item made in Operandi is defined in full (Group Locators and
//!   meshes; a Reference item to a USD file becomes a reference arc).
//!
//! What an override can't say (new polygons, renames, a new parent, a
//! material the file doesn't have) is listed in the report; new polygons
//! can be written in full instead ([`OverrideOptions::full`]).
//!
//! Transforms: the import sees a prim's local matrix `L` as the item's
//! `M = left · S(L) · right`, where `S` scales the translation to metres
//! and `left`/`right` are the file-to-scene turn (none on a camera's or
//! light's own side, import.rs `transform_of`). So a changed item's new
//! local matrix is `L · S⁻¹(right · M_old⁻¹ · M_new · right⁻¹)`, which
//! keeps whatever the import couldn't show (a lean it flattened) as it was.
use crate::import::{self, Assets, frame};
use crate::stage::StageData;
use glam::{DMat3, DMat4, DVec3};
use operandi_core::interchange::{self, UsdImportOptions};
use operandi_core::reference_item::member_reference;
use operandi_core::usd_origin::VariantSelections;
use operandi_core::{Item, Result, Scene};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;

/// What the override layer may write beyond overrides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OverrideOptions {
    /// Write an imported mesh whose polygons changed in full (its points
    /// and polygons, with the file's maps and creases blocked), instead of
    /// leaving it out.
    pub full: bool,
}

/// What an override export wrote, and what it couldn't.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OverrideReport {
    pub moved: usize,
    pub visibility: usize,
    pub reshaped: usize,
    pub rematerialled: usize,
    pub deactivated: usize,
    pub new_items: usize,
    /// Imported meshes written in full (option `full`).
    pub written_in_full: Vec<String>,
    /// Changes the layer doesn't hold, one line each.
    pub not_written: Vec<String>,
}

impl OverrideReport {
    /// The status line, e.g. "Wrote overrides for 3 items: 2 moved, 1
    /// deleted. 1 change not written (see the report)".
    pub fn summary(&self) -> String {
        let parts: Vec<String> = [
            (self.moved, "moved"),
            (self.visibility, "shown or hidden"),
            (self.reshaped, "reshaped"),
            (self.rematerialled, "re-materialled"),
            (self.deactivated, "deleted"),
            (self.new_items, "new"),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}"))
        .collect();
        let mut text = if parts.is_empty() {
            "Wrote an empty override layer: nothing changed".to_string()
        } else {
            format!("Wrote overrides: {}", parts.join(", "))
        };
        if !self.written_in_full.is_empty() {
            let _ = write!(
                text,
                ". Written in full: {}",
                self.written_in_full.join(", ")
            );
        }
        match self.not_written.len() {
            0 => {}
            1 => {
                let _ = write!(text, ". Not written: {}", self.not_written[0]);
            }
            n => {
                let _ = write!(
                    text,
                    ". {n} changes not written: {}",
                    self.not_written.join("; ")
                );
            }
        }
        text
    }
}

/// Writes the override layer for `scene` to `path` (.usda, or .usd, which
/// may hold text). `scene` is the document's scene: its items' USD origins
/// say what each one stands for.
pub fn export_overrides(
    path: &Path,
    scene: &Scene,
    options: &OverrideOptions,
) -> Result<OverrideReport> {
    let (text, report) = override_layer(path, scene, options)?;
    interchange::refuse_scene_file(path)?;
    std::fs::write(path, text).map_err(|e| format!("Can't write {}: {e}", path.display()))?;
    Ok(report)
}

/// The layer's text, for a layer to be written at `path`.
pub fn override_layer(
    path: &Path,
    scene: &Scene,
    options: &OverrideOptions,
) -> Result<(String, OverrideReport)> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext != "usda" && ext != "usd" {
        return Err("An override layer is written as text: choose a .usda file".into());
    }
    let files: BTreeSet<&str> = scene
        .items
        .iter()
        .filter_map(|i| i.usd_origin.as_deref().map(|o| o.file.as_str()))
        .collect();
    if files.is_empty() {
        return Err(
            "Nothing in this scene came from a USD file, so there is nothing to override. \
             Use Export USD instead"
                .into(),
        );
    }
    let sources = files
        .into_iter()
        .map(|file| {
            let origins = || {
                scene
                    .items
                    .iter()
                    .filter_map(|i| i.usd_origin.as_deref())
                    .filter(|o| o.file == file)
            };
            let selections = origins()
                .next()
                .map(|o| o.selections.clone())
                .unwrap_or_default();
            let unload: Vec<String> = origins()
                .filter(|o| o.unloaded.is_some())
                .map(|o| o.prim.clone())
                .collect();
            Source::read(file, selections, &unload)
        })
        .collect::<Result<Vec<_>>>()?;
    let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut w = Writer {
        scene,
        options,
        sources: &sources,
        folder: &folder,
        root: Node::default(),
        report: OverrideReport::default(),
    };
    w.selections();
    w.overrides();
    w.deletions();
    w.new_items();
    Ok((w.text(), w.report))
}

/// An origin file: its stage and what a fresh import makes of it.
struct Source {
    file: String,
    stage: StageData,
    scene: Scene,
    scale: f64,
    turn: DMat4,
    /// Prim path to index in `stage.prims`.
    prims: HashMap<String, usize>,
    children: Vec<Vec<usize>>,
    /// Prim path to index in `scene.items`.
    items: HashMap<String, usize>,
    /// Material tag (import.rs `material_tags`) to material prim path.
    materials: HashMap<String, String>,
    /// Variant selections made in Operandi (UsdOrigin::selections).
    selections: VariantSelections,
}

/// The re-import makes no picture files.
struct NoAssets;
impl Assets for NoAssets {
    fn image_size(&self, _: &Path) -> Option<(u32, u32)> {
        None
    }
    fn copy_packaged(&self, _: &str, _: &Path) -> Result<()> {
        Err("not needed".into())
    }
}

impl Source {
    /// `file` as it shows with `selections` (variants switched in
    /// Operandi, which the layer then selects too) and `unload` (payload
    /// prims left out, which a layer can't say: loading is the opener's
    /// choice).
    fn read(file: &str, selections: VariantSelections, unload: &[String]) -> Result<Self> {
        let path = Path::new(file);
        #[cfg(feature = "usd-reader-rs")]
        let stage = if selections.is_empty() && unload.is_empty() {
            crate::read_stage(path)
        } else {
            crate::read_rs_variants::read_with(
                path,
                &crate::read_rs_variants::Composed {
                    selections: Some(&selections),
                    unload,
                    load_none: false,
                },
            )
        };
        #[cfg(not(feature = "usd-reader-rs"))]
        let stage = {
            let _ = unload;
            crate::read_stage(path)
        };
        let stage = stage.map_err(|e| format!("Can't read {file}: {e}"))?;
        let options = UsdImportOptions {
            graphs_sidecar: false,
            ..Default::default()
        };
        let scene = import::build(&stage, path, &options, &NoAssets)?.scene;
        let (scale, turn) = frame(&stage, &options);
        let prims = stage
            .prims
            .iter()
            .enumerate()
            .map(|(i, p)| (p.path.clone(), i))
            .collect();
        let mut children = vec![Vec::new(); stage.prims.len()];
        for (i, p) in stage.prims.iter().enumerate() {
            if let Some(list) = usize::try_from(p.parent)
                .ok()
                .and_then(|q| children.get_mut(q))
            {
                list.push(i);
            }
        }
        let items = scene
            .items
            .iter()
            .enumerate()
            .filter_map(|(k, i)| i.usd_origin.as_deref().map(|o| (o.prim.clone(), k)))
            .collect();
        let materials = import::material_tags(&stage)
            .into_iter()
            .zip(&stage.materials)
            .map(|(tag, m)| (tag, m.path.clone()))
            .collect();
        Ok(Self {
            file: file.to_string(),
            stage,
            scene,
            scale,
            turn,
            prims,
            children,
            items,
            materials,
            selections,
        })
    }

    /// The Mesh prims item prim `p` shows: itself, or the Mesh children it
    /// takes in (import.rs `absorbed`).
    fn mesh_prims(&self, p: usize) -> Vec<usize> {
        let prims = &self.stage.prims;
        if prims[p].mesh.is_some() {
            return vec![p];
        }
        self.children[p]
            .iter()
            .copied()
            .filter(|&c| {
                prims[c].mesh.is_some()
                    && !prims[c].resets_xform
                    && prims[c].local.is_none_or(|m| {
                        DMat4::from_cols_array(&m).abs_diff_eq(DMat4::IDENTITY, 1e-9)
                    })
            })
            .collect()
    }

    /// The points of `meshes` in the file, one list per mesh.
    fn points(&self, meshes: &[usize]) -> Option<Vec<Vec<DVec3>>> {
        meshes
            .iter()
            .map(|&m| {
                let data = self.stage.meshes.get(self.stage.prims[m].mesh?)?;
                let flat = self.stage.f32s(&data.points).ok()?;
                Some(
                    flat.as_chunks::<3>()
                        .0
                        .iter()
                        .map(|c| DVec3::new(c[0] as f64, c[1] as f64, c[2] as f64))
                        .collect(),
                )
            })
            .collect()
    }

    fn turn3(&self) -> DMat3 {
        DMat3::from_mat4(self.turn)
    }

    /// A scene point as the file writes it.
    fn to_file(&self, p: DVec3) -> DVec3 {
        self.turn3().inverse() * p / self.scale
    }

    /// `M`'s translation in file units: `S⁻¹`.
    fn unscaled(&self, mut m: DMat4) -> DMat4 {
        m.w_axis.x /= self.scale;
        m.w_axis.y /= self.scale;
        m.w_axis.z /= self.scale;
        m
    }

    /// The local matrix of a new item with transform `m`, whose parent is
    /// (`parent_lens`) or isn't a camera or light, and which is (`lens`) or
    /// isn't one.
    fn local_of_new(&self, m: DMat4, lens: bool, parent_lens: bool) -> DMat4 {
        let left = if parent_lens {
            DMat4::IDENTITY
        } else {
            self.turn
        };
        let right = if lens {
            DMat4::IDENTITY
        } else {
            self.turn.inverse()
        };
        self.unscaled(left.inverse() * m * right.inverse())
    }
}

fn lens(item: &Item) -> bool {
    item.camera.is_some() || item.light.is_some()
}

/// The layer's prims: `over`s along prim paths, with defs below them.
#[derive(Default)]
struct Node {
    children: Vec<(String, Node)>,
    meta: Vec<String>,
    attrs: Vec<String>,
    defs: Vec<String>,
}

impl Node {
    /// The node at prim path `path`, made along the way.
    fn at(&mut self, path: &str) -> &mut Node {
        let mut node = self;
        for part in path.split('/').filter(|p| !p.is_empty()) {
            let k = match node.children.iter().position(|(n, _)| n == part) {
                Some(k) => k,
                None => {
                    node.children.push((part.to_string(), Node::default()));
                    node.children.len() - 1
                }
            };
            node = &mut node.children[k].1;
        }
        node
    }

    fn render(&self, name: &str, depth: usize, out: &mut String) {
        let pad = "    ".repeat(depth);
        let _ = write!(out, "{pad}over \"{name}\"");
        meta(&self.meta, &pad, out);
        let _ = writeln!(out, "{pad}{{");
        self.body(depth + 1, out);
        let _ = writeln!(out, "{pad}}}");
    }

    fn body(&self, depth: usize, out: &mut String) {
        let pad = "    ".repeat(depth);
        for a in &self.attrs {
            let _ = writeln!(out, "{pad}{a}");
        }
        for (name, child) in &self.children {
            child.render(name, depth, out);
        }
        for d in &self.defs {
            for line in d.lines() {
                if line.is_empty() {
                    out.push('\n');
                } else {
                    let _ = writeln!(out, "{pad}{line}");
                }
            }
        }
    }
}

/// A prim's metadata block, " (\n ... \n)\n", or "\n".
fn meta(lines: &[String], pad: &str, out: &mut String) {
    if lines.is_empty() {
        out.push('\n');
        return;
    }
    out.push_str(" (\n");
    for m in lines {
        for line in m.lines() {
            let _ = writeln!(out, "{pad}    {line}");
        }
    }
    let _ = writeln!(out, "{pad})");
}

struct Writer<'a> {
    scene: &'a Scene,
    options: &'a OverrideOptions,
    sources: &'a [Source],
    folder: &'a Path,
    root: Node,
    report: OverrideReport,
}

impl Writer<'_> {
    /// The variant selections made in Operandi, as opinions.
    fn selections(&mut self) {
        for src in self.sources {
            for (prim, sets) in &src.selections {
                let node = self.root.at(prim);
                let lines: Vec<String> = sets
                    .iter()
                    .map(|(set, choice)| format!("    string {set} = \"{choice}\""))
                    .collect();
                node.meta
                    .push(format!("variants = {{\n{}\n}}", lines.join("\n")));
            }
        }
    }

    fn overrides(&mut self) {
        let (scene, sources) = (self.scene, self.sources);
        for item in document_items(scene).filter(|i| i.usd_origin.is_some()) {
            let Some(src) = source(sources, item) else {
                continue;
            };
            let prim_path = item.usd_origin.as_deref().expect("filtered").prim.clone();
            let (Some(&k), Some(&p)) = (src.items.get(&prim_path), src.prims.get(&prim_path))
            else {
                self.report.not_written.push(format!(
                    "{}: {prim_path} isn't in its file any more",
                    item.name
                ));
                continue;
            };
            let was = &src.scene.items[k];
            let mut attrs = Vec::new();
            let mut below: Vec<(String, String)> = Vec::new();
            if item.name != was.name {
                self.report.not_written.push(format!(
                    "{}: renamed (USD keeps the name {})",
                    item.name, was.name
                ));
            }
            // A new parent can't be said with an override.
            let parent_prim = |scene: &Scene, i: &Item| {
                i.parent
                    .and_then(|q| scene.item(q))
                    .map(|q| q.usd_origin.as_deref().map(|o| o.prim.clone()))
            };
            let reparented = parent_prim(scene, item) != parent_prim(&src.scene, was);
            if reparented {
                self.report
                    .not_written
                    .push(format!("{}: moved to another parent", item.name));
            }
            let (old, new) = (was.placement_matrix(), item.placement_matrix());
            let size = old
                .to_cols_array()
                .iter()
                .chain(new.to_cols_array().iter())
                .fold(1.0f64, |a, v| a.max(v.abs()));
            if !reparented && !old.abs_diff_eq(new, 1e-9 * size) {
                let right = if lens(item) {
                    DMat4::IDENTITY
                } else {
                    src.turn.inverse()
                };
                let local = src.stage.prims[p]
                    .local
                    .map_or(DMat4::IDENTITY, |m| DMat4::from_cols_array(&m));
                let change = src.unscaled(right * old.inverse() * new * right.inverse());
                attrs.extend(transform_attrs(
                    local * change,
                    src.stage.prims[p].resets_xform,
                ));
                self.report.moved += 1;
                if src.stage.prims[p].xform_samples.is_some() {
                    self.report.not_written.push(format!(
                        "{}: its animation in the file is replaced by where it is now",
                        item.name
                    ));
                }
            }
            if item.visible != was.visible {
                attrs.push(visibility(item.visible));
                // Shown again: meshes it took in that hid themselves too.
                if item.visible {
                    for m in src.mesh_prims(p) {
                        if m != p && !src.stage.prims[m].visible {
                            below.push((src.stage.prims[m].path.clone(), visibility(true)));
                        }
                    }
                }
                self.report.visibility += 1;
            }
            if item.is_mesh() && was.is_mesh() {
                self.mesh_changes(item, was, src, p, &mut below);
            }
            if !attrs.is_empty() {
                self.root.at(&prim_path).attrs.extend(attrs);
            }
            for (path, attr) in below {
                self.root.at(&path).attrs.push(attr);
            }
        }
    }

    /// Points, polygons and materials of an imported mesh item.
    fn mesh_changes(
        &mut self,
        item: &Item,
        was: &Item,
        src: &Source,
        p: usize,
        below: &mut Vec<(String, String)>,
    ) {
        let (now, then) = (&*item.mesh, &*was.mesh);
        let same_polygons = now.vertices.len() == then.vertices.len()
            && now.faces.len() == then.faces.len()
            && now
                .faces
                .iter()
                .zip(then.faces.iter())
                .all(|(a, b)| a.vertices == b.vertices);
        let meshes = src.mesh_prims(p);
        // The file's points, as the import placed them, must be the
        // item's points in order for an override to land on them.
        let file_points = src.points(&meshes);
        let lines_up = file_points.as_ref().is_some_and(|lists| {
            let flat: Vec<DVec3> = lists
                .iter()
                .flatten()
                .map(|&q| src.turn3() * q * src.scale)
                .collect();
            flat.len() == then.vertices.len()
                && flat
                    .iter()
                    .zip(&then.vertices)
                    .all(|(a, b)| a.abs_diff_eq(*b, 1e-5 * (1.0 + b.abs().max_element())))
        });
        let materials_now: Vec<&str> = now.faces.iter().map(|f| f.material.as_str()).collect();
        let materials_then: Vec<&str> = then.faces.iter().map(|f| f.material.as_str()).collect();
        if same_polygons {
            if !now
                .vertices
                .iter()
                .zip(&then.vertices)
                .all(|(a, b)| a.abs_diff_eq(*b, 1e-12 * (1.0 + b.abs().max_element())))
            {
                match (&file_points, lines_up) {
                    (Some(lists), true) => {
                        let mut at = 0;
                        for (&m, list) in meshes.iter().zip(lists) {
                            let pts = &now.vertices[at..at + list.len()];
                            at += list.len();
                            below.push((
                                src.stage.prims[m].path.clone(),
                                points_attr(pts.iter().map(|&q| src.to_file(q))),
                            ));
                        }
                        self.report.reshaped += 1;
                    }
                    _ => self.report.not_written.push(format!(
                        "{}: its points moved, but they don't line up with the file's",
                        item.name
                    )),
                }
            }
            if materials_now != materials_then {
                self.bind(item, src, &meshes, &materials_now, below);
            }
            return;
        }
        // New polygons: only in full.
        if !self.options.full {
            self.report.not_written.push(format!(
                "{}: its polygons changed (choose Write changed meshes in full to include it)",
                item.name
            ));
            return;
        }
        let [m] = meshes.as_slice() else {
            self.report.not_written.push(format!(
                "{}: its polygons changed, and it shows {} meshes from the file",
                item.name,
                meshes.len()
            ));
            return;
        };
        let path = src.stage.prims[*m].path.clone();
        let mut attrs = vec![
            points_attr(now.vertices.iter().map(|&q| src.to_file(q))),
            counts_attr(now),
            indices_attr(now),
            "uniform token orientation = \"rightHanded\"".to_string(),
        ];
        // What the file had per point or polygon no longer fits.
        if let Some(data) = src.stage.prims[*m]
            .mesh
            .and_then(|i| src.stage.meshes.get(i))
        {
            if data.normals.is_some() {
                attrs.push("normal3f[] normals = None".into());
                attrs.push("normal3f[] primvars:normals = None".into());
            }
            for pv in &data.primvars {
                if !pv.name.is_empty() && !pv.ty.is_empty() {
                    attrs.push(format!("{}[] primvars:{} = None", pv.ty, pv.name));
                    attrs.push(format!("int[] primvars:{}:indices = None", pv.name));
                }
            }
            for (present, attr) in [
                (data.crease_indices.is_some(), "int[] creaseIndices"),
                (data.crease_lengths.is_some(), "int[] creaseLengths"),
                (
                    data.crease_sharpnesses.is_some(),
                    "float[] creaseSharpnesses",
                ),
                (data.corner_indices.is_some(), "int[] cornerIndices"),
                (
                    data.corner_sharpnesses.is_some(),
                    "float[] cornerSharpnesses",
                ),
                (data.holes.is_some(), "int[] holeIndices"),
            ] {
                if present {
                    attrs.push(format!("{attr} = None"));
                }
            }
        }
        for sub in &src.stage.prims[*m].subsets {
            self.root
                .at(&format!("{path}/{}", sub.name))
                .meta
                .push("active = false".into());
        }
        for a in attrs {
            below.push((path.clone(), a));
        }
        self.report.written_in_full.push(item.name.clone());
        if materials_now != materials_then {
            self.bind(item, src, &meshes, &materials_now, below);
        }
    }

    /// One of the file's materials on every polygon: a binding on each
    /// mesh prim (and on its subsets, which would win).
    fn bind(
        &mut self,
        item: &Item,
        src: &Source,
        meshes: &[usize],
        materials: &[&str],
        below: &mut Vec<(String, String)>,
    ) {
        let one = materials
            .first()
            .filter(|&&m| materials.iter().all(|x| x == &m));
        let Some(material) = one.and_then(|m| src.materials.get(*m)) else {
            self.report.not_written.push(format!(
                "{}: its materials changed to ones the file doesn't use",
                item.name
            ));
            return;
        };
        for &m in meshes {
            let path = &src.stage.prims[m].path;
            let node = self.root.at(path);
            node.meta
                .push("prepend apiSchemas = [\"MaterialBindingAPI\"]".into());
            below.push((path.clone(), binding(material)));
            for sub in &src.stage.prims[m].subsets {
                if sub.material >= 0 {
                    below.push((format!("{path}/{}", sub.name), binding(material)));
                }
            }
        }
        self.report.rematerialled += 1;
    }

    /// Deactivates the prims of deleted items (the topmost of each deleted
    /// branch).
    fn deletions(&mut self) {
        let scene = self.scene;
        for src in self.sources {
            let kept: BTreeSet<&str> = document_items(scene)
                .filter_map(|i| i.usd_origin.as_deref())
                .filter(|o| o.file == src.file)
                .map(|o| o.prim.as_str())
                .collect();
            let gone = |i: &Item| {
                i.usd_origin
                    .as_deref()
                    .is_some_and(|o| !kept.contains(o.prim.as_str()))
            };
            for item in &src.scene.items {
                if !gone(item) {
                    continue;
                }
                let parent_gone = item
                    .parent
                    .and_then(|q| src.scene.item(q))
                    .is_some_and(gone);
                if parent_gone {
                    continue;
                }
                let path = &item.usd_origin.as_deref().expect("gone").prim;
                self.root.at(path).meta.push("active = false".into());
                self.report.deactivated += 1;
            }
        }
    }

    /// Defines the items made in Operandi, below their parent's prim.
    fn new_items(&mut self) {
        let (scene, sources) = (self.scene, self.sources);
        let fresh = |i: &Item| i.usd_origin.is_none();
        let roots: Vec<&Item> = document_items(scene)
            .filter(|i| fresh(i))
            .filter(|i| {
                i.parent
                    .and_then(|q| scene.item(q))
                    .is_none_or(|q| !fresh(q))
            })
            .collect();
        let mut taken: HashMap<String, BTreeSet<String>> = HashMap::new();
        for item in roots {
            let parent = item.parent.and_then(|q| scene.item(q));
            let (src, at) = match parent {
                Some(q) => match source(sources, q) {
                    Some(src) => (
                        src,
                        q.usd_origin.as_deref().expect("not fresh").prim.clone(),
                    ),
                    None => continue,
                },
                None => (&sources[0], top_path(&sources[0])),
            };
            let names = taken.entry(at.clone()).or_insert_with(|| {
                let children = match src.prims.get(&at) {
                    Some(&p) => src.children[p].clone(),
                    None => (0..src.stage.prims.len())
                        .filter(|&c| src.stage.prims[c].parent < 0)
                        .collect(),
                };
                children
                    .into_iter()
                    .map(|c| src.stage.prims[c].name.clone())
                    .collect()
            });
            let mut names = std::mem::take(names);
            let parent_lens = parent.is_some_and(lens);
            if let Some(def) = self.define(item, src, parent_lens, &mut names) {
                self.root.at(&at).defs.push(def);
            }
            taken.insert(at, names);
        }
    }

    /// A new item's `def` (and its new children's), named apart from
    /// `taken`.
    fn define(
        &mut self,
        item: &Item,
        src: &Source,
        parent_lens: bool,
        taken: &mut BTreeSet<String>,
    ) -> Option<String> {
        let referenced = item.reference.as_ref().map(|r| r.file.clone());
        if lens(item) || !(item.is_mesh() || item.is_transform_locator() || referenced.is_some()) {
            self.report.not_written.push(format!(
                "{}: new items of this kind aren't written to an override layer yet",
                item.name
            ));
            return None;
        }
        let mut meta_lines = Vec::new();
        if let Some(file) = &referenced {
            if !interchange::is_usd(Path::new(file)) {
                self.report.not_written.push(format!(
                    "{}: it references a file that isn't USD",
                    item.name
                ));
                return None;
            }
            let asset = crate::relative_asset(Path::new(file), self.folder)
                .unwrap_or_else(|| file.replace('\\', "/"));
            meta_lines.push(format!("prepend references = @{asset}@"));
        }
        let name = unique(&identifier(&item.name), taken);
        let local = src.local_of_new(item.placement_matrix(), false, parent_lens);
        let mut body = transform_attrs(local, false);
        if !item.visible {
            body.push(visibility(false));
        }
        let mut out = String::new();
        let _ = write!(out, "def Xform \"{name}\"");
        meta(&meta_lines, "", &mut out);
        out.push_str("{\n");
        for a in &body {
            let _ = writeln!(out, "    {a}");
        }
        let mut child_names = BTreeSet::new();
        if item.is_mesh() && referenced.is_none() && !item.is_group_locator() {
            child_names.insert("mesh".to_string());
            out.push_str(&indent(&self.mesh_def(item, src), 1));
        }
        let scene = self.scene;
        for kid in
            document_items(scene).filter(|c| c.parent == Some(item.id) && c.usd_origin.is_none())
        {
            if let Some(def) = self.define(kid, src, false, &mut child_names) {
                out.push('\n');
                out.push_str(&indent(&def, 1));
            }
        }
        out.push_str("}\n");
        self.report.new_items += 1;
        Some(out)
    }

    /// A new mesh item's Mesh prim.
    fn mesh_def(&mut self, item: &Item, src: &Source) -> String {
        let mesh = &*item.mesh;
        let materials: Vec<&str> = mesh.faces.iter().map(|f| f.material.as_str()).collect();
        let material = materials
            .first()
            .filter(|&&m| materials.iter().all(|x| x == &m))
            .and_then(|m| src.materials.get(*m));
        let mut out = String::from("def Mesh \"mesh\"");
        if material.is_some() {
            out.push_str(" (\n    prepend apiSchemas = [\"MaterialBindingAPI\"]\n)\n");
        } else {
            out.push('\n');
        }
        out.push_str("{\n");
        let scheme = if item.subdivision.is_some() {
            "catmullClark"
        } else {
            "none"
        };
        let mut attrs = vec![
            points_attr(mesh.vertices.iter().map(|&q| src.to_file(q))),
            counts_attr(mesh),
            indices_attr(mesh),
            format!("uniform token subdivisionScheme = \"{scheme}\""),
        ];
        match material {
            Some(path) => attrs.push(binding(path)),
            None if materials.iter().any(|m| !m.is_empty() && *m != "Default") => {
                self.report.not_written.push(format!(
                    "{}: its materials aren't in the file, so it is written without them",
                    item.name
                ));
            }
            None => {}
        }
        for a in attrs {
            let _ = writeln!(out, "    {a}");
        }
        out.push_str("}\n");
        out
    }

    fn text(&self) -> String {
        let src = &self.sources[0];
        let mut out = String::from("#usda 1.0\n(\n");
        let default_prim = src.stage.default_prim.trim_start_matches('/');
        if !default_prim.is_empty() && !default_prim.contains('/') {
            let _ = writeln!(out, "    defaultPrim = \"{default_prim}\"");
        }
        let _ = writeln!(out, "    doc = \"Operandi override layer\"");
        let _ = writeln!(
            out,
            "    metersPerUnit = {}",
            number(src.stage.meters_per_unit)
        );
        out.push_str("    subLayers = [\n");
        let layers: Vec<String> = self
            .sources
            .iter()
            .map(|s| {
                let asset = crate::relative_asset(Path::new(&s.file), self.folder)
                    .unwrap_or_else(|| s.file.replace('\\', "/"));
                format!("        @{asset}@")
            })
            .collect();
        out.push_str(&layers.join(",\n"));
        out.push_str("\n    ]\n");
        let up = if src.stage.up_axis.eq_ignore_ascii_case("z") {
            "Z"
        } else {
            "Y"
        };
        let _ = writeln!(out, "    upAxis = \"{up}\"");
        out.push_str(")\n");
        for (name, node) in &self.root.children {
            out.push('\n');
            node.render(name, 0, &mut out);
        }
        for def in &self.root.defs {
            out.push('\n');
            out.push_str(def);
        }
        out
    }
}

fn source<'a>(sources: &'a [Source], item: &Item) -> Option<&'a Source> {
    let origin = item.usd_origin.as_deref()?;
    sources.iter().find(|s| s.file == origin.file)
}

/// The scene's items that stand for prims, not counting what a Reference
/// item shows.
fn document_items(scene: &Scene) -> impl Iterator<Item = &Item> {
    scene
        .items
        .iter()
        .filter(|i| member_reference(i.id).is_none())
}

/// Where new top items go: under the prim the import left out above the
/// file's top items (a `/World` with no transform), or at the top.
fn top_path(src: &Source) -> String {
    src.scene
        .items
        .iter()
        .filter(|i| i.parent.is_none())
        .find_map(|i| i.usd_origin.as_deref())
        .and_then(|o| o.prim.rsplit_once('/').map(|(head, _)| head.to_string()))
        .unwrap_or_default()
}

fn transform_attrs(local: DMat4, resets: bool) -> Vec<String> {
    let rows: Vec<String> = (0..4)
        .map(|c| {
            let col = local.col(c);
            format!(
                "({}, {}, {}, {})",
                number(col.x),
                number(col.y),
                number(col.z),
                number(col.w)
            )
        })
        .collect();
    let order = if resets {
        "[\"!resetXformStack!\", \"xformOp:transform\"]"
    } else {
        "[\"xformOp:transform\"]"
    };
    vec![
        format!("matrix4d xformOp:transform = ( {} )", rows.join(", ")),
        format!("uniform token[] xformOpOrder = {order}"),
    ]
}

fn visibility(visible: bool) -> String {
    let token = if visible { "inherited" } else { "invisible" };
    format!("token visibility = \"{token}\"")
}

fn binding(material: &str) -> String {
    format!("rel material:binding = <{material}>")
}

fn points_attr(points: impl Iterator<Item = DVec3>) -> String {
    let list: Vec<String> = points
        .map(|q| {
            format!(
                "({}, {}, {})",
                number(q.x as f32 as f64),
                number(q.y as f32 as f64),
                number(q.z as f32 as f64)
            )
        })
        .collect();
    format!("point3f[] points = [{}]", list.join(", "))
}

fn counts_attr(mesh: &operandi_core::Mesh) -> String {
    let list: Vec<String> = mesh
        .faces
        .iter()
        .map(|f| f.vertices.len().to_string())
        .collect();
    format!("int[] faceVertexCounts = [{}]", list.join(", "))
}

fn indices_attr(mesh: &operandi_core::Mesh) -> String {
    let list: Vec<String> = mesh
        .faces
        .iter()
        .flat_map(|f| f.vertices.iter().map(u32::to_string))
        .collect();
    format!("int[] faceVertexIndices = [{}]", list.join(", "))
}

/// A number as USD text (finite; Rust's shortest form never uses an
/// exponent).
fn number(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let v = if v == 0.0 { 0.0 } else { v };
    format!("{v}")
}

/// A USD prim name from an item name.
fn identifier(name: &str) -> String {
    let mut id: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if id.is_empty() || id.starts_with(|c: char| c.is_ascii_digit()) {
        id.insert(0, '_');
    }
    id
}

/// `base`, or `base_2`, `base_3`... when a sibling has it.
fn unique(base: &str, taken: &mut BTreeSet<String>) -> String {
    let mut name = base.to_string();
    let mut n = 2;
    while taken.contains(&name) {
        name = format!("{base}_{n}");
        n += 1;
    }
    taken.insert(name.clone());
    name
}

fn indent(text: &str, depth: usize) -> String {
    let pad = "    ".repeat(depth);
    text.lines()
        .map(|l| {
            if l.is_empty() {
                "\n".to_string()
            } else {
                format!("{pad}{l}\n")
            }
        })
        .collect()
}
