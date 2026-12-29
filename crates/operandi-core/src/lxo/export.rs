//! LXO export for Modo 17.1v1, written from `specifications/lxo-export-2026-11-03`
//! (BEHAVIOR-WRITER.md, LXE-00 to LXE-15) on top of the import spec's
//! encodings. LXE-00: Modo crashes rather than refusing a bad file, so this
//! writes exactly the verified layout and nothing experimental. Anything the
//! spec doesn't cover (empty meshes, polylines, degenerate polygons, map
//! kinds LXO has no row for) is left out and listed in the notes, never
//! improvised. Vertex maps other than UVs: `vmap_write.rs` (LXV-xx).
use super::materials_own::Shading;
use super::transform_rows_write::{self, Row};
use crate::scene::Item;
use crate::scene_items::transform_stack::StackKind;
use crate::{Mesh, Result, Scene};
use glam::{DQuat, DVec2, EulerRot};
use std::collections::{BTreeMap, BTreeSet};

const PRODUCER: &str = "Operandi";
/// LXE-04: the fixed tail Modo 17.1v1 writes after the item id. Any other
/// bytes crashed Modo.
pub(super) const LAYR_TAIL: [u8; 22] = [
    0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x02, 0x00, 0x02, 0x00, 0x02,
    0x00, 0x01, 0x00, 0x01, 0x00, 0x00,
];
/// LXE-06 corner-count limit for a FACE polygon.
const MAX_CORNERS: usize = 1023;
/// A file we write should also be one we would read (lxo/mod.rs).
const MAX_POINTS: usize = super::MAX_FILE_POINTS;
const MAX_POLYGONS: usize = super::MAX_FILE_POINTS;
const MAX_ITEMS: usize = crate::MAX_SCENE_ITEMS;
/// Layer numbers are written as 16 bits (`write_layer`).
const MAX_LAYERS: usize = u16::MAX as usize + 1;
/// Point and polygon indices are written as at most 24 bits (`Bytes::vx`),
/// so one layer holds at most this many of each (hidden-limits B2: the
/// limit was 5 million for the whole scene).
const MAX_LAYER_POINTS: usize = 1 << 24;

/// Big-endian writer for the IFF-style primitives in format/01-container.md.
#[derive(Default)]
pub(super) struct Bytes(pub(super) Vec<u8>);
impl Bytes {
    pub(super) fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub(super) fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub(super) fn i16(&mut self, v: i16) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub(super) fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub(super) fn f32(&mut self, v: f64) {
        self.0.extend_from_slice(&(v as f32).to_be_bytes());
    }
    pub(super) fn id(&mut self, id: &[u8; 4]) {
        self.0.extend_from_slice(id);
    }
    /// NUL-terminated, padded to an even length from the string's start.
    pub(super) fn s0(&mut self, s: &str) {
        self.0.extend_from_slice(s.as_bytes());
        self.0.push(0);
        if (s.len() + 1) % 2 == 1 {
            self.0.push(0);
        }
    }
    /// Two bytes below 0xFF00, else FF plus 24 value bits.
    pub(super) fn vx(&mut self, v: u32) {
        debug_assert!(v < 1 << 24, "LXO point index {v} needs more than 24 bits");
        if v < 0xFF00 {
            self.u16(v as u16);
        } else {
            self.u32(0xFF00_0000 | v);
        }
    }
    pub(super) fn chunk(&mut self, id: &[u8; 4], payload: &Bytes) -> Result<()> {
        let len = u32::try_from(payload.0.len()).map_err(|_| "LXO chunk exceeds 4 GiB")?;
        self.id(id);
        self.u32(len);
        self.0.extend_from_slice(&payload.0);
        if len % 2 == 1 {
            self.0.push(0);
        }
        Ok(())
    }
    pub(super) fn sub(&mut self, id: &[u8; 4], payload: &Bytes) -> Result<()> {
        let len = u16::try_from(payload.0.len()).map_err(|_| "LXO subchunk exceeds 64 KiB")?;
        self.id(id);
        self.u16(len);
        self.0.extend_from_slice(&payload.0);
        if len % 2 == 1 {
            self.0.push(0);
        }
        Ok(())
    }
}

/// Strings are S0, so an embedded NUL would end them early.
pub(super) fn text(s: &str) -> String {
    s.replace('\0', "")
}

/// One item's geometry, filtered to what the spec covers.
struct Layer<'a> {
    name: String,
    mesh: &'a Mesh,
    /// The mesh's face index of each written polygon.
    kept: Vec<usize>,
    /// Each mesh point's index in the file, `u32::MAX` when unused.
    remap: Vec<u32>,
    /// Per written polygon, its polygon selection tag (LXV-12).
    picks: Vec<Option<String>>,
    points: Vec<glam::DVec3>,
    polygons: Vec<Vec<u32>>,
    /// Per kept polygon: (material label, part label).
    labels: Vec<(Option<String>, Option<String>)>,
    /// Map name and, per kept polygon, per corner UV; in the mesh's kept
    /// map order (VMO-02).
    uvs: Vec<(String, Vec<Vec<Option<DVec2>>>)>,
}

fn layer<'a>(name: &str, mesh: &'a Mesh, notes: &mut Vec<String>) -> Result<Layer<'a>> {
    let mut kept = Vec::new();
    let (mut lines, mut degenerate, mut subdivision) = (0, 0, 0);
    for (f, face) in mesh.faces.iter().enumerate() {
        if mesh.is_polyline(f) {
            lines += 1;
        } else if mesh.attributes.degenerate_faces.contains(&(f as u32)) {
            degenerate += 1;
        } else {
            if face.vertices.len() > MAX_CORNERS {
                return Err(format!(
                    "{name}: a polygon has {} corners; LXO export allows {MAX_CORNERS}",
                    face.vertices.len()
                ));
            }
            if !matches!(
                mesh.attributes.representations.get(f),
                None | Some(crate::PolygonRepresentation::Face)
            ) {
                subdivision += 1;
            }
            kept.push(f);
        }
    }
    for (count, what) in [
        (lines, "polyline(s) not exported"),
        (degenerate, "zero-area polygon(s) not exported"),
        (
            subdivision,
            "subdivision polygon(s) exported as plain polygons",
        ),
    ] {
        if count > 0 {
            notes.push(format!("{name}: {count} {what}"));
        }
    }
    // LXE-Q04 leaves unused points unverified: write only points in use.
    let mut remap = vec![u32::MAX; mesh.vertices.len()];
    for &f in &kept {
        for &v in &mesh.faces[f].vertices {
            remap[v as usize] = 0;
        }
    }
    let mut points = Vec::new();
    for (i, slot) in remap.iter_mut().enumerate() {
        if *slot == 0 {
            *slot = points.len() as u32;
            points.push(mesh.vertices[i]);
        }
    }
    let mut uvs = Vec::new();
    for map in crate::scene_items::vertex_map_order::ordered_uv_maps(mesh) {
        let values = &mesh.uv_maps[&map];
        uvs.push((
            text(&map),
            kept.iter().map(|&f| values[f].clone()).collect::<Vec<_>>(),
        ));
    }
    let picks = super::vmap_write::polygon_set_tags(mesh, name, &kept, notes);
    Ok(Layer {
        name: text(name),
        mesh,
        picks,
        points,
        polygons: kept
            .iter()
            .map(|&f| {
                mesh.faces[f]
                    .vertices
                    .iter()
                    .map(|&v| remap[v as usize])
                    .collect()
            })
            .collect(),
        labels: kept
            .iter()
            .map(|&f| {
                let face = &mesh.faces[f];
                let material = face
                    .material_label
                    .or_else(|| (!face.material.is_empty()).then_some(face.material));
                (material.map(|m| text(&m)), face.part.as_deref().map(text))
            })
            .collect(),
        uvs,
        kept,
        remap,
    })
}

/// ZXY Euler angles (radians) for an item's rotation. Items already in ZXY
/// keep their values; XYZ items are converted to the same rotation.
pub(super) fn zxy_angles(t: &crate::Transform) -> glam::DVec3 {
    if t.rotation_order() == crate::scene::RotationOrder::Zxy {
        return t.rotation;
    }
    let q: DQuat = t.rotation_quat();
    // Transform::matrix composes ZXY as Ry * Rx * Rz, which is glam's YXZ.
    let (y, x, z) = q.to_euler(EulerRot::YXZ);
    glam::DVec3::new(x, y, z)
}

/// Labels, shared by every mesh (LXE-08): the TAGS strings in first-use
/// order, and each one's index.
fn tag_table(layers: &[Layer<'_>]) -> Result<(Vec<String>, BTreeMap<String, u16>)> {
    let mut tags: Vec<String> = Vec::new();
    let mut tag_index: BTreeMap<String, u16> = BTreeMap::new();
    for l in layers {
        let labels = l.labels.iter().flat_map(|(m, p)| [m, p]);
        // Polygon selection tags share the table (LXV-12).
        for label in labels.chain(&l.picks).flatten() {
            if !tag_index.contains_key(label) {
                let i = u16::try_from(tags.len()).map_err(|_| "Too many distinct labels")?;
                tag_index.insert(label.clone(), i);
                tags.push(label.clone());
            }
        }
    }
    Ok((tags, tag_index))
}

/// Encode the scene as an LXO file for Modo 17.1v1.
pub fn write(scene: &Scene, notes: &mut Vec<String>) -> Result<Vec<u8>> {
    scene.validate()?;
    // A child hidden by its parent's eye (GV-01) is written hidden, the
    // same as an item hidden on its own.
    let resolved = scene.resolved_eyes();
    // A lean has no channels here yet (SHEAR-Q01): it goes into the points,
    // so every mesh still lands where it is.
    let (resolved, leaning) = crate::item_shear::baked_into_points(&resolved);
    if !leaning.is_empty() {
        notes.push(format!(
            "Shear baked into the points (LXO export can't write shear yet): {}",
            leaning.join(", ")
        ));
    }
    let scene = &resolved;
    let (items, layers) = exported_meshes(scene, notes)?;
    check_sizes(&layers)?;
    // File-local item ids: meshes 1..=n, then their transform items.
    let mesh_id: BTreeMap<u64, u32> = items
        .iter()
        .enumerate()
        .map(|(i, item)| (item.id, i as u32 + 1))
        .collect();
    // Channel names, in first-use order (LXE-12).
    let hidden = items.iter().any(|i| !i.visible);
    let mut channels: Vec<&str> = vec![
        "type", "order", "pos.X", "pos.Y", "pos.Z", "rot.X", "rot.Y", "rot.Z", "scl.X", "scl.Y",
        "scl.Z",
    ];
    if hidden {
        channels.push("visible");
    }
    channels.extend(super::materials_own::channel_names());
    let (tags, tag_index) = tag_table(&layers)?;

    let mut body = Bytes::default();
    write_header(&mut body, &channels, &tags)?;
    for (ordinal, (item, l)) in items.iter().zip(&layers).enumerate() {
        write_layer(
            &mut body,
            ordinal as u16,
            mesh_id[&item.id],
            l,
            &tag_index,
            notes,
        )?;
    }
    write_mesh_items(&mut body, &items, &mesh_id)?;
    let n = items.len() as u32;
    // LXE-11: the spec allows omitting the scale, rotation and translation
    // items for identity transforms; writing them always is the verified
    // form and what Operandi's importer expects.
    let stacks: Vec<Vec<Row>> = items
        .iter()
        .map(|i| transform_rows_write::rows(i))
        .collect();
    transform_rows_write::write_items(&mut body, &stacks, n + 1)?;
    // LXE-16 (v3): one bare render item; Modo fills in its settings. The
    // Shader Tree hangs below it.
    let render = n + 1 + stacks.iter().map(Vec::len).sum::<usize>() as u32;
    let mut p = Bytes::default();
    p.s0("polyRender");
    p.s0("");
    p.u32(render);
    body.chunk(b"ITEM", &p)?;
    let tree = scene.render_shader_tree();
    let shading = Shading::plan(&tree, &relabelled(&layers), render, notes);
    shading.write_items(&mut body)?;
    write_setup(&mut body, &items, &stacks, &shading, &channels)?;
    form(&body)
}

/// The file's tags of each material whose polygons aren't written under its
/// own name (LXM-10: a mask's tag must match the polygons' exactly).
fn relabelled(layers: &[Layer<'_>]) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut plain = BTreeSet::new();
    for l in layers {
        for (&f, (label, _)) in l.kept.iter().zip(&l.labels) {
            let material = l.mesh.faces[f].material.as_str();
            let Some(label) = label else { continue };
            if label == material {
                if !plain.contains(material) {
                    plain.insert(material.to_owned());
                }
            } else if !out.get(material).is_some_and(|set| set.contains(label)) {
                out.entry(material.into())
                    .or_default()
                    .insert(label.clone());
            }
        }
    }
    for (material, labels) in &mut out {
        if plain.contains(material) {
            labels.insert(material.clone());
        }
    }
    out
}

/// The meshes to write with their encoded layers, and notes for those left
/// out.
fn exported_meshes<'a>(
    scene: &'a Scene,
    notes: &mut Vec<String>,
) -> Result<(Vec<&'a Item>, Vec<Layer<'a>>)> {
    // Empty meshes are LXE-Q04: unverified, so they are left out. One that
    // parents other items can't be left out without moving its children.
    let parents: BTreeSet<u64> = scene.items.iter().filter_map(|i| i.parent).collect();
    let mut items = Vec::new();
    let mut layers = Vec::new();
    for item in &scene.items {
        let l = layer(&item.name, &item.mesh, notes)?;
        if l.polygons.is_empty() {
            if parents.contains(&item.id) {
                return Err(format!(
                    "'{}' has no polygons but parents other items; LXO export can't write empty meshes yet",
                    item.name
                ));
            }
            notes.push(format!(
                "'{}' has no polygons and was not exported",
                item.name
            ));
            continue;
        }
        items.push(item);
        layers.push(l);
    }
    if items.is_empty() {
        return Err("Nothing to export: no item has polygons".into());
    }
    Ok((items, layers))
}

/// Refuses what the format or the export budget can't hold.
fn check_sizes(layers: &[Layer<'_>]) -> Result<()> {
    // Layer numbers are 16-bit and point indices 24-bit in the format:
    // past them the file would be corrupt, so refuse (hidden-limits A5).
    if layers.len() > MAX_LAYERS {
        return Err(format!(
            "LXO files hold at most {MAX_LAYERS} mesh layers; this scene has {} meshes with polygons",
            layers.len()
        ));
    }
    if let Some(l) = layers.iter().find(|l| l.points.len() > MAX_LAYER_POINTS) {
        return Err(format!(
            "LXO files hold at most {MAX_LAYER_POINTS} points per mesh; one mesh has {}",
            l.points.len()
        ));
    }
    if let Some(l) = layers.iter().find(|l| l.polygons.len() > MAX_LAYER_POINTS) {
        return Err(format!(
            "LXO files hold at most {MAX_LAYER_POINTS} polygons per mesh; one mesh has {}",
            l.polygons.len()
        ));
    }
    if layers.len() > MAX_ITEMS
        || layers.iter().map(|l| l.points.len()).sum::<usize>() > MAX_POINTS
        || layers.iter().map(|l| l.polygons.len()).sum::<usize>() > MAX_POLYGONS
    {
        return Err("Scene exceeds the LXO export budget (a billion points or polygons)".into());
    }
    Ok(())
}

/// Where `name` is in the CHNM list.
fn channel(channels: &[&str], name: &str) -> u32 {
    channels.iter().position(|c| *c == name).unwrap() as u32
}

/// LXE-02 and LXE-03: what comes before the geometry.
fn write_header(body: &mut Bytes, channels: &[&str], tags: &[String]) -> Result<()> {
    // LXE-02: VRSN, APPV, ENCO, in that order.
    let mut p = Bytes::default();
    p.u32(16);
    p.u32(0);
    p.s0(PRODUCER);
    body.chunk(b"VRSN", &p)?;
    let mut p = Bytes::default();
    for word in [17, 4001, 1, 0] {
        p.u32(word);
    }
    p.s0(PRODUCER);
    body.chunk(b"APPV", &p)?;
    let mut p = Bytes::default();
    p.u32(2);
    body.chunk(b"ENCO", &p)?;
    // LXE-03: CHNM, TAGS, geometry groups, items, setup action.
    // CHNM is a U32 count then the names (import spec format/03).
    let mut p = Bytes::default();
    p.u32(channels.len() as u32);
    for c in channels {
        p.s0(c);
    }
    body.chunk(b"CHNM", &p)?;
    if !tags.is_empty() {
        let mut p = Bytes::default();
        for t in tags {
            p.s0(t);
        }
        body.chunk(b"TAGS", &p)?;
    }
    Ok(())
}

/// One item per mesh, with its layer settings, parent and Editor Color.
fn write_mesh_items(body: &mut Bytes, items: &[&Item], mesh_id: &BTreeMap<u64, u32>) -> Result<()> {
    for (i, item) in items.iter().enumerate() {
        let mut p = Bytes::default();
        p.s0("mesh");
        p.s0(&text(&item.name));
        p.u32(mesh_id[&item.id]);
        let mut s = Bytes::default();
        s.u32(i as u32);
        s.u32(0);
        s.0.extend_from_slice(&[0xc8, 0xc8, 0xc8, 0xff]);
        p.sub(b"LAYR", &s)?;
        if let Some(parent) = item.parent {
            let parent = mesh_id
                .get(&parent)
                .ok_or("An item's parent was not exported")?;
            let mut s = Bytes::default();
            s.s0("parent");
            s.i32(*parent as i32);
            s.i32(0);
            p.sub(b"LINK", &s)?;
        }
        // Editor Color (IC-Q1): the COLR item tag, only when set.
        if let Some(color) = item.common.editor_color {
            let mut s = Bytes::default();
            s.id(b"COLR");
            s.s0(color.key());
            p.sub(b"ITAG", &s)?;
        }
        body.chunk(b"ITEM", &p)?;
    }
    Ok(())
}

/// LXE-12: one setup action holding every channel value.
fn write_setup(
    body: &mut Bytes,
    items: &[&Item],
    stacks: &[Vec<Row>],
    shading: &Shading,
    channels: &[&str],
) -> Result<()> {
    let mut p = Bytes::default();
    p.s0("setup");
    p.s0("setup");
    p.u32(1);
    let float = |p: &mut Bytes, name: &str, v: f64| -> Result<()> {
        let mut s = Bytes::default();
        s.vx(channel(channels, name));
        s.u16(2);
        s.vx(0);
        s.f32(v);
        p.sub(b"CHAN", &s)
    };
    let string = |p: &mut Bytes, name: &str, v: &str| -> Result<()> {
        let mut s = Bytes::default();
        s.vx(channel(channels, name));
        s.u16(3);
        s.vx(0);
        s.s0(v);
        p.sub(b"CHAN", &s)
    };
    let owner = |p: &mut Bytes, id: u32| -> Result<()> {
        let mut s = Bytes::default();
        s.u32(id);
        p.sub(b"ITEM", &s)
    };
    let mut id = items.len() as u32;
    for ((mesh, item), rows) in (1..).zip(items).zip(stacks) {
        for row in rows {
            id += 1;
            owner(&mut p, id)?;
            string(&mut p, "type", row.type_word)?;
            let Some((kind, value)) = row.values else {
                continue;
            };
            let base = match kind {
                StackKind::Position => "pos",
                StackKind::Rotation => "rot",
                StackKind::Scale => "scl",
            };
            if kind == StackKind::Rotation {
                string(&mut p, "order", "zxy")?;
            }
            for (axis, v) in ["X", "Y", "Z"].into_iter().zip(value.to_array()) {
                float(&mut p, &format!("{base}.{axis}"), v)?;
            }
        }
        if !item.visible {
            owner(&mut p, mesh)?;
            string(&mut p, "visible", "off")?;
        }
    }
    shading.write_values(&mut p, &|name| channel(channels, name))?;
    body.chunk(b"ACTN", &p)
}

/// LXE-01: one FORM of type LXOB, length = file size - 8.
fn form(body: &Bytes) -> Result<Vec<u8>> {
    let len = u32::try_from(body.0.len() + 4).map_err(|_| "LXO file exceeds 4 GiB")?;
    let mut out = Vec::with_capacity(body.0.len() + 12);
    out.extend_from_slice(b"FORM");
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(b"LXOB");
    out.extend_from_slice(&body.0);
    Ok(out)
}

/// LXE-04 to LXE-08 for one mesh: LAYR, PNTS, POLS, then UV maps (VMAD only
/// after POLS), the other vertex maps (LXV-01) and polygon tags.
fn write_layer(
    body: &mut Bytes,
    ordinal: u16,
    item_id: u32,
    l: &Layer<'_>,
    tags: &BTreeMap<String, u16>,
    notes: &mut Vec<String>,
) -> Result<()> {
    let mut p = Bytes::default();
    p.u16(ordinal);
    p.u16(5);
    for _ in 0..3 {
        p.f32(0.0);
    }
    p.s0(&l.name);
    p.i16(-1);
    p.0.extend_from_slice(&2.0f32.to_be_bytes());
    p.0.extend_from_slice(&[0x3d, 0xb2, 0xb8, 0xc2]);
    for v in [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0] {
        p.f32(v);
    }
    p.u32(item_id);
    p.0.extend_from_slice(&LAYR_TAIL);
    body.chunk(b"LAYR", &p)?;
    // LXE-05: file space negates Z.
    let mut p = Bytes::default();
    for v in &l.points {
        p.f32(v.x);
        p.f32(v.y);
        p.f32(-v.z);
    }
    body.chunk(b"PNTS", &p)?;
    // LXE-06: corners reversed, keeping the first, for the mirrored space.
    let mut p = Bytes::default();
    p.id(b"FACE");
    for poly in &l.polygons {
        p.u16(poly.len() as u16);
        p.vx(poly[0]);
        for &v in poly[1..].iter().rev() {
            p.vx(v);
        }
    }
    body.chunk(b"POLS", &p)?;
    // LXE-07: each point's continuous value is its first mapped corner's;
    // corners that differ are seams written as VMAD after POLS.
    let f32_pair = |uv: DVec2| [uv.x as f32, uv.y as f32];
    let mut unmapped = 0;
    for (name, values) in &l.uvs {
        let mut point_uv: BTreeMap<u32, DVec2> = BTreeMap::new();
        for (poly, corners) in l.polygons.iter().zip(values) {
            for (&v, uv) in poly.iter().zip(corners) {
                if let Some(uv) = uv {
                    point_uv.entry(v).or_insert(*uv);
                }
            }
        }
        let mut seams = Vec::new();
        for (f, (poly, corners)) in l.polygons.iter().zip(values).enumerate() {
            for (&v, uv) in poly.iter().zip(corners) {
                match uv {
                    Some(uv) if f32_pair(*uv) != f32_pair(point_uv[&v]) => {
                        seams.push((v, f as u32, *uv))
                    }
                    None if point_uv.contains_key(&v) => unmapped += 1,
                    _ => {}
                }
            }
        }
        if point_uv.is_empty() {
            continue;
        }
        let mut p = Bytes::default();
        p.id(b"TXUV");
        p.u16(2);
        p.s0(name);
        for (&v, uv) in &point_uv {
            p.vx(v);
            p.f32(uv.x);
            p.f32(uv.y);
        }
        body.chunk(b"VMAP", &p)?;
        if !seams.is_empty() {
            let mut p = Bytes::default();
            p.id(b"TXUV");
            p.u16(2);
            p.s0(name);
            for (v, f, uv) in seams {
                p.vx(v);
                p.vx(f);
                p.f32(uv.x);
                p.f32(uv.y);
            }
            body.chunk(b"VMAD", &p)?;
        }
    }
    if unmapped > 0 {
        notes.push(format!(
            "{}: {unmapped} UV-less corner(s) take their point's UV in LXO",
            l.name
        ));
    }
    let source = super::vmap_write::Source {
        mesh: l.mesh,
        name: &l.name,
        kept: &l.kept,
        remap: &l.remap,
        points: l.points.len(),
    };
    super::vmap_write::write_maps(body, &source, notes)?;
    // LXE-08: material then part tags, per polygon.
    for (kind, pick) in [(b"MATR", 0), (b"PART", 1)] {
        let entries: Vec<(u32, u16)> = l
            .labels
            .iter()
            .enumerate()
            .filter_map(|(f, labels)| {
                let label = if pick == 0 { &labels.0 } else { &labels.1 };
                label.as_ref().map(|t| (f as u32, tags[t]))
            })
            .collect();
        if entries.is_empty() {
            continue;
        }
        let mut p = Bytes::default();
        p.id(kind);
        for (f, t) in entries {
            p.vx(f);
            p.vx(u32::from(t));
        }
        body.chunk(b"PTAG", &p)?;
    }
    write_picks(body, l, tags)
}

/// Polygon selection sets: one `PTAG PICK` record per polygon in a set
/// (LXV-12).
fn write_picks(body: &mut Bytes, l: &Layer<'_>, tags: &BTreeMap<String, u16>) -> Result<()> {
    if l.picks.iter().all(Option::is_none) {
        return Ok(());
    }
    let mut p = Bytes::default();
    p.id(b"PICK");
    for (f, pick) in l.picks.iter().enumerate() {
        if let Some(pick) = pick {
            p.vx(f as u32);
            p.vx(u32::from(tags[pick]));
        }
    }
    body.chunk(b"PTAG", &p)
}

#[cfg(test)]
mod materials_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod vmap_tests;
