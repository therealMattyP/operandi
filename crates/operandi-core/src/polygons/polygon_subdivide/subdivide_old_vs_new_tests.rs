//! MeshCarry step 4: Polygon Subdivide carries its data through the
//! shared helper (`mesh_carry::rebuilt`, new points as
//! `PointOrigin::Average`) instead of `rebuild` plus its own
//! `interpolate_point_data`. Both as they were before (main b6f950445) are
//! kept below word for word, renamed `old_*` (the old `rebuild` is
//! `rebuilt_old_vs_new_tests::old_rebuild`), and random meshes, selections
//! and options must come out equal, refusals included.
use super::*;
use crate::geometry::mesh_carry::rebuilt::rebuilt_old_vs_new_tests::{
    mostly_rebuildable, old_rebuild,
};
use crate::geometry::mesh_carry::test_meshes::{
    PROBE_FACES, Random, damage, measure, probe_mesh, valid_mesh,
};

/// Random meshes each check runs on.
const ROUNDS: u64 = 400;

/// Runs of each version in the speed probe.
const PASSES: usize = 4;

/// Random options: every method, both UV modes, every boundary, Fractal
/// now and then, edge weights used or ignored.
fn random_options(r: &mut Random) -> SubdivideOptions {
    SubdivideOptions {
        method: SubdivideMethod::ALL[r.below(SubdivideMethod::ALL.len())],
        fractal_percent: if r.chance(20) { r.unit() * 50. } else { 0. },
        max_angle_degrees: [10., 45., 89.5, 180.][r.below(4)],
        linear_uvs: r.chance(50),
        boundary: SubdivideBoundary::ALL[r.below(SubdivideBoundary::ALL.len())],
        background_constraint: false,
        ignore_edge_weights: r.chance(30),
    }
}

/// Polygons to subdivide: none (all), some, now and then a number past
/// the end.
fn random_selection(r: &mut Random, mesh: &Mesh) -> Vec<u32> {
    let percent = [0, 30, 70][r.below(3)];
    let n = mesh.faces.len() as u32;
    let mut selected: Vec<u32> = (0..n).filter(|_| r.chance(percent)).collect();
    if r.chance(5) {
        selected.push(n + r.below(3) as u32);
    }
    selected
}

#[test]
fn subdivide_matches_the_old_code() {
    let mut made = 0;
    for round in 0..ROUNDS {
        let mut r = Random(round ^ 0x5b0d);
        let mut mesh = valid_mesh(&mut r);
        if r.chance(10) {
            damage(&mut r, &mut mesh);
        }
        // A fin edge (now and then) makes Subdivide refuse, as do legacy
        // UVs and corner maps with values.
        mostly_rebuildable(&mut r, &mut mesh, 15);
        let selected = random_selection(&mut r, &mesh);
        let options = random_options(&mut r);
        let seed = r.next();
        let run = |f: fn(&Mesh, &[u32], &SubdivideOptions, u64) -> Result<SubdivideOutcome>| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                f(&mesh, &selected, &options, seed)
            }))
            .map_err(|_| "panicked")
        };
        let old = run(old_subdivide_polygons);
        let new = run(subdivide_polygons);
        made += usize::from(matches!(old, Ok(Ok(_))));
        assert_eq!(
            old, new,
            "round {round}, {options:?}, selected {selected:?}"
        );
    }
    // Most rounds must reach the carrying to test anything.
    assert!(made > ROUNDS as usize / 3, "only {made} rounds subdivided");
}

/// Old against new time and peak memory on a million quads with a UV map
/// (record ids on). Opt-in:
/// `cargo test --release --locked --workspace -- subdivide_old_vs_new_tests::speed_probe --ignored --nocapture`
#[test]
#[ignore = "timing probe"]
fn speed_probe() {
    let mut mesh = probe_mesh();
    // A normal map has no rule for new corners yet: Subdivide refuses it.
    mesh.attributes.corner_normals.clear();
    mesh.attributes.normal_map_order.clear();
    mesh.validate().unwrap();
    let options = SubdivideOptions::default();
    let cases = [
        ("one polygon", vec![PROBE_FACES as u32 / 2]),
        ("every polygon", Vec::new()),
    ];
    for (name, selected) in cases {
        // Each version several times, alternating: the first run warms the
        // allocator, and the second runs with the first one's result alive.
        for pass in 0..PASSES {
            let old = || measure(|| old_subdivide_polygons(&mesh, &selected, &options, 1));
            let new = || measure(|| subdivide_polygons(&mesh, &selected, &options, 1));
            let ((old, old_time, old_peak), (new, new_time, new_peak)) = if pass % 2 == 0 {
                let o = old();
                (o, new())
            } else {
                let n = new();
                (old(), n)
            };
            assert_eq!(old, new);
            println!(
                "subdivide {name} (pass {pass}): old {old_time:?} +{old_peak} MB, new {new_time:?} +{new_peak} MB"
            );
        }
    }
}

// The functions as they were before this change, for comparison only.

/// SUB-10..21: subdivide `selected` polygons of `mesh` (all when empty)
/// once with `options`. `seed` drives Fractal.
fn old_subdivide_polygons(
    mesh: &Mesh,
    selected: &[u32],
    options: &SubdivideOptions,
    seed: u64,
) -> Result<SubdivideOutcome> {
    let faces = check_subdivide(mesh, selected, options)?;
    let corners: usize = faces.iter().map(|&f| mesh.faces[f].vertices.len()).sum();
    // No fixed polygon cap (Jason, 2026-11-12): the editor checks the
    // result against free memory first (`Editor::subdivide_estimate`).
    // Point and polygon numbers must still fit the mesh's 32-bit indices.
    if subdivided_polygon_count(mesh, selected, options.method, 1) > u32::MAX as u64 / 2 {
        return Err(
            "Subdivide would make more polygons than a mesh can hold; nothing changed".into(),
        );
    }
    let patch = Patch::new(mesh, faces);
    let n_points = mesh.vertices.len();
    let normals: Vec<DVec3> = (0..mesh.faces.len()).map(|f| mesh.normal(f)).collect();
    let pass = Pass {
        mesh,
        patch: &patch,
        options,
        normals: &normals,
        max_angle: options.max_angle_degrees.to_radians(),
        catmull: matches!(
            options.method,
            SubdivideMethod::CatmullClark | SubdivideMethod::SdsSubdivide
        ),
    };
    let corner_normals = (options.method == SubdivideMethod::Smooth).then(|| pass.corner_normals());
    let centres = pass.face_centres(&corner_normals);
    let patch_index: FxHashMap<usize, usize> = patch
        .faces
        .iter()
        .enumerate()
        .map(|(i, &f)| (f, i))
        .collect();
    let sharpness = pass.sharpness();
    let edge_points = pass.edge_points(&centres, &patch_index, &sharpness, &corner_normals);
    let mut vertices = mesh.vertices.clone();
    pass.move_points(&centres, &sharpness, &mut vertices);
    let (new_points, centre_id, edge_base) =
        pass.add_new_points(&centres, &edge_points, &mut vertices)?;
    let (out_faces, new_faces, recipes) =
        pass.out_faces(corners, &patch_index, &centre_id, edge_base);
    let mut out = old_rebuild(mesh, vertices, out_faces, &[], "Subdivide")?;
    pass.split_edge_weights(edge_base, &mut out);

    // SUB-32: Linear UVs off smooths the UVs with the same Catmull-Clark
    // step (provisional); Faceted and Smooth never change the UV layout.
    if pass.catmull && !options.linear_uvs {
        smooth_uvs(mesh, &patch, &new_faces, &recipes, &mut out);
    }
    old_interpolate_point_data(&mut out, n_points, &new_points);
    pass.fractal(seed, n_points, &new_points, &mut out);
    let out = finish(out, "Subdivide")?;
    Ok(SubdivideOutcome {
        mesh: out,
        new_faces,
    })
}

/// New points take the average of their source points' point data (weights,
/// colours, morph deltas, continuous UVs, typed point maps) when every
/// source has a value, and join a point set when every source is in it.
fn old_interpolate_point_data(out: &mut Mesh, first_new: usize, new_points: &[NewPoint]) {
    fn blend<T: Copy + std::ops::Add<Output = T> + std::ops::Mul<f64, Output = T>>(
        map: &mut BTreeMap<u32, T>,
        first_new: usize,
        new_points: &[NewPoint],
    ) {
        for (k, np) in new_points.iter().enumerate() {
            let values: Option<Vec<T>> = np.sources.iter().map(|s| map.get(s).copied()).collect();
            if let Some(values) = values
                && let Some((first, rest)) = values.split_first()
            {
                let w = 1. / values.len() as f64;
                let sum = rest.iter().fold(*first * w, |acc, v| acc + *v * w);
                map.insert((first_new + k) as u32, sum);
            }
        }
    }
    let a = &mut out.attributes;
    for m in a.point_weights.values_mut() {
        blend(m, first_new, new_points);
    }
    for m in a.point_colors.values_mut() {
        blend(m, first_new, new_points);
    }
    // Changed on purpose (MRF-41, morph part 2): a missing relative value
    // counts as zero and a zero mean isn't stored. (These meshes have no
    // absolute morphs.)
    for m in a.relative_morphs.values_mut() {
        for (k, np) in new_points.iter().enumerate() {
            let sum: DVec3 = np.sources.iter().filter_map(|s| m.get(s)).sum();
            let mean = sum / np.sources.len() as f64;
            if !np.sources.is_empty() && mean != DVec3::ZERO {
                m.insert((first_new + k) as u32, mean);
            }
        }
    }
    for m in a.point_uvs.values_mut() {
        blend(m, first_new, new_points);
    }
    for map in a.typed_maps.values_mut() {
        for (k, np) in new_points.iter().enumerate() {
            let values: Option<Vec<&Vec<f64>>> =
                np.sources.iter().map(|s| map.points.get(s)).collect();
            if let Some(values) = values
                && let Some(first) = values.first()
                && values.iter().all(|v| v.len() == first.len())
            {
                let mut sum = vec![0.; first.len()];
                for v in &values {
                    for (s, x) in sum.iter_mut().zip(v.iter()) {
                        *s += x / values.len() as f64;
                    }
                }
                map.points.insert((first_new + k) as u32, sum);
            }
        }
    }
    for set in a.vertex_sets.values_mut() {
        for (k, np) in new_points.iter().enumerate() {
            if np.sources.iter().all(|s| set.contains(s)) {
                set.insert((first_new + k) as u32);
            }
        }
    }
}
