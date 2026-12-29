//! LXO vertex maps in (spec lxo-vmaps-2026-12-22, LXV-03 to LXV-15 and
//! LXV-30): weight, colour, normal and morph maps, vertex, edge and polygon
//! selection sets and subdivision weights, for all three LXO readers (the
//! LXE export profile, format 16/17 and formats 2 to 4). UV maps stay with
//! each reader, which already reads them.
//!
//! A reader gathers a layer's map chunks and polygon selection tags here
//! while it reads the file, with polygon numbers already turned into the
//! mesh's face indices, and calls [`apply`] once the layer's mesh has its
//! points and polygons.
use super::wire::Reader;
use super::{Control, Result};
use crate::hard_edge_map::HARD_EDGE_KEY;
use crate::statistics::MapKind;
use crate::{Mesh, MeshCrease, NormalRow};
use glam::{DVec3, DVec4};
use std::collections::{BTreeMap, BTreeSet};

/// Where a map chunk's values sit: per point (VMAP), per polygon corner
/// (VMAD) or per edge (VMED).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Domain {
    Point,
    Corner,
    Edge,
}

impl Domain {
    pub(super) fn of(chunk: &[u8; 4]) -> Option<Domain> {
        match chunk {
            b"VMAP" => Some(Domain::Point),
            b"VMAD" => Some(Domain::Corner),
            b"VMED" => Some(Domain::Edge),
            _ => None,
        }
    }
}

/// Map kinds this module reads, by kind, dimension and domain (LXV-03
/// table). Corner morph values are LXV-Q02 (no probe has them): left out.
pub(super) fn supported(kind: &[u8; 4], dimension: u16, domain: Domain) -> bool {
    use Domain::*;
    matches!(
        (kind, dimension, domain),
        (b"WGHT", 1, Point | Corner)
            | (b"RGB ", 3, Point | Corner)
            | (b"RGBA", 4, Point | Corner)
            | (b"NORM", 3, Point | Corner)
            | (b"MORF" | b"SPOT", 3, Point)
            | (b"PICK", 0, Point)
            | (b"EPCK", 0, Point | Edge)
            | (b"HARD", 0, Point | Edge)
            | (b"SUBV", 1, Edge)
    )
}

/// The Vertex Maps list kind a map chunk's kind belongs to, for the kept
/// map order (VMO-02); `None` for selection sets and weights.
pub(super) fn order_kind(kind: &[u8; 4]) -> Option<MapKind> {
    match kind {
        b"TXUV" => Some(MapKind::Uv),
        b"WGHT" => Some(MapKind::Weight),
        b"MORF" | b"SPOT" => Some(MapKind::Morph),
        b"RGB " | b"RGBA" => Some(MapKind::Color),
        b"NORM" => Some(MapKind::Normal),
        _ => None,
    }
}

/// One map chunk's records. Values are kept at the file's single
/// precision, `dimension` per record.
pub(super) struct MapRecords {
    pub(super) kind: [u8; 4],
    pub(super) dimension: usize,
    pub(super) name: String,
    pub(super) domain: Domain,
    /// Each record's point.
    pub(super) a: Vec<u32>,
    /// Each record's face index (corners) or other point (edges); empty for
    /// point maps.
    pub(super) b: Vec<u32>,
    pub(super) values: Vec<f32>,
}

impl MapRecords {
    /// Reads a supported map chunk after its head (kind, dimension, name).
    /// `points`: the layer's point count so far. `face` turns a VMAD
    /// polygon number into a face index, `None` for a polygon that wasn't
    /// imported (its record is dropped), or refuses it.
    pub(super) fn read(
        head: ([u8; 4], u16, String),
        domain: Domain,
        r: &mut Reader<'_>,
        points: usize,
        face: &dyn Fn(&Reader<'_>, u32) -> Result<Option<u32>>,
        c: &mut Control<'_>,
    ) -> Result<MapRecords> {
        let (kind, dimension, name) = head;
        let dimension = dimension as usize;
        let mut out = MapRecords {
            kind,
            dimension,
            name,
            domain,
            a: Vec::new(),
            b: Vec::new(),
            values: Vec::new(),
        };
        while !r.done() {
            c.check("vertex maps")?;
            c.charge(16 + 4 * dimension)?;
            let a = r.vx()?;
            if a as usize >= points {
                return Err(r.error("invalid_map_reference", "Map point out of range"));
            }
            let b = match domain {
                Domain::Point => None,
                Domain::Corner => {
                    let polygon = r.vx()?;
                    Some(face(r, polygon)?)
                }
                Domain::Edge => {
                    let b = r.vx()?;
                    if b as usize >= points {
                        return Err(r.error("invalid_map_reference", "Map point out of range"));
                    }
                    Some(Some(b))
                }
            };
            let start = out.values.len();
            for _ in 0..dimension {
                out.values.push(r.f32()? as f32);
            }
            match b {
                Some(None) => out.values.truncate(start),
                Some(Some(b)) => {
                    out.a.push(a);
                    out.b.push(b);
                }
                None => out.a.push(a),
            }
        }
        Ok(out)
    }

    fn value(&self, i: usize) -> &[f32] {
        &self.values[i * self.dimension..(i + 1) * self.dimension]
    }

    fn len(&self) -> usize {
        self.a.len()
    }
}

/// A layer's map chunks and polygon selection tags, gathered until its mesh
/// is complete.
#[derive(Default)]
pub(super) struct Gathered {
    pub(super) maps: Vec<MapRecords>,
    /// (face index, TAGS string) of each `PTAG PICK` record (LXV-12).
    pub(super) picks: Vec<(u32, String)>,
}

/// Counts of records that couldn't be kept, for one note each.
#[derive(Default)]
struct Dropped {
    off_polygon: usize,
    stray_edges: usize,
    stray_points: usize,
    self_edges: usize,
}

/// Puts the gathered maps, sets and weights on `mesh`, whose points and
/// polygons are final (before keyhole splitting, which carries them).
/// Values that can't be kept are counted in `notes`, never dropped
/// silently.
pub(super) fn apply(mesh: &mut Mesh, gathered: Gathered, name: &str, notes: &mut Vec<String>) {
    let mut dropped = Dropped::default();
    let mut creases: BTreeMap<(u32, u32), f64> = BTreeMap::new();
    let mut vertex_weights: BTreeMap<u32, f64> = BTreeMap::new();
    let mut normals: Vec<&MapRecords> = Vec::new();
    for map in &gathered.maps {
        match &map.kind {
            b"WGHT" => weights(mesh, map, &mut dropped),
            b"RGB " | b"RGBA" => colours(mesh, map, &mut dropped),
            b"NORM" => normals.push(map),
            b"MORF" => morphs(mesh, map, false),
            b"SPOT" => morphs(mesh, map, true),
            b"PICK" => vertex_set(mesh, map),
            b"EPCK" => edge_set(mesh, map, &map.name, &mut dropped),
            b"HARD" => edge_set(mesh, map, HARD_EDGE_KEY, &mut dropped),
            b"SUBV" => subdivision_weights(map, &mut creases, &mut vertex_weights),
            _ => {}
        }
    }
    normal_maps(mesh, &normals, &mut dropped);
    polygon_sets(mesh, gathered.picks);
    keep_creases(mesh, creases, &mut dropped);
    keep_vertex_weights(mesh, vertex_weights, &mut dropped);
    for (n, what) in [
        (
            dropped.off_polygon,
            "corner map value(s) on a polygon that doesn't have the point were not imported",
        ),
        (
            dropped.stray_edges,
            "edge weights on edges no polygon has were not imported",
        ),
        (
            dropped.stray_points,
            "vertex subdivision weight(s) on points outside the mesh were not imported",
        ),
        (
            dropped.self_edges,
            "edge set member(s) joining a point to itself were not imported",
        ),
    ] {
        if n > 0 {
            notes.push(format!("{name}: {n} {what}"));
        }
    }
}

/// The corner of face `f` that sits on point `v`.
fn corner(mesh: &Mesh, f: u32, v: u32) -> Option<(usize, usize)> {
    let face = mesh.faces.get(f as usize)?;
    let c = face.vertices.iter().position(|&p| p == v)?;
    Some((f as usize, c))
}

/// Empty corner rows for every face.
fn empty_rows<T: Clone>(mesh: &Mesh) -> Vec<Vec<Option<T>>> {
    mesh.faces
        .iter()
        .map(|f| vec![None; f.vertices.len()])
        .collect()
}

/// Weight maps: point values, and corner values that override them
/// (LXV-04). Negative weights are kept.
fn weights(mesh: &mut Mesh, map: &MapRecords, dropped: &mut Dropped) {
    let value = |i: usize| f64::from(map.value(i)[0]);
    if map.domain == Domain::Point {
        let points = mesh
            .attributes
            .point_weights
            .entry(map.name.clone())
            .or_default();
        for i in 0..map.len() {
            points.insert(map.a[i], value(i));
        }
        return;
    }
    let mut rows = mesh
        .attributes
        .corner_weights
        .remove(&map.name)
        .unwrap_or_else(|| empty_rows(mesh));
    for i in 0..map.len() {
        match corner(mesh, map.b[i], map.a[i]) {
            Some((f, c)) => rows[f][c] = Some(value(i)),
            None => dropped.off_polygon += 1,
        }
    }
    mesh.attributes
        .corner_weights
        .insert(map.name.clone(), rows);
}

/// RGB and RGBA colour maps; an RGB value has alpha 1.
fn colours(mesh: &mut Mesh, map: &MapRecords, dropped: &mut Dropped) {
    if &map.kind == b"RGBA" {
        mesh.attributes.rgba_colors.insert(map.name.clone());
    }
    let value = |i: usize| {
        let v = map.value(i);
        let alpha = v.get(3).copied().unwrap_or(1.0);
        DVec4::new(v[0].into(), v[1].into(), v[2].into(), alpha.into())
    };
    if map.domain == Domain::Point {
        let points = mesh
            .attributes
            .point_colors
            .entry(map.name.clone())
            .or_default();
        for i in 0..map.len() {
            points.insert(map.a[i], value(i));
        }
        return;
    }
    let mut rows = mesh
        .attributes
        .corner_colors
        .remove(&map.name)
        .unwrap_or_else(|| empty_rows(mesh));
    for i in 0..map.len() {
        match corner(mesh, map.b[i], map.a[i]) {
            Some((f, c)) => rows[f][c] = Some(value(i)),
            None => dropped.off_polygon += 1,
        }
    }
    mesh.attributes.corner_colors.insert(map.name.clone(), rows);
}

/// Vertex normal maps: Operandi keeps them per corner, so each corner takes
/// its VMAD value, else its point's VMAP value (LXV-04). Not mirrored in
/// the file (LXV-10).
fn normal_maps(mesh: &mut Mesh, maps: &[&MapRecords], dropped: &mut Dropped) {
    let mut names: Vec<&String> = Vec::new();
    for map in maps {
        if !names.contains(&&map.name) {
            names.push(&map.name);
        }
    }
    for name in names {
        let mut point: Vec<Option<DVec3>> = vec![None; mesh.vertices.len()];
        let mut rows: Vec<Vec<Option<DVec3>>> = empty_rows(mesh);
        let value = |m: &MapRecords, i: usize| {
            let v = m.value(i);
            DVec3::new(v[0].into(), v[1].into(), v[2].into())
        };
        for m in maps.iter().filter(|m| m.name == *name) {
            for i in 0..m.len() {
                match m.domain {
                    Domain::Point => point[m.a[i] as usize] = Some(value(m, i)),
                    _ => match corner(mesh, m.b[i], m.a[i]) {
                        Some((f, c)) => rows[f][c] = Some(value(m, i)),
                        None => dropped.off_polygon += 1,
                    },
                }
            }
        }
        let rows: Vec<NormalRow> = rows
            .into_iter()
            .zip(&mesh.faces)
            .map(|(row, face)| {
                row.into_iter()
                    .zip(&face.vertices)
                    .map(|(n, &v)| n.or(point[v as usize]))
                    .collect::<Vec<_>>()
                    .into()
            })
            .collect();
        let a = &mut mesh.attributes;
        if a.corner_normals.insert(name.clone(), rows).is_none() {
            a.normal_map_order.push(name.clone());
        }
    }
}

/// Relative (MORF) and absolute (SPOT) morph maps, Z negated like the
/// points (LXV-11). A point with no absolute record is at its base
/// position (LXV-13).
fn morphs(mesh: &mut Mesh, map: &MapRecords, absolute: bool) {
    let values: BTreeMap<u32, DVec3> = (0..map.len())
        .map(|i| {
            let v = map.value(i);
            (
                map.a[i],
                DVec3::new(v[0].into(), v[1].into(), -f64::from(v[2])),
            )
        })
        .collect();
    if absolute {
        super::vmap_storage::put_absolute_morph(mesh, &map.name, values);
    } else {
        let morph = mesh
            .attributes
            .relative_morphs
            .entry(map.name.clone())
            .or_default();
        morph.extend(values);
    }
}

/// Vertex selection sets: one record per member point.
fn vertex_set(mesh: &mut Mesh, map: &MapRecords) {
    let set = mesh
        .attributes
        .vertex_sets
        .entry(map.name.clone())
        .or_default();
    set.extend(map.a.iter().copied());
}

/// Edge selection sets: the VMAP head declares the set, VMED records name
/// its edges by their two points, in either order. The Hard Edge map
/// (`HARD`) is written the same way (KC-68).
fn edge_set(mesh: &mut Mesh, map: &MapRecords, key: &str, dropped: &mut Dropped) {
    let set = mesh.attributes.edge_sets.entry(key.to_owned()).or_default();
    if map.domain != Domain::Edge {
        return;
    }
    for i in 0..map.len() {
        let (a, b) = (map.a[i], map.b[i]);
        if a == b {
            dropped.self_edges += 1;
        } else {
            set.insert((a.min(b), a.max(b)));
        }
    }
}

/// SUBV records: an edge weight, or a vertex weight when both points are
/// the same point (LXV-14). Endpoint order doesn't matter (LXV-15).
fn subdivision_weights(
    map: &MapRecords,
    creases: &mut BTreeMap<(u32, u32), f64>,
    vertex_weights: &mut BTreeMap<u32, f64>,
) {
    for i in 0..map.len() {
        let (a, b, w) = (map.a[i], map.b[i], f64::from(map.value(i)[0]));
        if a == b {
            vertex_weights.insert(a, w);
        } else {
            creases.insert((a.min(b), a.max(b)), w);
        }
    }
}

/// Edge weights are kept only on polygon edges; zero is no weight.
fn keep_creases(mesh: &mut Mesh, weights: BTreeMap<(u32, u32), f64>, dropped: &mut Dropped) {
    if weights.is_empty() {
        return;
    }
    let edges: BTreeSet<(u32, u32)> = mesh.edges().into_iter().collect();
    mesh.attributes.creases = weights
        .into_iter()
        .filter(|&(_, w)| w != 0.)
        .filter(|&(edge, w)| {
            let keep = w.is_finite() && edges.contains(&edge);
            dropped.stray_edges += usize::from(!keep);
            keep
        })
        .map(|((a, b), weight)| MeshCrease { a, b, weight })
        .collect();
}

/// Vertex SubD weights (LXV-14), as the mesh stores them: a fraction per
/// point, zero meaning no weight (VW-01).
fn keep_vertex_weights(mesh: &mut Mesh, weights: BTreeMap<u32, f64>, dropped: &mut Dropped) {
    let points = mesh.vertices.len();
    for (p, w) in weights {
        if w == 0. {
            continue;
        }
        if w.is_finite() && (p as usize) < points {
            mesh.attributes.vertex_weights.insert(p, w);
        } else {
            dropped.stray_points += 1;
        }
    }
}

/// Polygon selection sets from `PTAG PICK` tags: a tag names one set, or
/// several joined with `;` (LXV-12).
fn polygon_sets(mesh: &mut Mesh, picks: Vec<(u32, String)>) {
    let faces = mesh.faces.len();
    for (f, tag) in picks {
        if f as usize >= faces {
            continue;
        }
        for set in tag.split(';').filter(|s| !s.is_empty()) {
            mesh.attributes
                .polygon_sets
                .entry(set.to_owned())
                .or_default()
                .insert(f);
        }
    }
}
