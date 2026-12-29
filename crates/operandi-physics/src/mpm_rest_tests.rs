//! Rest layers on material points: a sand column that slumps re-anchors
//! the layers where it flows and keeps the blend from emptying, a body
//! that only falls keeps its rest positions, rest runs resume exactly
//! from the cache file, and format 1 material point chunks still read.

use std::sync::atomic::AtomicBool;

use crate::mpm_tests::{block, column, points, run, scene, slab};
use crate::opsim::{MPMS_FORMAT_NO_REST, mpm_frames};
use crate::opsim_tests::scratch;
use crate::*;

fn layers() -> RestLayers {
    RestLayers {
        layers: 3,
        max_distortion: 0.3,
    }
}

#[test]
fn a_slumping_sand_column_re_anchors_where_it_flows() {
    let mut desc = slab(MpmMaterial::sand(), column());
    desc.rest = Some(layers());
    let sim = run(scene(desc, 12), 12);
    let first = points(&sim, 1);
    let end = points(&sim, 12);
    assert!(end.is_consistent());
    assert_eq!(first.rest_layers(), 3, "the start frame has its layers");
    assert_eq!(end.rest_layers(), 3);
    let s = layers();
    let mut anchored = 0;
    for i in 0..end.ids.len() {
        let span = 3 * i..3 * i + 3;
        let d = &end.rest_distortion[span.clone()];
        let total: f32 = d.iter().map(|&x| rest_weight(x, &s)).sum();
        assert!(total > 0.5, "point {i}: {d:?}");
        if end.rest[span.clone()] != first.rest[span] {
            anchored += 1;
        }
    }
    assert!(anchored > 0, "the slump re-anchored layers");
}

#[test]
fn a_falling_block_keeps_its_rest_positions() {
    let mut desc = slab(
        MpmMaterial::snow(),
        block([-0.2, 0.8, -0.05], [0.0, 1.0, 0.05]),
    );
    desc.rest = Some(layers());
    // A third of a second: still in the air, not yet landed.
    let sim = run(scene(desc, 8), 8);
    let first = points(&sim, 1);
    let end = points(&sim, 8);
    assert_eq!(end.rest, first.rest, "falling is no distortion");
    assert!(end.positions[0][1] < first.positions[0][1] - 0.1, "it fell");
}

#[test]
fn rest_runs_resume_exactly_from_the_cache_file() {
    let mut desc = slab(MpmMaterial::sand(), column());
    desc.rest = Some(layers());
    let setup = scene(desc, 10);
    let straight = run(setup.clone(), 10);
    let path = scratch("mpm-rest-resume").join("m.opsim");
    run(setup.clone(), 5).save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [5, 10] {
        assert_eq!(points(&loaded, f), points(&straight, f), "frame {f}");
    }
}

#[test]
fn format_1_material_point_chunks_still_read() {
    let frame = MpmFrame {
        mpm: MpmId(4),
        ids: vec![0],
        positions: vec![[1.0, 2.0, 3.0]],
        velocities: vec![[0.5; 3]],
        affine: vec![[0.25; 9]],
        deformation: Vec::new(),
        plastic: vec![1.0],
        rest: Vec::new(),
        rest_distortion: Vec::new(),
        values: Default::default(),
    };
    let old = (
        frame.mpm,
        frame.ids.clone(),
        frame.positions.clone(),
        frame.velocities.clone(),
        frame.affine.clone(),
        frame.deformation.clone(),
        frame.plastic.clone(),
    );
    let body = postcard::to_stdvec(&vec![(7i32, vec![old])]).unwrap();
    let read = mpm_frames(MPMS_FORMAT_NO_REST, &body).unwrap().unwrap();
    assert_eq!(read, vec![(7, vec![frame])]);
}
