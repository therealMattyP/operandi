//! `MeshCarry` step 1: `Mesh::remove_faces` and
//! `Mesh::permute_faces` now run on the shared helper. The functions as
//! they were before (main 119135084) are kept here word for word as the
//! reference, and random meshes with every kind of extra data, filled
//! fully, partly or with lists of the wrong length, must come out equal.
use super::{FaceMap, carry_faces};
use crate::{Face, Mesh, MeshAttributes, MeshCrease, NormalRow, TypedMap};
use glam::{DVec2, DVec3, DVec4};
use std::collections::{BTreeMap, BTreeSet};

/// Random meshes each check runs on.
const ROUNDS: u64 = 300;

/// A small repeatable random source (an LCG; the constants are Knuth's
/// MMIX ones), so a failure names a round that fails again.
struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
    fn unit(&mut self) -> f64 {
        self.below(1000) as f64 / 1000.
    }
}

/// One list entry per polygon, or sometimes a list of another length (not
/// valid, but neither function checks, so both must agree on it).
fn rows<T>(r: &mut Random, sizes: &[usize], mut cell: impl FnMut(&mut Random) -> T) -> Vec<Vec<T>> {
    let mut out: Vec<Vec<T>> = sizes
        .iter()
        .map(|&n| (0..n).map(|_| cell(r)).collect())
        .collect();
    if r.chance(10) {
        if r.chance(50) {
            out.push(vec![cell(r)]);
        } else {
            out.pop();
        }
    }
    out
}

fn names(r: &mut Random) -> Vec<String> {
    (0..r.below(3)).map(|i| format!("map {i}")).collect()
}

/// A polygon number, now and then one past the list.
fn face_ref(r: &mut Random, faces: usize) -> u32 {
    r.below(faces + 2) as u32
}

fn random_mesh(r: &mut Random) -> Mesh {
    let faces = 1 + r.below(9);
    let points = 3 + r.below(12);
    let sizes: Vec<usize> = (0..faces).map(|_| 3 + r.below(3)).collect();
    let mut mesh = Mesh {
        vertices: (0..points)
            .map(|_| DVec3::new(r.unit(), r.unit(), r.unit()))
            .collect(),
        ..Default::default()
    };
    *mesh.faces = sizes
        .iter()
        .enumerate()
        .map(|(i, &n)| Face {
            vertices: (0..n).map(|_| r.below(points) as u32).collect(),
            uv: r
                .chance(30)
                .then(|| (0..n).map(|_| DVec2::new(r.unit(), r.unit())).collect()),
            material: format!("material {}", r.below(3)).into(),
            smooth: r.chance(50),
            part: r.chance(40).then(|| format!("part {i}").into()),
            material_label: r.chance(20).then(|| "label".into()),
        })
        .collect();
    for name in names(r) {
        let map = rows(r, &sizes, |r| {
            r.chance(70).then(|| DVec2::new(r.unit(), r.unit()))
        });
        mesh.uv_maps.insert(name, map);
    }
    *mesh.attributes = random_attributes(r, &sizes, points);
    mesh
}

fn random_attributes(r: &mut Random, sizes: &[usize], points: usize) -> MeshAttributes {
    let faces = sizes.len();
    let mut a = MeshAttributes::default();
    let face_set = |r: &mut Random| -> BTreeSet<u32> {
        (0..r.below(faces + 1))
            .map(|_| face_ref(r, faces))
            .collect()
    };
    for name in names(r) {
        a.typed_maps.insert(
            name.clone(),
            TypedMap {
                kind: "weight".into(),
                dimension: 1,
                zero_default: r.chance(50),
                points: (0..r.below(points))
                    .map(|_| (r.below(points) as u32, vec![r.unit()]))
                    .collect(),
                corners: rows(r, sizes, |r| r.chance(60).then(|| vec![r.unit()])),
            },
        );
        a.vertex_sets.insert(
            name.clone(),
            (0..r.below(points))
                .map(|_| r.below(points) as u32)
                .collect(),
        );
        a.polygon_sets.insert(name.clone(), face_set(r));
        a.edge_sets.insert(
            name.clone(),
            (0..r.below(4))
                .map(|_| (r.below(points) as u32, r.below(points) as u32))
                .collect(),
        );
        a.corner_weights.insert(
            name.clone(),
            rows(r, sizes, |r| r.chance(60).then(|| r.unit())),
        );
        a.corner_colors.insert(
            name.clone(),
            rows(r, sizes, |r| r.chance(60).then(|| DVec4::splat(r.unit()))),
        );
        a.uv_records.insert(
            name.clone(),
            rows(r, sizes, |r| r.chance(60).then(|| r.below(50) as u32)),
        );
        a.corner_normals.insert(
            name.clone(),
            rows(r, sizes, |r| r.chance(60).then(|| DVec3::splat(r.unit())))
                .into_iter()
                .map(NormalRow::from)
                .collect(),
        );
        a.normal_map_order.push(name.clone());
        // Sometimes an entry whose every use is on one polygon, so removing
        // that polygon empties it.
        let only = face_ref(r, faces);
        a.extrude_edge_uses.insert(
            name.clone(),
            (0..r.below(4))
                .map(|_| {
                    let f = if r.chance(40) {
                        only
                    } else {
                        face_ref(r, faces)
                    };
                    [f, r.below(points) as u32, r.below(points) as u32]
                })
                .collect(),
        );
        let weights: BTreeMap<u32, f64> = (0..r.below(points))
            .map(|_| (r.below(points) as u32, r.unit()))
            .collect();
        a.point_weights.insert(name.clone(), weights);
        a.relative_morphs.insert(
            name.clone(),
            (0..r.below(points))
                .map(|_| (r.below(points) as u32, DVec3::splat(r.unit())))
                .collect(),
        );
        a.point_colors.insert(
            name.clone(),
            (0..r.below(points))
                .map(|_| (r.below(points) as u32, DVec4::splat(r.unit())))
                .collect(),
        );
        a.point_uvs.insert(
            name,
            (0..r.below(points))
                .map(|_| (r.below(points) as u32, DVec2::splat(r.unit())))
                .collect(),
        );
    }
    // Per-polygon lists are either absent, complete, or (rarely) of
    // another length.
    if r.chance(50) {
        let extra = if r.chance(15) { 1 } else { 0 };
        a.smoothing_labels = (0..faces + extra)
            .map(|i| r.chance(50).then(|| format!("group {i}")))
            .collect();
    }
    if r.chance(50) {
        let short = if r.chance(15) && faces > 1 { 1 } else { 0 };
        a.representations = (0..faces - short)
            .map(|_| {
                if r.chance(50) {
                    crate::PolygonRepresentation::Subdivs
                } else {
                    crate::PolygonRepresentation::Face
                }
            })
            .collect();
    }
    a.creases = (0..r.below(3))
        .map(|_| MeshCrease {
            a: r.below(points) as u32,
            b: r.below(points) as u32,
            weight: r.unit(),
        })
        .collect();
    a.degenerate_faces = face_set(r);
    a.current_uv_map = r.chance(30).then(|| "map 0".to_string());
    a
}

fn random_removal(r: &mut Random, faces: usize) -> BTreeSet<usize> {
    let percent = [0, 20, 50, 100][r.below(4)];
    (0..faces).filter(|_| r.chance(percent)).collect()
}

fn random_permutation(r: &mut Random, faces: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..faces).collect();
    for i in (1..faces).rev() {
        order.swap(i, r.below(i + 1));
    }
    order
}

#[test]
fn remove_faces_matches_the_old_code() {
    for round in 0..ROUNDS {
        let mut r = Random(round);
        let mesh = random_mesh(&mut r);
        let remove = random_removal(&mut r, mesh.faces.len());
        let (mut old, mut new) = (mesh.clone(), mesh);
        assert_eq!(
            old_remove_faces(&mut old, &remove),
            new.remove_faces(&remove),
            "round {round}"
        );
        assert_eq!(old, new, "round {round}, removing {remove:?}");
    }
}

#[test]
fn permute_faces_matches_the_old_code() {
    for round in 0..ROUNDS {
        let mut r = Random(round ^ 0x5eed);
        let mesh = random_mesh(&mut r);
        let order = random_permutation(&mut r, mesh.faces.len());
        let (mut old, mut new) = (mesh.clone(), mesh);
        assert_eq!(
            old_permute_faces(&mut old, &order),
            new.permute_faces(&order),
            "round {round}"
        );
        assert_eq!(old, new, "round {round}, order {order:?}");
    }
}

#[test]
fn a_copy_matches_carrying_in_place() {
    for round in 0..ROUNDS {
        let mut r = Random(round ^ 0xc0b1);
        let mesh = random_mesh(&mut r);
        let n = mesh.faces.len();
        let map = if r.chance(50) {
            FaceMap::removal(n, &random_removal(&mut r, n)).unwrap()
        } else {
            FaceMap::permutation(n, &random_permutation(&mut r, n)).unwrap()
        };
        let mut in_place = mesh.clone();
        carry_faces(&mut in_place, &map);
        assert_eq!(super::carried_faces(&mesh, &map), in_place, "round {round}");
    }
}

#[test]
fn refusals_match_and_leave_the_mesh_alone() {
    let mut r = Random(7);
    let mesh = random_mesh(&mut r);
    let n = mesh.faces.len();
    let mut bad_order: Vec<usize> = (0..n).collect();
    bad_order[0] = n;
    let (mut old, mut new) = (mesh.clone(), mesh.clone());
    let refused = new.permute_faces(&bad_order);
    assert!(refused.is_err());
    assert_eq!(old_permute_faces(&mut old, &bad_order), refused);
    assert_eq!(new, mesh);
    let past = BTreeSet::from([n]);
    let refused = new.remove_faces(&past);
    assert!(refused.is_err());
    assert_eq!(old_remove_faces(&mut old, &past), refused);
    assert_eq!(new, mesh);
}

#[test]
fn a_plain_mesh_carries_nothing_extra() {
    let mut mesh = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z],
        ..Default::default()
    };
    *mesh.faces = [[0, 1, 2], [0, 2, 3], [0, 3, 1]]
        .iter()
        .map(|f| Face {
            vertices: f.to_vec(),
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        })
        .collect();
    let map = FaceMap::removal(3, &BTreeSet::from([1])).unwrap();
    carry_faces(&mut mesh, &map);
    assert_eq!(mesh.faces.len(), 2);
    assert_eq!(mesh.faces[1].vertices, [0, 3, 1]);
    assert_eq!(*mesh.attributes, MeshAttributes::default());
    assert!(mesh.uv_maps.is_empty());
}

/// Polygons in the speed probe's mesh.
const PROBE_FACES: usize = 1_000_000;

/// Old against new timing on a million quads with one UV map and one
/// normal map. Opt-in:
/// `cargo test --release --locked --workspace -- mesh_carry::old_vs_new::speed_probe --ignored --nocapture`
#[test]
#[ignore = "timing probe"]
fn speed_probe() {
    let mut mesh = Mesh {
        vertices: vec![DVec3::ZERO; 4],
        ..Default::default()
    };
    *mesh.faces = (0..PROBE_FACES)
        .map(|_| Face {
            vertices: vec![0, 1, 2, 3],
            uv: None,
            material: "Default".into(),
            smooth: true,
            part: None,
            material_label: None,
        })
        .collect();
    mesh.uv_maps
        .insert("UV".into(), vec![vec![Some(DVec2::ZERO); 4]; PROBE_FACES]);
    mesh.attributes.corner_normals.insert(
        "Normals".into(),
        vec![NormalRow::filled(4, DVec3::Z); PROBE_FACES],
    );
    let cases = [
        ("one polygon", BTreeSet::from([PROBE_FACES / 2])),
        ("every other polygon", (0..PROBE_FACES).step_by(2).collect()),
    ];
    for (name, remove) in cases {
        let (mut old, mut new) = (mesh.clone(), mesh.clone());
        let start = std::time::Instant::now();
        old_remove_faces(&mut old, &remove).unwrap();
        let old_time = start.elapsed();
        let start = std::time::Instant::now();
        new.remove_faces(&remove).unwrap();
        let new_time = start.elapsed();
        assert_eq!(old, new);
        println!("remove {name}: old {old_time:?}, new {new_time:?}");
    }
}

// The two functions as they were before this change, for comparison only.

/// Remove the faces in `remove`, keeping the others in order with every
/// per-face record; face references to removed faces are dropped.
fn old_remove_faces(mesh: &mut Mesh, remove: &BTreeSet<usize>) -> Result<(), String> {
    if remove.is_empty() {
        return Ok(());
    }
    let n = mesh.faces.len();
    if remove.iter().any(|&f| f >= n) {
        return Err("Invalid face removal".into());
    }
    // Move the removed faces to the end, then truncate.
    let kept = n - remove.len();
    let mut next_kept = 0;
    let mut next_removed = kept;
    let new_of_old: Vec<usize> = (0..n)
        .map(|f| {
            let slot = if remove.contains(&f) {
                &mut next_removed
            } else {
                &mut next_kept
            };
            *slot += 1;
            *slot - 1
        })
        .collect();
    old_permute_faces(mesh, &new_of_old)?;
    mesh.faces.truncate(kept);
    for corners in mesh.uv_maps.values_mut() {
        corners.truncate(kept);
    }
    let a = &mut mesh.attributes;
    for m in a.typed_maps.values_mut() {
        m.corners.truncate(kept);
    }
    for set in a.polygon_sets.values_mut() {
        set.retain(|&f| (f as usize) < kept);
    }
    for m in a.corner_weights.values_mut() {
        m.truncate(kept);
    }
    for m in a.corner_colors.values_mut() {
        m.truncate(kept);
    }
    for m in a.corner_normals.values_mut() {
        m.truncate(kept);
    }
    for m in a.uv_records.values_mut() {
        m.truncate(kept);
    }
    for uses in a.extrude_edge_uses.values_mut() {
        uses.retain(|u| (u[0] as usize) < kept);
    }
    a.extrude_edge_uses.retain(|_, uses| !uses.is_empty());
    if a.smoothing_labels.len() == n {
        a.smoothing_labels.truncate(kept);
    }
    if a.representations.len() == n {
        a.representations.truncate(kept);
    }
    a.degenerate_faces.retain(|&f| (f as usize) < kept);
    Ok(())
}
/// Move face `old` to index `new_of_old[old]`, carrying every per-face
/// and per-corner record and every face reference with it.
/// `new_of_old` must be a permutation of `0..faces.len()`.
fn old_permute_faces(mesh: &mut Mesh, new_of_old: &[usize]) -> Result<(), String> {
    let n = mesh.faces.len();
    let mut check = vec![false; n];
    if new_of_old.len() != n
        || new_of_old
            .iter()
            .any(|&j| j >= n || std::mem::replace(&mut check[j], true))
    {
        return Err("Invalid face permutation".into());
    }
    fn apply<T>(items: &mut Vec<T>, new_of_old: &[usize]) {
        if items.len() != new_of_old.len() {
            return;
        }
        let mut slots: Vec<Option<T>> = (0..items.len()).map(|_| None).collect();
        for (old, item) in items.drain(..).enumerate() {
            slots[new_of_old[old]] = Some(item);
        }
        items.extend(slots.into_iter().flatten());
    }
    let map = |f: u32| new_of_old.get(f as usize).map_or(f, |&j| j as u32);
    apply(&mut mesh.faces, new_of_old);
    for corners in mesh.uv_maps.values_mut() {
        apply(corners, new_of_old);
    }
    let a = &mut mesh.attributes;
    for m in a.typed_maps.values_mut() {
        apply(&mut m.corners, new_of_old);
    }
    for set in a.polygon_sets.values_mut() {
        *set = set.iter().map(|&f| map(f)).collect();
    }
    for m in a.corner_weights.values_mut() {
        apply(m, new_of_old);
    }
    for m in a.corner_colors.values_mut() {
        apply(m, new_of_old);
    }
    for m in a.corner_normals.values_mut() {
        apply(m, new_of_old);
    }
    for m in a.uv_records.values_mut() {
        apply(m, new_of_old);
    }
    for uses in a.extrude_edge_uses.values_mut() {
        for u in uses.iter_mut() {
            u[0] = map(u[0]);
        }
    }
    apply(&mut a.smoothing_labels, new_of_old);
    apply(&mut a.representations, new_of_old);
    a.degenerate_faces = a.degenerate_faces.iter().map(|&f| map(f)).collect();
    Ok(())
}
