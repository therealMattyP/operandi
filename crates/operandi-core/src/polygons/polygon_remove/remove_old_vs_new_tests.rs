//! MeshCarry step 3: Polygon Remove's `remove_faces` now runs on the
//! shared helper (`mesh_carry::carried_faces`) plus its own two rules (the
//! exceptional-edge ledger keeps only still-exceptional entries; creases
//! stay only on surviving edges). The function as it was before (main
//! 43dbd98a) is kept below word for word, renamed `old_remove_faces` with
//! its helper, and random meshes must come out equal, refusals included.
use super::FaceRemoval;
use crate::geometry::mesh_carry::test_meshes::{
    PROBE_FACES, Random, damage, measure, probe_mesh, valid_mesh,
};
use crate::{Mesh, Result};
use std::collections::BTreeSet;

/// Random meshes each check runs on.
const ROUNDS: u64 = 300;

/// Runs of each version in the speed probe.
const PASSES: usize = 4;

/// Polygons to remove, in a random order: none, some or all, now and
/// then with a repeat or a number past the end.
fn random_targets(r: &mut Random, mesh: &Mesh) -> Vec<u32> {
    let percent = [0, 20, 50, 100][r.below(4)];
    let n = mesh.faces.len() as u32;
    let mut targets: Vec<u32> = (0..n).filter(|_| r.chance(percent)).collect();
    if targets.len() > 1 && r.chance(30) {
        targets.reverse();
    }
    if r.chance(5) && !targets.is_empty() {
        targets.push(targets[0]);
    }
    if r.chance(5) {
        targets.push(n + r.below(3) as u32);
    }
    targets
}

#[test]
fn remove_faces_matches_the_old_code() {
    let mut removed = 0;
    for round in 0..ROUNDS {
        let mut r = Random(round ^ 0x4e40);
        let mut mesh = valid_mesh(&mut r);
        if r.chance(15) {
            damage(&mut r, &mut mesh);
        }
        // Lines are refused as targets, so leave them out most of the time.
        let mut targets = random_targets(&mut r, &mesh);
        if r.chance(80) {
            targets.retain(|&f| (f as usize) >= mesh.faces.len() || !mesh.is_polyline(f as usize));
        }
        let old = old_remove_faces(&mesh, &targets);
        let new = super::remove_faces(&mesh, &targets);
        removed += usize::from(matches!(old, Ok(ref o) if o.survivors.len() < mesh.faces.len()));
        assert_eq!(old, new, "round {round}, removing {targets:?}");
    }
    // Most rounds must reach the removal to test anything.
    assert!(
        removed > ROUNDS as usize / 2,
        "only {removed} rounds removed polygons"
    );
}

/// Old against new time and peak memory on a million quads with a UV map
/// (record ids on) and a normal map. Opt-in:
/// `cargo test --release --locked --workspace -- remove_old_vs_new_tests::speed_probe --ignored --nocapture`
#[test]
#[ignore = "timing probe"]
fn speed_probe() {
    let mesh = probe_mesh();
    mesh.validate().unwrap();
    let cases = [
        ("one polygon", vec![PROBE_FACES as u32 / 2]),
        (
            "every other polygon",
            (0..PROBE_FACES as u32).step_by(2).collect(),
        ),
    ];
    for (name, targets) in cases {
        // Each version several times, alternating: the first run warms the
        // allocator.
        for pass in 0..PASSES {
            // Who goes first alternates too: the second runs with the
            // first one's result alive.
            let old = || measure(|| old_remove_faces(&mesh, &targets));
            let new = || measure(|| super::remove_faces(&mesh, &targets));
            let ((old, old_time, old_peak), (new, new_time, new_peak)) = if pass % 2 == 0 {
                let o = old();
                (o, new())
            } else {
                let n = new();
                (old(), n)
            };
            assert_eq!(old, new);
            println!(
                "remove {name} (pass {pass}): old {old_time:?} +{old_peak} MB, new {new_time:?} +{new_peak} MB"
            );
        }
    }
}

// The function as it was before this change, for comparison only.

fn old_remove_faces(source: &Mesh, removed: &[u32]) -> Result<FaceRemoval> {
    source.validate()?;
    if removed.is_empty() {
        return Err("Select polygons before Remove".into());
    }
    let mut targets = BTreeSet::new();
    for &f in removed {
        if f as usize >= source.faces.len() {
            return Err("Selected polygon no longer exists".into());
        }
        if !targets.insert(f) {
            return Err("Duplicate polygon in Remove selection".into());
        }
        if source.is_polyline(f as usize) {
            return Err("Remove supports surface polygons only".into());
        }
    }
    let survivors: Vec<usize> = (0..source.faces.len())
        .filter(|&f| !targets.contains(&(f as u32)))
        .collect();
    // Source face index -> output face index, None for deleted slots.
    let mut remap = vec![None; source.faces.len()];
    for (out, &src) in survivors.iter().enumerate() {
        remap[src] = Some(out as u32);
    }
    let remap_face = |f: &u32| remap[*f as usize];

    let mut out = Mesh {
        vertices: source.vertices.clone(),
        faces: survivors.iter().map(|&f| source.faces[f].clone()).collect(),
        uv_maps: source
            .uv_maps
            .iter()
            .map(|(name, faces)| (name.clone(), keep(faces, &survivors)))
            .collect(),
        attributes: source.attributes.clone(),
    };
    let at = &mut out.attributes;
    // Point-indexed payload (positions, point maps/UVs/weights/colors/morphs,
    // vertex sets, typed point records) is unchanged: no vertex is removed.
    for map in at.typed_maps.values_mut() {
        if !map.corners.is_empty() {
            map.corners = keep(&map.corners, &survivors);
        }
    }
    for set in at.polygon_sets.values_mut() {
        *set = set.iter().filter_map(remap_face).collect();
    }
    for map in at.corner_weights.values_mut() {
        *map = keep(map, &survivors);
    }
    for map in at.corner_colors.values_mut() {
        *map = keep(map, &survivors);
    }
    for map in at.corner_normals.values_mut() {
        *map = keep(map, &survivors);
    }
    for records in at.uv_records.values_mut() {
        *records = keep(records, &survivors);
    }
    if !at.smoothing_labels.is_empty() {
        at.smoothing_labels = keep(&at.smoothing_labels, &survivors);
    }
    if !at.representations.is_empty() {
        at.representations = keep(&at.representations, &survivors);
    }
    at.degenerate_faces = at.degenerate_faces.iter().filter_map(remap_face).collect();
    // Exact exceptional-incidence ledger: drop deleted uses, renumber the
    // survivors through the same map, and keep an entry only while its
    // remaining uses are still exceptional under `Mesh::validate`'s rule.
    at.extrude_edge_uses = std::mem::take(&mut at.extrude_edge_uses)
        .into_iter()
        .filter_map(|(edge, uses)| {
            let uses: Vec<[u32; 3]> = uses
                .iter()
                .filter_map(|&[f, a, b]| remap[f as usize].map(|f| [f, a, b]))
                .collect();
            (uses.len() > 2 || (uses.len() == 2 && uses[0][1..] == uses[1][1..]))
                .then_some((edge, uses))
        })
        .collect();
    // A crease belongs to an edge; keep it only while a surviving face still
    // bounds that edge. Surviving creases keep their order and weight.
    let edges: BTreeSet<(u32, u32)> = out.edges().into_iter().collect();
    out.attributes
        .creases
        .retain(|c| edges.contains(&(c.a, c.b)));
    out.validate()?;
    Ok(FaceRemoval {
        mesh: out,
        survivors,
    })
}
fn keep<T: Clone>(values: &[T], survivors: &[usize]) -> Vec<T> {
    survivors.iter().map(|&f| values[f].clone()).collect()
}
