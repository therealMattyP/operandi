//! MeshCarry step 3: `subset` (Cut, Copy, Duplicate, curve and meshop
//! copies) now runs on the shared helper (`geometry/mesh_carry/subset.rs`,
//! partial polygons `WholeOnly`), after its split (PR #1165). The function
//! as it was before both (main 43dbd98a) is kept below word for word,
//! renamed `old_subset` with its two helpers, and random meshes must come
//! out equal: whole and partial polygons, extra points (some past the
//! end), damaged data, and panics.
use super::KeptFace;
use crate::geometry::mesh_carry::test_meshes::{
    PROBE_FACES, Random, damage, measure, probe_mesh, valid_mesh,
};
use crate::{Face, Mesh, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Random meshes each check runs on.
const ROUNDS: u64 = 300;

/// Runs of each version in the speed probe.
const PASSES: usize = 4;

/// Some polygons of `mesh`, in a random order, now and then with fewer
/// corners (kept in order), and now and then one past the end.
fn random_kept(r: &mut Random, mesh: &Mesh) -> Vec<KeptFace> {
    let percent = [0, 30, 70, 100][r.below(4)];
    let mut kept: Vec<KeptFace> = (0..mesh.faces.len())
        .filter_map(|f| {
            if !r.chance(percent) {
                return None;
            }
            let n = mesh.faces[f].vertices.len();
            let corners = if r.chance(25) {
                (0..n).filter(|_| r.chance(75)).collect()
            } else {
                (0..n).collect()
            };
            Some(KeptFace { source: f, corners })
        })
        .collect();
    if kept.len() > 1 && r.chance(20) {
        kept.swap(0, 1);
    }
    if r.chance(3) {
        kept.push(KeptFace {
            source: mesh.faces.len(),
            corners: vec![0],
        });
    }
    kept
}

/// Some points of `mesh`, now and then one past the end.
fn random_extra(r: &mut Random, mesh: &Mesh) -> BTreeSet<u32> {
    let mut extra: BTreeSet<u32> = (0..mesh.vertices.len() as u32)
        .filter(|_| r.chance(15))
        .collect();
    if r.chance(10) {
        extra.insert(mesh.vertices.len() as u32 + 1);
    }
    extra
}

/// A result, or `None` when the call panicked.
type Outcome = Option<Result<(Mesh, Vec<Option<u32>>)>>;

fn outcome(f: impl FnOnce() -> Result<(Mesh, Vec<Option<u32>>)>) -> Outcome {
    catch_unwind(AssertUnwindSafe(f)).ok()
}

#[test]
fn subset_matches_the_old_code() {
    let mut reached = 0;
    for round in 0..ROUNDS {
        let mut r = Random(round ^ 0xc11b);
        let mut mesh = valid_mesh(&mut r);
        if r.chance(15) {
            damage(&mut r, &mut mesh);
        }
        let kept = random_kept(&mut r, &mesh);
        let extra = random_extra(&mut r, &mesh);
        let old = outcome(|| old_subset(&mesh, &kept, &extra));
        let new = outcome(|| super::subset(&mesh, &kept, &extra));
        reached += usize::from(matches!(old, Some(Ok(_))));
        // The one change on purpose: a copy keeps its source's bad edges
        // instead of failing its check over them (#3109).
        let had_bad_edges = !mesh.attributes.extrude_edge_uses.is_empty();
        if had_bad_edges && matches!(old, Some(Err(_))) && matches!(new, Some(Ok(_))) {
            continue;
        }
        assert_eq!(old, new, "round {round}");
    }
    // Most rounds must get past validation to test anything.
    assert!(
        reached > ROUNDS as usize / 2,
        "only {reached} rounds succeeded"
    );
}

/// Old against new time and peak memory on a million quads with a UV map
/// (record ids on) and a normal map. Opt-in:
/// `cargo test --release --locked --workspace -- subset_old_vs_new_tests::speed_probe --ignored --nocapture`
#[test]
#[ignore = "timing probe"]
fn speed_probe() {
    let mesh = probe_mesh();
    let whole = |f: usize| KeptFace {
        source: f,
        corners: (0..4).collect(),
    };
    let cases: [(&str, Vec<KeptFace>); 3] = [
        ("one polygon", vec![whole(PROBE_FACES / 2)]),
        (
            "every other polygon",
            (0..PROBE_FACES).step_by(2).map(whole).collect(),
        ),
        ("every polygon", (0..PROBE_FACES).map(whole).collect()),
    ];
    let none = BTreeSet::new();
    for (name, kept) in cases {
        // Each version several times, alternating: the first run warms the
        // allocator.
        for pass in 0..PASSES {
            // Who goes first alternates too: the second runs with the
            // first one's result alive.
            let old = || measure(|| old_subset(&mesh, &kept, &none));
            let new = || measure(|| super::subset(&mesh, &kept, &none));
            let ((old, old_time, old_peak), (new, new_time, new_peak)) = if pass % 2 == 0 {
                let o = old();
                (o, new())
            } else {
                let n = new();
                (old(), n)
            };
            assert_eq!(old, new);
            println!(
                "copy {name} (pass {pass}): old {old_time:?} +{old_peak} MB, new {new_time:?} +{new_peak} MB"
            );
        }
    }
}

// The function as it was before this change, for comparison only.

/// Per-corner rows of a [`old_subset`]: each kept polygon's kept corners.
fn corners<R: crate::CornerRow>(rows: &[R], faces: &[KeptFace]) -> Vec<R> {
    faces
        .iter()
        .map(|f| {
            let row = &rows[f.source];
            f.corners.iter().map(|&c| row[c].clone()).collect()
        })
        .collect()
}

/// Per-point records of a [`old_subset`], under each kept point's new index.
fn points<T: Clone>(
    m: &BTreeMap<String, BTreeMap<u32, T>>,
    id: &impl Fn(u32) -> Option<u32>,
) -> BTreeMap<String, BTreeMap<u32, T>> {
    m.iter()
        .map(|(k, map)| {
            (
                k.clone(),
                map.iter()
                    .filter_map(|(v, x)| id(*v).map(|i| (i, x.clone())))
                    .collect(),
            )
        })
        .collect()
}

/// A new mesh made of some of `source`'s polygons (or fewer of their
/// corners) and the points they use, plus `extra_points`. Per-polygon,
/// per-corner and per-point data follow their element; data of dropped
/// elements goes. Returns the mesh and each source point's new index.
fn old_subset(
    source: &Mesh,
    faces: &[KeptFace],
    extra_points: &BTreeSet<u32>,
) -> Result<(Mesh, Vec<Option<u32>>)> {
    let mut keep = vec![false; source.vertices.len()];
    for f in faces {
        for &c in &f.corners {
            keep[source.faces[f.source].vertices[c] as usize] = true;
        }
    }
    for &v in extra_points {
        if let Some(k) = keep.get_mut(v as usize) {
            *k = true;
        }
    }
    let mut point = vec![None; source.vertices.len()];
    let mut out = Mesh::default();
    for (v, _) in keep.iter().enumerate().filter(|(_, k)| **k) {
        point[v] = Some(out.vertices.len() as u32);
        out.vertices.push(source.vertices[v]);
    }
    let id = |v: u32| point.get(v as usize).copied().flatten();
    // Source polygon -> new polygon, only when all its corners stayed (so
    // whole-polygon records like sets stay meaningful).
    let mut whole: BTreeMap<usize, u32> = BTreeMap::new();
    for (i, f) in faces.iter().enumerate() {
        let src = &source.faces[f.source];
        out.faces.push(Face {
            vertices: f
                .corners
                .iter()
                .map(|&c| id(src.vertices[c]).expect("kept"))
                .collect(),
            uv: src
                .uv
                .as_ref()
                .map(|uv| f.corners.iter().map(|&c| uv[c]).collect()),
            ..src.clone()
        });
        if f.corners.len() == src.vertices.len() {
            whole.insert(f.source, i as u32);
        }
    }
    out.uv_maps = source
        .uv_maps
        .iter()
        .map(|(k, rows)| (k.clone(), corners(rows, faces)))
        .collect();
    // Polyline spans aren't surface edges; filtering on all spans is fine.
    let edges: BTreeSet<(u32, u32)> = (0..out.faces.len())
        .flat_map(|f| out.element_spans(f).collect::<Vec<_>>())
        .map(|(a, b)| (a.min(b), a.max(b)))
        .collect();
    let (a, at) = (&source.attributes, &mut out.attributes);
    at.typed_maps = a
        .typed_maps
        .iter()
        .map(|(k, m)| {
            let mut m = m.clone();
            m.points = m
                .points
                .iter()
                .filter_map(|(v, x)| id(*v).map(|i| (i, x.clone())))
                .collect();
            if !m.corners.is_empty() {
                m.corners = corners(&m.corners, faces);
            }
            (k.clone(), m)
        })
        .collect();
    at.vertex_sets = a
        .vertex_sets
        .iter()
        .map(|(k, s)| (k.clone(), s.iter().filter_map(|&v| id(v)).collect()))
        .collect();
    at.polygon_sets = a
        .polygon_sets
        .iter()
        .map(|(k, s)| {
            (
                k.clone(),
                s.iter()
                    .filter_map(|f| whole.get(&(*f as usize)).copied())
                    .collect(),
            )
        })
        .collect();
    at.set_groups = a.set_groups.clone();
    at.point_uvs = points(&a.point_uvs, &id);
    at.point_weights = points(&a.point_weights, &id);
    at.point_colors = points(&a.point_colors, &id);
    at.relative_morphs = points(&a.relative_morphs, &id);
    at.corner_weights = a
        .corner_weights
        .iter()
        .map(|(k, rows)| (k.clone(), corners(rows, faces)))
        .collect();
    at.corner_colors = a
        .corner_colors
        .iter()
        .map(|(k, rows)| (k.clone(), corners(rows, faces)))
        .collect();
    at.corner_normals = a
        .corner_normals
        .iter()
        .map(|(k, rows)| (k.clone(), corners(rows, faces)))
        .collect();
    at.uv_records = a
        .uv_records
        .iter()
        .map(|(k, rows)| (k.clone(), corners(rows, faces)))
        .collect();
    at.normal_map_order = a.normal_map_order.clone();
    if !a.representations.is_empty() {
        at.representations = faces.iter().map(|f| a.representations[f.source]).collect();
    }
    if !a.smoothing_labels.is_empty() {
        at.smoothing_labels = faces
            .iter()
            .map(|f| a.smoothing_labels[f.source].clone())
            .collect();
    }
    at.degenerate_faces = a
        .degenerate_faces
        .iter()
        .filter_map(|f| whole.get(&(*f as usize)).copied())
        .collect();
    at.creases = a
        .creases
        .iter()
        .filter_map(|c| {
            let (x, y) = (id(c.a)?, id(c.b)?);
            let (x, y) = (x.min(y), x.max(y));
            edges.contains(&(x, y)).then(|| crate::MeshCrease {
                a: x,
                b: y,
                ..c.clone()
            })
        })
        .collect();
    at.edge_sets = a
        .edge_sets
        .iter()
        .map(|(k, s)| {
            (
                k.clone(),
                s.iter()
                    .filter_map(|&(x, y)| {
                        let (x, y) = (id(x)?, id(y)?);
                        let e = (x.min(y), x.max(y));
                        edges.contains(&e).then_some(e)
                    })
                    .collect(),
            )
        })
        .collect();
    out.validate()?;
    Ok((out, point))
}
