//! LXO vertex maps out (spec lxo-vmaps-2026-12-22, LXV-01 to LXV-20):
//! every weight, colour, normal and morph map, vertex, edge and polygon
//! selection set and subdivision edge weight of a mesh, after its POLS
//! chunk. UVs stay with `export.rs` (LXE-07). What LXO has no kind for is
//! named in the export notes (LXV-20), never dropped silently.
use super::export::Bytes;
use crate::color_maps::ColorKind;
use crate::geometry::mesh_attributes::BOOLEAN_SEAM_KEY;
use crate::statistics::MapKind;
use crate::{Mesh, Result};
use std::collections::BTreeMap;

/// The part of a mesh that one LXO layer holds.
pub(super) struct Source<'a> {
    pub(super) mesh: &'a Mesh,
    /// Layer name, for notes.
    pub(super) name: &'a str,
    /// The mesh's face index of each written polygon, in POLS order.
    pub(super) kept: &'a [usize],
    /// Each mesh point's index in the file, `u32::MAX` when it isn't
    /// written (no written polygon uses it, LXE-Q04).
    pub(super) remap: &'a [u32],
    /// How many points the file has.
    pub(super) points: usize,
}

impl Source<'_> {
    fn file_point(&self, v: u32) -> Option<u32> {
        self.remap
            .get(v as usize)
            .copied()
            .filter(|&p| p != u32::MAX)
    }
}

/// Typed map kinds the LXO table has a row for (LXV-03); the rest are
/// named in the notes.
fn typed_kind_written(kind: &str) -> bool {
    matches!(
        kind,
        "weight1" | "rgb3" | "rgba4" | "normal3" | "relative_morph3" | "absolute_position3"
    ) || kind == crate::geometry::mesh_attributes::CLAY_POLYGON_ID
}

/// Writes every map, set and weight of `s` after its POLS chunk, in the
/// mesh's map order per kind (LXV-17).
pub(super) fn write_maps(body: &mut Bytes, s: &Source<'_>, notes: &mut Vec<String>) -> Result<()> {
    let mut off_layer = 0;
    weight_maps(body, s, &mut off_layer)?;
    colour_maps(body, s, &mut off_layer)?;
    normal_maps(body, s)?;
    morph_maps(body, s, &mut off_layer, notes)?;
    vertex_sets(body, s, &mut off_layer)?;
    edge_sets(body, s, &mut off_layer)?;
    subdivision_weights(body, s, &mut off_layer)?;
    for (name, map) in &s.mesh.attributes.typed_maps {
        if !typed_kind_written(&map.kind) {
            notes.push(format!(
                "{}: {} map '{name}' ({}) not exported (LXO has no matching kind)",
                s.name,
                MapKind::of_typed(&map.kind).label(),
                map.kind
            ));
        }
    }
    if off_layer > 0 {
        notes.push(format!(
            "{}: {off_layer} map value(s) on points or edges no exported polygon uses were left out",
            s.name
        ));
    }
    Ok(())
}

/// A map chunk's head (LXV-03): kind, dimension, name.
fn head(kind: &[u8; 4], dimension: u16, name: &str) -> Bytes {
    let mut p = Bytes::default();
    p.id(kind);
    p.u16(dimension);
    p.s0(&super::export::text(name));
    p
}

/// A map that can differ per corner (LXV-04 (a)): each point's value in
/// VMAP, the corners that differ from it in VMAD. A point with no value of
/// its own gets a VMAP record only when all its corners share one value;
/// otherwise each valued corner is a VMAD record, so a corner with no value
/// stays without one.
fn corner_map<const N: usize>(
    body: &mut Bytes,
    kind: &[u8; 4],
    name: &str,
    s: &Source<'_>,
    point: impl Fn(u32) -> Option<[f32; N]>,
    corner: impl Fn(usize, usize) -> Option<[f32; N]>,
) -> Result<()> {
    let mesh = s.mesh;
    let mut values: Vec<Option<[f32; N]>> = vec![None; s.points];
    // A point with no value of its own whose corners don't all agree.
    let mut mixed = vec![false; s.points];
    let mut own = vec![false; s.points];
    for (v, slot) in s.remap.iter().enumerate() {
        if *slot != u32::MAX {
            values[*slot as usize] = point(v as u32);
            own[*slot as usize] = values[*slot as usize].is_some();
        }
    }
    let mut seen = vec![false; s.points];
    for &f in s.kept {
        for (c, &v) in mesh.faces[f].vertices.iter().enumerate() {
            let p = s.remap[v as usize] as usize;
            if own[p] || mixed[p] {
                continue;
            }
            let value = corner(f, c);
            if !seen[p] {
                seen[p] = true;
                values[p] = value;
            } else if values[p] != value {
                mixed[p] = true;
                values[p] = None;
            }
            if value.is_none() && values[p].is_none() && seen[p] {
                // A corner with no value: the point can't share one.
                mixed[p] = true;
            }
        }
    }
    let mut seams = head(kind, N as u16, name);
    let mut any_seam = false;
    for (i, &f) in s.kept.iter().enumerate() {
        for (c, &v) in mesh.faces[f].vertices.iter().enumerate() {
            let p = s.remap[v as usize];
            let value = corner(f, c).or_else(|| point(v));
            if let Some(value) = value
                && values[p as usize] != Some(value)
            {
                seams.vx(p);
                seams.vx(i as u32);
                value.iter().for_each(|x| seams.f32(f64::from(*x)));
                any_seam = true;
            }
        }
    }
    let mut p = head(kind, N as u16, name);
    for (i, value) in values.iter().enumerate() {
        if let Some(value) = value {
            p.vx(i as u32);
            value.iter().for_each(|x| p.f32(f64::from(*x)));
        }
    }
    body.chunk(b"VMAP", &p)?;
    if any_seam {
        body.chunk(b"VMAD", &seams)?;
    }
    Ok(())
}

/// Counts stored point values on points the file doesn't hold.
fn count_off_layer<T>(s: &Source<'_>, points: &BTreeMap<u32, T>, off: &mut usize) {
    *off += points
        .keys()
        .filter(|&&v| s.file_point(v).is_none())
        .count();
}

fn typed<'a>(mesh: &'a Mesh, name: &str, kinds: &[&str]) -> Option<&'a crate::TypedMap> {
    mesh.attributes
        .typed_maps
        .get(name)
        .filter(|m| kinds.contains(&m.kind.as_str()))
}

fn typed_point<const N: usize>(map: Option<&crate::TypedMap>, v: u32) -> Option<[f32; N]> {
    let p = map?.points.get(&v)?;
    Some(std::array::from_fn(|i| p[i] as f32))
}

fn typed_corner<const N: usize>(
    map: Option<&crate::TypedMap>,
    f: usize,
    c: usize,
) -> Option<[f32; N]> {
    let p = map?.corners.get(f)?.get(c)?.as_ref()?;
    Some(std::array::from_fn(|i| p[i] as f32))
}

/// Weight maps (`WGHT`): stored as they are, negatives too.
fn weight_maps(body: &mut Bytes, s: &Source<'_>, off: &mut usize) -> Result<()> {
    let a = &s.mesh.attributes;
    for name in crate::scene_items::vertex_map_order::ordered(s.mesh, MapKind::Weight) {
        let points = a.point_weights.get(&name);
        let corners = a.corner_weights.get(&name);
        let t = typed(s.mesh, &name, &["weight1"]);
        if let Some(points) = points {
            count_off_layer(s, points, off);
        }
        corner_map::<1>(
            body,
            b"WGHT",
            &name,
            s,
            |v| (points.and_then(|m| m.get(&v)).map(|w| [*w as f32])).or_else(|| typed_point(t, v)),
            |f, c| {
                (corners.and_then(|m| m[f][c]).map(|w| [w as f32]))
                    .or_else(|| typed_corner(t, f, c))
            },
        )?;
    }
    Ok(())
}

/// Colour maps: `RGBA` or `RGB ` by the map's kind
/// (`color_maps::kind_of`, CLR-01; LWO export chooses the same way). Values as stored (LXV-03).
fn colour_maps(body: &mut Bytes, s: &Source<'_>, off: &mut usize) -> Result<()> {
    let a = &s.mesh.attributes;
    for name in crate::scene_items::vertex_map_order::ordered(s.mesh, MapKind::Color) {
        let points = a.point_colors.get(&name);
        let corners = a.corner_colors.get(&name);
        let t = typed(s.mesh, &name, &["rgb3", "rgba4"]);
        if let Some(points) = points {
            count_off_layer(s, points, off);
        }
        let alpha = crate::color_maps::kind_of(s.mesh, &name) == Some(ColorKind::Rgba);
        let point = |v: u32| {
            (points
                .and_then(|m| m.get(&v))
                .map(|c| c.as_vec4().to_array()))
            .or_else(|| typed_rgba(t, typed_point::<3>(t, v), || typed_point(t, v)))
        };
        let corner = |f: usize, c: usize| {
            (corners
                .and_then(|m| m[f][c])
                .map(|c| c.as_vec4().to_array()))
            .or_else(|| typed_rgba(t, typed_corner::<3>(t, f, c), || typed_corner(t, f, c)))
        };
        if alpha {
            corner_map::<4>(body, b"RGBA", &name, s, point, corner)?;
        } else {
            let rgb = |c: [f32; 4]| [c[0], c[1], c[2]];
            corner_map::<3>(
                body,
                b"RGB ",
                &name,
                s,
                |v| point(v).map(rgb),
                |f, c| corner(f, c).map(rgb),
            )?;
        }
    }
    Ok(())
}

/// A typed colour map's value as RGBA: an `rgba4` map's own, an `rgb3`
/// map's with alpha 1.
fn typed_rgba(
    t: Option<&crate::TypedMap>,
    rgb: Option<[f32; 3]>,
    rgba: impl Fn() -> Option<[f32; 4]>,
) -> Option<[f32; 4]> {
    if t?.kind == "rgba4" {
        rgba()
    } else {
        rgb.map(|[r, g, b]| [r, g, b, 1.])
    }
}

/// Vertex normal maps (`NORM`): as stored, not mirrored (LXV-10). Hard
/// edges are the corners that differ (VMAD).
fn normal_maps(body: &mut Bytes, s: &Source<'_>) -> Result<()> {
    let a = &s.mesh.attributes;
    for name in crate::scene_items::vertex_map_order::ordered(s.mesh, MapKind::Normal) {
        let rows = a.corner_normals.get(&name);
        let t = typed(s.mesh, &name, &["normal3"]);
        corner_map::<3>(
            body,
            b"NORM",
            &name,
            s,
            |v| typed_point(t, v),
            |f, c| (rows.and_then(|r| r[f][c].get_f32())).or_else(|| typed_corner(t, f, c)),
        )?;
    }
    Ok(())
}

/// Morph maps: relative offsets (`MORF`) and absolute positions (`SPOT`),
/// both with Z negated (LXV-11). Point values only (LXV-Q02).
fn morph_maps(
    body: &mut Bytes,
    s: &Source<'_>,
    off: &mut usize,
    notes: &mut Vec<String>,
) -> Result<()> {
    let a = &s.mesh.attributes;
    for name in crate::scene_items::vertex_map_order::ordered(s.mesh, MapKind::Morph) {
        let (kind, values) = if let Some(m) = super::vmap_storage::absolute_morph(s.mesh, &name) {
            if super::vmap_storage::absolute_has_corners(s.mesh, &name) {
                notes.push(format!(
                    "{}: per-corner positions of morph '{name}' not exported (LXO morphs are per point)",
                    s.name
                ));
            }
            (b"SPOT", m)
        } else if let Some(m) = a.relative_morphs.get(&name) {
            (b"MORF", m.clone())
        } else if let Some(t) = typed(s.mesh, &name, &["relative_morph3"]) {
            let m = (t.points.iter())
                .map(|(&v, d)| (v, glam::DVec3::new(d[0], d[1], d[2])))
                .collect();
            (b"MORF", m)
        } else {
            continue;
        };
        count_off_layer(s, &values, off);
        let mut p = head(kind, 3, &name);
        for (v, d) in &values {
            if let Some(i) = s.file_point(*v) {
                p.vx(i);
                p.f32(d.x);
                p.f32(d.y);
                p.f32(-d.z);
            }
        }
        body.chunk(b"VMAP", &p)?;
    }
    Ok(())
}

/// Vertex selection sets (`PICK`): one record per member point.
fn vertex_sets(body: &mut Bytes, s: &Source<'_>, off: &mut usize) -> Result<()> {
    for (name, set) in &s.mesh.attributes.vertex_sets {
        let mut p = head(b"PICK", 0, name);
        let mut files: Vec<u32> = Vec::with_capacity(set.len());
        for &v in set {
            match s.file_point(v) {
                Some(i) => files.push(i),
                None => *off += 1,
            }
        }
        files.sort_unstable();
        files.into_iter().for_each(|i| p.vx(i));
        body.chunk(b"VMAP", &p)?;
    }
    Ok(())
}

/// Edge selection sets (`EPCK`): an empty VMAP head declares the set, then
/// a VMED record per member edge (LXV-03). The Hard Edge map goes the same
/// way under its own kind (KC-68). The Boolean seam stays out.
fn edge_sets(body: &mut Bytes, s: &Source<'_>, off: &mut usize) -> Result<()> {
    let sets = &s.mesh.attributes.edge_sets;
    for (name, set) in (sets.iter()).filter(|(k, _)| *k != BOOLEAN_SEAM_KEY) {
        let (kind, name) = if name == crate::hard_edge_map::HARD_EDGE_KEY {
            (b"HARD", crate::hard_edge_map::HARD_EDGE_MAP)
        } else {
            (b"EPCK", name.as_str())
        };
        body.chunk(b"VMAP", &head(kind, 0, name))?;
        let mut p = head(kind, 0, name);
        let mut any = false;
        for &(a, b) in set {
            match (s.file_point(a), s.file_point(b)) {
                (Some(a), Some(b)) => {
                    p.vx(a);
                    p.vx(b);
                    any = true;
                }
                _ => *off += 1,
            }
        }
        if any {
            body.chunk(b"VMED", &p)?;
        }
    }
    Ok(())
}

/// Subdivision weights: VMED `SUBV` named `Subdivision`, the weight as a
/// fraction (LXV-03, LXV-15); a vertex weight is a record from the point
/// to itself (LXV-14).
fn subdivision_weights(body: &mut Bytes, s: &Source<'_>, off: &mut usize) -> Result<()> {
    let attributes = &s.mesh.attributes;
    if attributes.creases.is_empty() && attributes.vertex_weights.is_empty() {
        return Ok(());
    }
    let mut p = head(b"SUBV", 1, "Subdivision");
    let mut any = false;
    let edges = (attributes.creases.iter()).map(|c| (c.a, c.b, c.weight));
    let points = (attributes.vertex_weights.iter()).map(|(&v, &w)| (v, v, w));
    for (a, b, weight) in edges.chain(points) {
        match (s.file_point(a), s.file_point(b)) {
            (Some(a), Some(b)) => {
                p.vx(a);
                p.vx(b);
                p.f32(weight);
                any = true;
            }
            _ => *off += 1,
        }
    }
    if any {
        body.chunk(b"VMED", &p)?;
    }
    Ok(())
}

/// Each written polygon's polygon selection tag (LXV-12): its sets' names
/// joined with `;`, in name order (readers ignore the order, LXV-12);
/// `None` for a polygon in no set. A set whose name holds `;` is written
/// as is, as the reference does, and reopens as several sets: the notes
/// say which (LXV-12). Empty sets have no polygon to carry them.
pub(super) fn polygon_set_tags(
    mesh: &Mesh,
    name: &str,
    kept: &[usize],
    notes: &mut Vec<String>,
) -> Vec<Option<String>> {
    let sets = &mesh.attributes.polygon_sets;
    if sets.is_empty() {
        return Vec::new();
    }
    let mut members: Vec<Vec<&str>> = vec![Vec::new(); mesh.faces.len()];
    let mut written_face = vec![false; mesh.faces.len()];
    kept.iter().for_each(|&f| written_face[f] = true);
    for bookmark in crate::workplane_bookmarks::bookmark_names(mesh) {
        notes.push(format!(
            "{name}: work plane bookmark '{bookmark}' was not exported"
        ));
    }
    for (set, faces) in crate::workplane_bookmarks::named_polygon_sets(&mesh.attributes) {
        if set.is_empty() {
            notes.push(format!(
                "{name}: a polygon selection set with no name was not exported"
            ));
            continue;
        }
        if set.contains(';') {
            let parts: Vec<&str> = set.split(';').filter(|p| !p.is_empty()).collect();
            notes.push(format!(
                "{name}: polygon selection set '{set}' will reopen as the sets '{}' (LXO joins set names with ';')",
                parts.join("', '")
            ));
        }
        let mut written = false;
        for &f in faces {
            if let Some(m) = members.get_mut(f as usize) {
                m.push(set);
            }
            written |= written_face.get(f as usize).copied().unwrap_or(false);
        }
        if !written {
            notes.push(format!(
                "{name}: polygon selection set '{set}' has no exported polygon and was not exported"
            ));
        }
    }
    kept.iter()
        .map(|&f| (!members[f].is_empty()).then(|| members[f].join(";")))
        .collect()
}
