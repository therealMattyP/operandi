//! Random meshes for the `MeshCarry` old-versus-new checks: a small grid
//! of quads and triangles that passes `Mesh::validate`, with every kind of
//! extra data filled on some elements only, UV seams (equal points with
//! two record ids), now and then a fin edge (an exceptional-edge ledger
//! entry), a loose point and a two-point line. [`damage`] then breaks one
//! thing (a list of the wrong length, a number past the end) so refusals
//! and panics are compared too.
use crate::{
    Face, Mesh, MeshAttributes, MeshCrease, NormalRow, PolygonRepresentation, SetKind, SetRef,
    TypedMap,
};
use glam::{DVec2, DVec3, DVec4};
use std::collections::{BTreeMap, BTreeSet};

/// A small repeatable random source (an LCG; the constants are Knuth's
/// MMIX ones), so a failure names a round that fails again.
pub(crate) struct Random(pub u64);
impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
    pub fn unit(&mut self) -> f64 {
        self.below(1000) as f64 / 1000.
    }
}

/// Grid points per side: 2 to this many.
const MAX_SIDE: usize = 5;

/// A random mesh that passes `Mesh::validate`.
pub(crate) fn valid_mesh(r: &mut Random) -> Mesh {
    let mut mesh = grid(r);
    let line = r.chance(25);
    if line {
        // A loose two-point line between two new points.
        let n = mesh.vertices.len() as u32;
        mesh.vertices.push(DVec3::new(-1., -1., 0.));
        mesh.vertices.push(DVec3::new(-2., -1., 0.));
        mesh.faces.push(plain_face(vec![n, n + 1], r));
    }
    for _ in 0..r.below(3) {
        mesh.vertices.push(DVec3::new(9., r.unit(), r.unit()));
    }
    let sizes: Vec<usize> = mesh.faces.iter().map(|f| f.vertices.len()).collect();
    for f in mesh.faces.iter_mut() {
        if r.chance(20) {
            f.uv = Some((0..f.vertices.len()).map(|_| uv_of(r)).collect());
        }
    }
    let names = names(r);
    let mut records = BTreeMap::new();
    for name in &names {
        let (map, ids) = seamed_uvs(r, &mesh);
        mesh.uv_maps.insert(name.clone(), map);
        if r.chance(60) {
            records.insert(name.clone(), ids);
        }
    }
    let edges = mesh.edges();
    let mut a = MeshAttributes::default();
    fill_point_data(r, &mut a, &names, mesh.vertices.len());
    fill_corner_data(r, &mut a, &names, &sizes, mesh.vertices.len());
    a.uv_records = records;
    fill_polygon_data(r, &mut a, &names, sizes.len(), line);
    fill_edge_data(r, &mut a, &names, &edges);
    a.current_uv_map = r.chance(30).then(|| "map 0".to_string());
    *mesh.attributes = a;
    mesh.attributes.extrude_edge_uses = mesh.edge_uses();
    mesh
}

/// A grid of quads, some split into two triangles, plus now and then a fin:
/// a triangle on the first polygon's first edge in the same direction, so
/// that edge is exceptional.
fn grid(r: &mut Random) -> Mesh {
    let (w, h) = (2 + r.below(MAX_SIDE - 1), 2 + r.below(MAX_SIDE - 1));
    let mut mesh = Mesh {
        vertices: (0..w * h)
            .map(|i| DVec3::new((i % w) as f64, (i / w) as f64, r.unit() * 0.1))
            .collect(),
        ..Default::default()
    };
    let at = |x: usize, y: usize| (y * w + x) as u32;
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let q = [at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)];
            if r.chance(30) {
                mesh.faces.push(plain_face(vec![q[0], q[1], q[2]], r));
                mesh.faces.push(plain_face(vec![q[0], q[2], q[3]], r));
            } else {
                mesh.faces.push(plain_face(q.to_vec(), r));
            }
        }
    }
    if r.chance(20) {
        let (a, b) = (mesh.faces[0].vertices[0], mesh.faces[0].vertices[1]);
        let tip = mesh.vertices.len() as u32;
        mesh.vertices.push(DVec3::new(0.5, 0., 1.));
        mesh.faces.push(plain_face(vec![a, b, tip], r));
    }
    mesh
}

fn plain_face(vertices: Vec<u32>, r: &mut Random) -> Face {
    Face {
        vertices,
        uv: None,
        material: format!("material {}", r.below(3)).into(),
        smooth: r.chance(50),
        part: r.chance(40).then(|| format!("part {}", r.below(3)).into()),
        material_label: r.chance(20).then(|| "label".into()),
    }
}

fn uv_of(r: &mut Random) -> DVec2 {
    DVec2::new(r.unit(), r.unit())
}

fn names(r: &mut Random) -> Vec<String> {
    (0..r.below(3)).map(|i| format!("map {i}")).collect()
}

/// Some of `0..count`.
fn some_of(r: &mut Random, count: usize) -> BTreeSet<u32> {
    (0..count as u32).filter(|_| r.chance(40)).collect()
}

/// Per-corner rows, each corner filled now and then.
fn rows<T>(
    r: &mut Random,
    sizes: &[usize],
    mut cell: impl FnMut(&mut Random) -> T,
) -> Vec<Vec<Option<T>>> {
    sizes
        .iter()
        .map(|&n| (0..n).map(|_| r.chance(60).then(|| cell(r))).collect())
        .collect()
}

fn fill_point_data(r: &mut Random, a: &mut MeshAttributes, names: &[String], points: usize) {
    for name in names {
        a.vertex_sets.insert(name.clone(), some_of(r, points));
        let some = some_of(r, points);
        a.point_weights
            .insert(name.clone(), some.iter().map(|&v| (v, r.unit())).collect());
        let some = some_of(r, points);
        a.point_colors.insert(
            name.clone(),
            some.iter().map(|&v| (v, DVec4::splat(r.unit()))).collect(),
        );
        let some = some_of(r, points);
        a.relative_morphs.insert(
            name.clone(),
            some.iter().map(|&v| (v, DVec3::splat(r.unit()))).collect(),
        );
        // A continuous UV map needs a coordinate map of its name; `names`
        // names those too.
        let some = some_of(r, points);
        a.point_uvs
            .insert(name.clone(), some.iter().map(|&v| (v, uv_of(r))).collect());
    }
}

fn fill_corner_data(
    r: &mut Random,
    a: &mut MeshAttributes,
    names: &[String],
    sizes: &[usize],
    points: usize,
) {
    for name in names {
        let points = some_of(r, points);
        a.typed_maps.insert(
            name.clone(),
            TypedMap {
                kind: "weight1".into(),
                dimension: 1,
                zero_default: r.chance(50),
                points: points.iter().map(|&v| (v, vec![r.unit()])).collect(),
                corners: if r.chance(50) {
                    rows(r, sizes, |r| vec![r.unit()])
                } else {
                    Vec::new()
                },
            },
        );
        a.corner_weights
            .insert(name.clone(), rows(r, sizes, |r| r.unit()));
        a.corner_colors
            .insert(name.clone(), rows(r, sizes, |r| DVec4::splat(r.unit())));
        a.corner_normals.insert(
            name.clone(),
            rows(r, sizes, |r| DVec3::splat(r.unit()))
                .into_iter()
                .map(NormalRow::from)
                .collect(),
        );
        a.normal_map_order.push(name.clone());
    }
}

/// One UV map (coordinates on some corners) and its record ids. Each
/// filled corner sits on one of two sides of a seam at its point: the same
/// point gets different coordinates and ids on the two sides, and equal
/// ones on the same side.
fn seamed_uvs(r: &mut Random, mesh: &Mesh) -> (UvRows, IdRows) {
    let offset = DVec2::new(r.unit(), r.unit());
    let mut map = Vec::new();
    let mut ids = Vec::new();
    for f in mesh.faces.iter() {
        let (mut uvs, mut row) = (Vec::new(), Vec::new());
        for &v in &f.vertices {
            let filled = r.chance(70);
            let side = r.below(2) as u32;
            let at = offset + DVec2::new(v as f64 * 0.01, side as f64 * 0.5);
            uvs.push(filled.then_some(at));
            row.push((filled && r.chance(90)).then_some(v * 2 + side));
        }
        map.push(uvs);
        ids.push(row);
    }
    (map, ids)
}

type UvRows = Vec<Vec<Option<DVec2>>>;
type IdRows = Vec<Vec<Option<u32>>>;

fn fill_polygon_data(
    r: &mut Random,
    a: &mut MeshAttributes,
    names: &[String],
    faces: usize,
    line: bool,
) {
    for name in names {
        a.polygon_sets.insert(name.clone(), some_of(r, faces));
    }
    if line || r.chance(40) {
        a.representations = (0..faces)
            .map(|_| {
                if r.chance(50) {
                    PolygonRepresentation::Subdivs
                } else {
                    PolygonRepresentation::Face
                }
            })
            .collect();
        if line {
            a.representations[faces - 1] = PolygonRepresentation::Polyline {
                closed: false,
                curve: Default::default(),
            };
        }
    }
    if r.chance(50) {
        a.smoothing_labels = (0..faces)
            .map(|i| r.chance(50).then(|| format!("group {i}")))
            .collect();
    }
    if r.chance(30) {
        a.degenerate_faces = some_of(r, faces);
    }
}

fn fill_edge_data(r: &mut Random, a: &mut MeshAttributes, names: &[String], edges: &[(u32, u32)]) {
    for name in names {
        let set = edges.iter().copied().filter(|_| r.chance(30)).collect();
        a.edge_sets.insert(name.clone(), set);
        if r.chance(50) {
            let refs = vec![SetRef {
                kind: SetKind::Edge,
                name: name.clone(),
            }];
            a.set_groups.insert(format!("group {name}"), refs);
        }
    }
    for &(a_, b) in edges {
        if r.chance(20) {
            let weight = r.unit();
            a.creases.push(MeshCrease { a: a_, b, weight });
        }
    }
}

/// Break one thing in `mesh`, as a damaged file or a buggy tool might:
/// a corner list of the wrong length, a polygon or point number past the
/// end, a crease on no edge.
pub(crate) fn damage(r: &mut Random, mesh: &mut Mesh) {
    let faces = mesh.faces.len() as u32;
    let points = mesh.vertices.len() as u32;
    let a = &mut mesh.attributes;
    match r.below(7) {
        0 => {
            a.polygon_sets
                .insert("past".into(), BTreeSet::from([faces + 1]));
        }
        1 => {
            a.corner_weights
                .insert("short".into(), vec![vec![None]; faces as usize - 1]);
        }
        2 => {
            a.vertex_sets
                .insert("past".into(), BTreeSet::from([points + 2]));
        }
        3 => a.creases.push(MeshCrease {
            a: 0,
            b: points - 1,
            weight: 1.,
        }),
        4 => {
            if let Some(row) = a
                .corner_colors
                .values_mut()
                .next()
                .and_then(|m| m.first_mut())
            {
                row.pop();
            } else {
                a.smoothing_labels = vec![None; faces as usize + 1];
            }
        }
        5 => {
            a.degenerate_faces.insert(faces + 3);
        }
        _ => {
            let map: BTreeMap<u32, f64> = BTreeMap::from([(points + 5, 1.)]);
            a.point_weights.insert("past".into(), map);
        }
    }
}

/// Grid meshes stay valid: the generator is only useful if most rounds
/// reach the code under test.
#[test]
fn the_random_meshes_are_valid() {
    for round in 0..300 {
        let mesh = valid_mesh(&mut Random(round));
        mesh.validate()
            .unwrap_or_else(|e| panic!("round {round}: {e}"));
    }
}

/// Polygons in the speed probes' mesh.
pub(crate) const PROBE_FACES: usize = 1_000_000;

/// A million quads in a strip, with one UV map (record ids on) and one
/// normal map, for the opt-in speed probes.
pub(crate) fn probe_mesh() -> Mesh {
    let quads = PROBE_FACES;
    let mut mesh = Mesh {
        vertices: (0..=quads)
            .flat_map(|i| [DVec3::new(i as f64, 0., 0.), DVec3::new(i as f64, 1., 0.)])
            .collect(),
        ..Default::default()
    };
    let corners = |i: u32| [2 * i, 2 * i + 2, 2 * i + 3, 2 * i + 1];
    *mesh.faces = (0..quads as u32)
        .map(|i| Face {
            vertices: corners(i).to_vec(),
            uv: None,
            material: "Default".into(),
            smooth: true,
            part: None,
            material_label: None,
        })
        .collect();
    let uv = |v: u32| DVec2::new((v / 2) as f64 * 1e-6, (v % 2) as f64);
    mesh.uv_maps.insert(
        "UV".into(),
        (0..quads as u32)
            .map(|i| corners(i).iter().map(|&v| Some(uv(v))).collect())
            .collect(),
    );
    mesh.attributes.uv_records.insert(
        "UV".into(),
        (0..quads as u32)
            .map(|i| corners(i).iter().map(|&v| Some(v)).collect())
            .collect(),
    );
    mesh.attributes.corner_normals.insert(
        "Normals".into(),
        vec![NormalRow::filled(4, DVec3::Z); quads],
    );
    mesh.attributes.normal_map_order.push("Normals".into());
    mesh
}

/// Time and peak memory above the start (MB) of `f`, on Linux (memory 0
/// elsewhere): the peak counter is reset first through
/// `/proc/self/clear_refs`.
pub(crate) fn measure<T>(f: impl FnOnce() -> T) -> (T, std::time::Duration, u64) {
    let status = |key: &str| -> u64 {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with(key))
                    .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
            })
            .unwrap_or(0)
    };
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    let before = status("VmRSS:");
    let start = std::time::Instant::now();
    let out = f();
    let time = start.elapsed();
    let peak = status("VmHWM:").saturating_sub(before) / 1024;
    (out, time, peak)
}
