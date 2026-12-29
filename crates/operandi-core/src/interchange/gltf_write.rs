//! glTF 2.0 export, stage 1: the scene's hierarchy as nodes.
//!
//! Every visible mesh item, Group Locator, camera and light the export
//! covers (File I/O preferences: all items, the selection, or the selection
//! with its children) becomes a node with its own local transform, under
//! the nearest item above it that is written too. Mesh items keep their
//! points in their own space; a Mesh Instance shares its source's glTF
//! mesh. Cameras and lights (directional, point, spot, as
//! KHR_lights_punctual) look down their local −Z in both. Only the top
//! nodes are turned from the scene's up axis to glTF's Y up.
//!
//! Each mesh writes one primitive per surface (the shader tree evaluated
//! per polygon context, as the renderer does), with normals by the scene's
//! smoothing, every UV map (TEXCOORD_0 is the Texture map), the `Color`
//! corner colours as COLOR_0 and, if asked, tangents. Materials come from
//! `gltf_material`; pictures are stored inside the file (a GLB's binary
//! chunk, or data URIs in a .gltf, which stays one file). A material the
//! Set Material dialog stored also keeps Operandi's exact settings in
//! `extras`, so a round trip restores them.
mod mesh;

use super::GltfExportType;
use super::gltf_io::{Builder, glb, material_key};
use super::gltf_material::{self, Channel, Notes, Read, Source, Textures};
use crate::camera_light::{FilmFit, LightKind, Projection};
use crate::shader_eval::Principled;
use crate::texture_locator::Tiling;
use crate::{Item, Result, Scene};
use base64::Engine;
use glam::{DMat4, DVec3};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

/// Watts per lumen at 555 nm (the import's factor, gltf_scene.rs).
const LUMENS_PER_WATT: f64 = 683.0;

/// The glTF file for `scene` (eyes already resolved).
pub(super) fn write(scene: &Scene, binary: bool, notes: &mut Vec<String>) -> Result<Vec<u8>> {
    let options = super::io_options();
    let chosen = chosen_items(scene, options.gltf_export)?;
    let mut w = Writer {
        scene,
        options: &options,
        b: Builder::default(),
        nodes: Vec::new(),
        node_of: HashMap::new(),
        meshes: Vec::new(),
        mesh_of: HashMap::new(),
        materials: Vec::new(),
        surfaces: Vec::new(),
        names: BTreeSet::new(),
        cameras: Vec::new(),
        lights: Vec::new(),
        used: BTreeSet::new(),
        pics: Pictures {
            scene,
            uv_list: Vec::new(),
            images: Vec::new(),
            textures: Vec::new(),
            samplers: Vec::new(),
            cache: HashMap::new(),
            decoded: HashMap::new(),
            problems: BTreeSet::new(),
        },
        material_notes: Notes::default(),
        tree: scene.shading_tree(),
        lines: 0,
        skipped: BTreeMap::new(),
    };
    let turn = DMat4::from_mat3(options.file_to_scene().transpose());
    // Parents before children: items in list order, with a parent's node
    // made first (item lists keep parents first; this doesn't rely on it).
    let mut roots = Vec::new();
    let order = parents_first(scene, &chosen);
    for id in order {
        let item = scene.item(id).expect("chosen from the scene");
        let parent = exported_ancestor(scene, item, &w.node_of);
        let world = scene.world_matrix(id)?;
        let local = match parent {
            Some(p) => scene.world_matrix(p)?.inverse() * world,
            None => turn * world,
        };
        let Some(node) = w.node(item, local)? else {
            continue;
        };
        let index = w.nodes.len();
        w.nodes.push(node);
        w.node_of.insert(id, index);
        match parent.and_then(|p| w.node_of.get(&p).copied()) {
            Some(p) => {
                let children = w.nodes[p]
                    .as_object_mut()
                    .expect("a node object")
                    .entry("children")
                    .or_insert_with(|| json!([]));
                children
                    .as_array_mut()
                    .expect("children")
                    .push(json!(index));
            }
            None => roots.push(index),
        }
    }
    if !w.nodes.iter().any(|n| n.get("mesh").is_some()) && options.gltf_geometry {
        return Err("Nothing to export: no visible item has polygons".into());
    }
    if w.nodes.is_empty() {
        return Err("Nothing to export: no visible item has polygons".into());
    }
    if w.lines > 0 {
        notes.push(format!("{} polyline(s) skipped in glTF", w.lines));
    }
    for (what, n) in &w.skipped {
        notes.push(format!("{n} {what} not written to glTF"));
    }
    let Writer {
        mut b,
        nodes,
        meshes,
        materials,
        cameras,
        lights,
        mut used,
        pics,
        material_notes,
        ..
    } = w;
    notes.extend(material_notes.into_lines());
    notes.extend(pics.problems.iter().cloned());
    let mut root = json!({
        "asset": asset(),
        "scene": 0,
        "scenes": [{"nodes": roots}],
        "nodes": nodes,
    });
    // Pictures: views in the GLB's binary chunk, or data URIs.
    let mut images = Vec::new();
    for (bytes, mime, name) in &pics.images {
        let mut image = json!({"name": name, "mimeType": mime});
        if binary {
            let offset = b.bin.len();
            b.bin.extend_from_slice(bytes);
            while !b.bin.len().is_multiple_of(4) {
                b.bin.push(0);
            }
            b.views
                .push(json!({"buffer": 0, "byteOffset": offset, "byteLength": bytes.len()}));
            image["bufferView"] = json!(b.views.len() - 1);
        } else {
            image["uri"] = json!(format!(
                "data:{mime};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            ));
        }
        images.push(image);
    }
    // glTF forbids empty arrays.
    if !b.bin.is_empty() {
        let mut buffer = json!({"byteLength": b.bin.len()});
        if !binary {
            buffer["uri"] = json!(format!(
                "data:application/octet-stream;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(&b.bin)
            ));
        }
        root["buffers"] = json!([buffer]);
    }
    if !b.views.is_empty() {
        root["bufferViews"] = json!(b.views);
    }
    if !b.accessors.is_empty() {
        root["accessors"] = json!(b.accessors);
    }
    if !meshes.is_empty() {
        root["meshes"] = json!(meshes);
    }
    if !materials.is_empty() {
        root["materials"] = json!(materials);
    }
    if !images.is_empty() {
        root["images"] = json!(images);
        root["textures"] = json!(pics.textures);
        root["samplers"] = json!(pics.samplers);
    }
    if !cameras.is_empty() {
        root["cameras"] = json!(cameras);
    }
    if !lights.is_empty() {
        used.insert("KHR_lights_punctual");
        root["extensions"] = json!({"KHR_lights_punctual": {"lights": lights}});
    }
    if !used.is_empty() {
        root["extensionsUsed"] = json!(used.iter().collect::<Vec<_>>());
    }
    if !binary {
        return serde_json::to_vec_pretty(&root).map_err(|e| e.to_string());
    }
    let bin = std::mem::take(&mut b.bin);
    Ok(glb(
        serde_json::to_vec(&root).map_err(|e| e.to_string())?,
        bin,
    ))
}

fn asset() -> Value {
    let mut asset = json!({"version": "2.0", "generator": "Operandi"});
    let info = super::file_info();
    if !info.copyright.is_empty() {
        asset["copyright"] = json!(info.copyright);
    }
    if !info.author.is_empty() {
        // glTF has no author field; extras carry it.
        asset["extras"] = json!({"author": info.author});
    }
    asset
}

/// The items the export covers (before visibility and kind).
fn chosen_items(scene: &Scene, kind: GltfExportType) -> Result<BTreeSet<u64>> {
    if kind == GltfExportType::All {
        return Ok(scene.items.iter().map(|i| i.id).collect());
    }
    let mut chosen: BTreeSet<u64> = scene.selected_items().into_iter().collect();
    if kind == GltfExportType::SelectedWithHierarchy {
        loop {
            let more: Vec<u64> = scene
                .items
                .iter()
                .filter(|i| {
                    i.parent.is_some_and(|p| chosen.contains(&p)) && !chosen.contains(&i.id)
                })
                .map(|i| i.id)
                .collect();
            if more.is_empty() {
                break;
            }
            chosen.extend(more);
        }
    }
    if !scene
        .items
        .iter()
        .any(|i| chosen.contains(&i.id) && i.visible && i.is_mesh())
    {
        return Err("Nothing to export: no selected item has polygons".into());
    }
    Ok(chosen)
}

/// `chosen` items in an order where every parent comes before its
/// children.
fn parents_first(scene: &Scene, chosen: &BTreeSet<u64>) -> Vec<u64> {
    let mut out = Vec::new();
    let mut placed = BTreeSet::new();
    fn visit(scene: &Scene, id: u64, out: &mut Vec<u64>, placed: &mut BTreeSet<u64>, depth: usize) {
        if depth > 10_000 || placed.contains(&id) {
            return;
        }
        if let Some(p) = scene.item(id).and_then(|i| i.parent) {
            visit(scene, p, out, placed, depth + 1);
        }
        if placed.insert(id) {
            out.push(id);
        }
    }
    for item in &scene.items {
        visit(scene, item.id, &mut out, &mut placed, 0);
    }
    out.retain(|id| chosen.contains(id));
    out
}

/// The nearest item above `item` that has a node.
fn exported_ancestor(scene: &Scene, item: &Item, nodes: &HashMap<u64, usize>) -> Option<u64> {
    let mut at = item.parent;
    let mut guard = 0;
    while let Some(p) = at {
        if nodes.contains_key(&p) {
            return Some(p);
        }
        at = scene.item(p).and_then(|i| i.parent);
        guard += 1;
        if guard > 10_000 {
            break;
        }
    }
    None
}

/// A local matrix as a node's TRS, or its matrix when it shears.
fn node_transform(node: &mut Value, m: DMat4) {
    let (s, r, t) = m.to_scale_rotation_translation();
    let rebuilt = DMat4::from_scale_rotation_translation(s, r, t);
    let size = m.to_cols_array().iter().fold(1.0f64, |a, v| a.max(v.abs()));
    if !rebuilt.abs_diff_eq(m, 1e-9 * size) {
        node["matrix"] = json!(m.to_cols_array());
        return;
    }
    if t != DVec3::ZERO {
        node["translation"] = json!(t.to_array());
    }
    if !r.abs_diff_eq(glam::DQuat::IDENTITY, 1e-12) {
        let r = r.normalize();
        node["rotation"] = json!([r.x, r.y, r.z, r.w]);
    }
    if !s.abs_diff_eq(DVec3::ONE, 1e-12) {
        node["scale"] = json!(s.to_array());
    }
}

struct Writer<'s> {
    scene: &'s Scene,
    options: &'s super::IoOptions,
    b: Builder,
    nodes: Vec<Value>,
    node_of: HashMap<u64, usize>,
    meshes: Vec<Value>,
    /// Item → its glTF mesh (instances share their source's).
    mesh_of: HashMap<u64, usize>,
    materials: Vec<Value>,
    /// Each surface met, its UV layout and tag, and the material it became,
    /// to share equal ones.
    surfaces: Vec<(Principled, Vec<String>, String, usize)>,
    names: BTreeSet<String>,
    cameras: Vec<Value>,
    lights: Vec<Value>,
    used: BTreeSet<&'static str>,
    pics: Pictures<'s>,
    material_notes: Notes,
    tree: std::borrow::Cow<'s, crate::shader_tree::ShaderTree>,
    lines: usize,
    skipped: BTreeMap<&'static str, usize>,
}

impl Writer<'_> {
    /// The node for an item, `None` for kinds glTF has no node for.
    fn node(&mut self, item: &Item, local: DMat4) -> Result<Option<Value>> {
        if !item.visible {
            return Ok(None);
        }
        let mut node = json!({"name": item.name});
        node_transform(&mut node, local);
        if item.is_mesh() {
            if self.options.gltf_geometry
                && let Some(mesh) = self.mesh_index(item)?
            {
                node["mesh"] = json!(mesh);
            }
        } else if let Some(c) = &item.camera {
            node["camera"] = json!(self.cameras.len());
            self.cameras.push(camera(c, &item.name));
        } else if let Some(l) = &item.light {
            match light(l, &item.name) {
                Some(v) => {
                    node["extensions"] =
                        json!({"KHR_lights_punctual": {"light": self.lights.len()}});
                    self.lights.push(v);
                }
                None => {
                    *self
                        .skipped
                        .entry("area, cylinder and other non-punctual light(s)")
                        .or_default() += 1;
                }
            }
        } else if !item.is_transform_locator() {
            return Ok(None);
        }
        Ok(Some(node))
    }

    /// The glTF mesh an item shows, written the first time.
    fn mesh_index(&mut self, item: &Item) -> Result<Option<usize>> {
        if let Some(&m) = self.mesh_of.get(&item.id) {
            return Ok(Some(m));
        }
        if let Some(source) = item.instance_of
            && let Some(&m) = self.mesh_of.get(&source)
        {
            self.mesh_of.insert(item.id, m);
            return Ok(Some(m));
        }
        let owner = match item.instance_of {
            Some(source) if item.mesh.faces.is_empty() => self.scene.item(source).unwrap_or(item),
            _ => item,
        };
        let Some(json_mesh) = self.write_mesh(item, owner)? else {
            return Ok(None);
        };
        self.meshes.push(json_mesh);
        let m = self.meshes.len() - 1;
        self.mesh_of.insert(item.id, m);
        Ok(Some(m))
    }

    /// The glTF material for a surface on polygons tagged `tag`, shared by
    /// equal surfaces with the same UV layout.
    fn material(&mut self, surface: Principled, tag: &str) -> usize {
        let layout = self.pics.uv_list.clone();
        let known = |(s, l, t, _): &&(Principled, Vec<String>, String, usize)| {
            *s == surface && *l == layout && t == tag
        };
        if let Some(&(.., index)) = self.surfaces.iter().find(known) {
            return index;
        }
        let base = if tag.is_empty() {
            crate::material::DEFAULT_MATERIAL
        } else {
            tag
        };
        let mut m = gltf_material::material(
            &surface,
            base,
            &mut self.pics,
            &mut self.used,
            &mut self.material_notes,
        );
        // The Set Material settings, exactly, for a round trip.
        let key = material_key(tag);
        match self.scene.materials.get(key) {
            Some(stored) => {
                m["extras"] = json!({"operandi": stored, "operandiSpecular": "amount"});
                if has_group(self.scene, tag) {
                    m["extras"]["operandiTree"] = json!(true);
                }
            }
            None if !has_group(self.scene, tag) => {
                m["extras"] = json!({"operandiPlaceholder": true});
            }
            None => {}
        }
        let index = self.shared_material(m, tag);
        self.surfaces.push((surface, layout, tag.to_owned(), index));
        index
    }

    /// The place of `m` in the file: an earlier material of the same tag
    /// that came out the same (a pattern placed differently on each part is
    /// one average colour here), else a new one with a name of its own.
    fn shared_material(&mut self, mut m: Value, tag: &str) -> usize {
        let written = |i: usize| {
            let mut was = self.materials[i].clone();
            was["name"] = m["name"].clone();
            was
        };
        let same =
            |(_, _, t, i): &&(Principled, Vec<String>, String, usize)| t == tag && written(*i) == m;
        if let Some(&(.., index)) = self.surfaces.iter().find(same) {
            return index;
        }
        let base = m["name"].as_str().unwrap_or_default().to_owned();
        let mut name = base.clone();
        let mut n = 2;
        while self.names.contains(&name) {
            name = format!("{base} {n}");
            n += 1;
        }
        m["name"] = json!(name);
        self.names.insert(name);
        self.materials.push(m);
        self.materials.len() - 1
    }
}

/// Whether a material group in the shader tree is masked to `tag`.
fn has_group(scene: &Scene, tag: &str) -> bool {
    use crate::shader_tree::NodeKind;
    scene.shader_tree.nodes.iter().any(|n| match &n.kind {
        NodeKind::Group(g) => {
            matches!(&g.tag, crate::shader_tree::TagMask::Name(n) if n == tag)
        }
        _ => false,
    })
}

fn camera(c: &crate::camera_light::CameraSettings, name: &str) -> Value {
    let positive = |v: f64| v.is_finite() && v > 0.;
    let film_h = if positive(c.film_height) {
        c.film_height
    } else {
        0.024
    };
    let film_w = if positive(c.film_width) {
        c.film_width
    } else {
        0.036
    };
    let aspect = match c.film_fit {
        FilmFit::Horizontal | FilmFit::Vertical | FilmFit::Fill | FilmFit::Overscan => {
            film_w / film_h
        }
    };
    let near = if c.clipping && positive(c.clip_near) {
        c.clip_near
    } else {
        0.01
    };
    match c.projection {
        Projection::Orthographic => {
            // The view's size: the film seen at the target distance.
            let k = if positive(c.focal_length) {
                c.target_distance / c.focal_length
            } else {
                1.
            };
            let mut o = json!({"xmag": film_w / 2. * k, "ymag": film_h / 2. * k, "znear": near, "zfar": if c.clipping && positive(c.clip_far) { c.clip_far } else { 1000.0 }});
            if o["znear"].as_f64().unwrap_or(0.) >= o["zfar"].as_f64().unwrap_or(1.) {
                o["zfar"] = json!(near * 1000.);
            }
            json!({"name": name, "type": "orthographic", "orthographic": o})
        }
        _ => {
            let f = if positive(c.focal_length) {
                c.focal_length
            } else {
                0.05
            };
            let mut p = json!({"yfov": 2. * (film_h / 2. / f).atan(), "aspectRatio": aspect, "znear": near});
            if c.clipping && positive(c.clip_far) && c.clip_far > near {
                p["zfar"] = json!(c.clip_far);
            }
            json!({"name": name, "type": "perspective", "perspective": p})
        }
    }
}

/// A light as KHR_lights_punctual (the import's units backwards), `None`
/// for kinds it has no type for.
fn light(l: &crate::camera_light::LightSettings, name: &str) -> Option<Value> {
    let mut v = json!({"name": name, "color": l.color});
    match l.kind {
        LightKind::Directional => {
            v["type"] = json!("directional");
            v["intensity"] = json!(
                l.intensity
                    * crate::camera_light_defaults::CYCLES_SUN_STRENGTH_PER_INTENSITY
                    * LUMENS_PER_WATT
            );
        }
        LightKind::Point => {
            v["type"] = json!("point");
            v["intensity"] = json!(l.intensity * LUMENS_PER_WATT);
        }
        LightKind::Spot => {
            let outer = (l.cone_angle / 2.).clamp(1e-4, std::f64::consts::FRAC_PI_2);
            let inner = (outer - l.soft_edge).clamp(0., outer - 1e-4);
            v["type"] = json!("spot");
            v["intensity"] = json!(l.intensity * LUMENS_PER_WATT);
            v["spot"] = json!({"innerConeAngle": inner, "outerConeAngle": outer});
        }
        _ => return None,
    }
    Some(v)
}

/// The pictures a file stores: as they are (PNG and JPEG), converted to
/// PNG (other formats), or baked to fit glTF's channels.
struct Pictures<'s> {
    scene: &'s Scene,
    /// The UV maps of the mesh being written, in TEXCOORD order.
    uv_list: Vec<String>,
    images: Vec<(Vec<u8>, &'static str, String)>,
    textures: Vec<Value>,
    samplers: Vec<Value>,
    /// Source and wrap → texture index (`None`: it failed).
    cache: HashMap<String, Option<usize>>,
    decoded: HashMap<u64, Option<std::sync::Arc<image::Rgba32FImage>>>,
    problems: BTreeSet<String>,
}

impl Textures for Pictures<'_> {
    fn texture(&mut self, source: Source, place: &Read) -> Option<usize> {
        let key = format!("{source:?}|{:?}", place.wrap);
        if let Some(t) = self.cache.get(&key) {
            return *t;
        }
        let made = match &source {
            Source::Image(id) => self.file(*id),
            Source::Bake(channels) => self.bake(channels),
        };
        let t = made.map(|(bytes, mime, name)| {
            self.images.push((bytes, mime, name));
            let sampler = self.sampler(place.wrap);
            self.textures
                .push(json!({"source": self.images.len() - 1, "sampler": sampler}));
            self.textures.len() - 1
        });
        self.cache.insert(key, t);
        t
    }

    fn texcoord(&self, uv: Option<&str>) -> usize {
        match uv {
            None => 0,
            Some(name) => self.uv_list.iter().position(|n| n == name).unwrap_or(0),
        }
    }
}

impl Pictures<'_> {
    fn image(&self, id: u64) -> Option<&crate::backdrop::SceneImage> {
        self.scene.images.iter().find(|i| i.id == id)
    }

    fn sampler(&mut self, wrap: Tiling) -> usize {
        let mode = match wrap {
            Tiling::Repeat => 10497,
            Tiling::Mirror => 33648,
            Tiling::Edge => 33071,
            Tiling::Reset => {
                self.problems.insert(
                    "Image layers that Reset outside their tile were written as Edge".into(),
                );
                33071
            }
        };
        let s = json!({"magFilter": 9729, "minFilter": 9987, "wrapS": mode, "wrapT": mode});
        match self.samplers.iter().position(|x| *x == s) {
            Some(i) => i,
            None => {
                self.samplers.push(s);
                self.samplers.len() - 1
            }
        }
    }

    /// A picture file's bytes: PNG and JPEG as they are, others as PNG.
    fn file(&mut self, id: u64) -> Option<(Vec<u8>, &'static str, String)> {
        let image = self.image(id)?.clone();
        let name = Path::new(&image.path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| image.name.clone());
        let bytes = match std::fs::read(&image.path) {
            Ok(b) => b,
            Err(e) => {
                self.problems
                    .insert(format!("Picture {} left out: {e}", image.path));
                return None;
            }
        };
        if bytes.starts_with(b"\x89PNG") {
            return Some((bytes, "image/png", name));
        }
        if bytes.starts_with(&[0xFF, 0xD8]) {
            return Some((bytes, "image/jpeg", name));
        }
        let decoded = self.decode(id)?;
        let rgba: Vec<u8> = decoded
            .pixels()
            .flat_map(|p| p.0.map(|v| (v.clamp(0., 1.) * 255. + 0.5) as u8))
            .collect();
        let png = encode_png(decoded.width(), decoded.height(), &rgba)?;
        self.problems.insert(format!(
            "Pictures that aren't PNG or JPEG were converted to PNG ({})",
            image.path
        ));
        Some((png, "image/png", name))
    }

    fn decode(&mut self, id: u64) -> Option<std::sync::Arc<image::Rgba32FImage>> {
        if let Some(d) = self.decoded.get(&id) {
            return d.clone();
        }
        let path = self.image(id).map(|i| i.path.clone());
        let d = path.and_then(|path| match image::open(&path) {
            Ok(img) => Some(std::sync::Arc::new(img.to_rgba32f())),
            Err(e) => {
                self.problems
                    .insert(format!("Picture {path} left out: {e}"));
                None
            }
        });
        self.decoded.insert(id, d.clone());
        d
    }

    /// A new PNG whose channels are reads (scale and bias applied) or
    /// constants, at the size of the first picture read.
    fn bake(&mut self, channels: &[Channel; 4]) -> Option<(Vec<u8>, &'static str, String)> {
        let reads: Vec<&Read> = channels
            .iter()
            .filter_map(|c| match c {
                Channel::Read(r) => Some(r),
                Channel::Const(_) => None,
            })
            .collect();
        let first = reads.first()?;
        if reads.iter().any(|r| !r.same_place(first)) {
            self.problems.insert(
                "Pictures packed into one glTF texture read different UVs; the first's were used"
                    .into(),
            );
        }
        let size = self.decode(first.image)?;
        let (w, h) = (size.width(), size.height());
        let mut sources: Vec<Option<std::sync::Arc<image::Rgba32FImage>>> = Vec::new();
        for c in channels {
            sources.push(match c {
                Channel::Read(r) => Some(self.decode(r.image)?),
                Channel::Const(_) => None,
            });
        }
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                for (k, c) in channels.iter().enumerate() {
                    let v = match (c, &sources[k]) {
                        (Channel::Const(v), _) => *v,
                        (Channel::Read(r), Some(img)) => {
                            // Nearest pixel of a picture of another size.
                            let sx = (u64::from(x) * u64::from(img.width()) / u64::from(w)) as u32;
                            let sy = (u64::from(y) * u64::from(img.height()) / u64::from(h)) as u32;
                            let p = img
                                .get_pixel(sx.min(img.width() - 1), sy.min(img.height() - 1))
                                .0;
                            let ch = usize::from(r.channel());
                            f64::from(p[ch]) * r.scale[ch.min(2)] + r.bias[ch.min(2)]
                        }
                        _ => 0.,
                    };
                    rgba[((y * w + x) * 4) as usize + k] = (v.clamp(0., 1.) * 255. + 0.5) as u8;
                }
            }
        }
        let png = encode_png(w, h, &rgba)?;
        Some((png, "image/png", format!("baked_{}", self.images.len())))
    }
}

fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut writer = e.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    Some(out)
}
