//! Material points that swell (`swell`, mpm_swell.rs): an elastic block
//! grows to the size its points ask for and holds together when it
//! swells far, shrinks below 1 without
//! collapsing, eases a new size in over a frame and records it as
//! `swollen`, also on a grid it shares; swell 1 changes nothing, a liquid
//! leaves it aside, wild values are held, the position-based solver swells
//! too, and a swelling run resumes the same.

use std::sync::atomic::AtomicBool;

use crate::mpm_tests::{block, points, run, scene, slab, spread};
use crate::opsim_tests::scratch;
use crate::values::{SWELL, SWELL_RANGE, SWOLLEN};
use crate::*;

const FRAMES: i32 = 24;

/// A 40 cm block floating free (no gravity) in the slab's domain, every
/// point asking for `swell`.
fn floating(material: MpmMaterial, swell: f32) -> SimSetup {
    let mut desc = slab(material, block([-0.2, 0.4, -0.05], [0.2, 0.8, 0.05]));
    desc.gravity_scale = 0.0;
    desc.values = vec![(SWELL.into(), swell)];
    scene(desc, FRAMES)
}

/// How wide the block is along X at `frame`, over its width at the start.
fn width(sim: &Simulation, frame: i32) -> f32 {
    let (a, b) = spread(&points(sim, 1));
    let (c, d) = spread(&points(sim, frame));
    (d - c) / (b - a)
}

/// The block's width over the second half of the run: least and most.
fn settled(sim: &Simulation) -> (f32, f32) {
    (FRAMES / 2..=FRAMES)
        .map(|f| width(sim, f))
        .fold((f32::MAX, f32::MIN), |(a, b), w| (a.min(w), b.max(w)))
}

#[test]
fn an_elastic_block_swells_to_the_size_it_asks_for() {
    let sim = run(floating(MpmMaterial::elastic(), 1.5), FRAMES);
    let (least, most) = settled(&sim);
    assert!(
        least > 1.3 && most < 1.7,
        "1.5 times as wide: {least}..{most}"
    );
    assert_eq!(points(&sim, FRAMES).ids.len(), points(&sim, 1).ids.len());
}

/// How many pieces the points make: points nearer than `reach` belong
/// to the same piece.
fn pieces(p: &MpmFrame, reach: f32) -> usize {
    let n = p.positions.len();
    let mut root: Vec<usize> = (0..n).collect();
    fn find(root: &mut [usize], i: usize) -> usize {
        let mut i = i;
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    for i in 0..n {
        for j in i + 1..n {
            let d: f32 = (0..3)
                .map(|a| (p.positions[i][a] - p.positions[j][a]).powi(2))
                .sum();
            if d < reach * reach {
                let (a, b) = (find(&mut root, i), find(&mut root, j));
                root[a] = b;
            }
        }
    }
    (0..n).filter(|&i| find(&mut root, i) == i).count()
}

/// A 30 cm cube filled from its mesh, so its points are jittered as in
/// a scene, floating free with room to swell, every point asking for
/// `swell`.
fn floating_filled(swell: f32) -> SimSetup {
    let (points, triangles) = crate::cloth_tests::cube(0.3, [0.0, 0.6, 0.0]);
    let mut desc = MpmDesc::new(
        MpmId(crate::mpm_tests::MPM),
        MpmMaterial::elastic(),
        MpmSource::Mesh { points, triangles },
        0.05,
        [-0.9, -0.3, -0.9],
        [0.9, 1.5, 0.9],
    );
    desc.gravity_scale = 0.0;
    desc.values = vec![(SWELL.into(), swell)];
    scene(desc, FRAMES)
}

#[test]
fn a_block_swollen_far_holds_together() {
    let sim = run(floating_filled(3.0), FRAMES);
    let end = points(&sim, FRAMES);
    // As made the points are 5 cm apart, give or take their jitter;
    // swollen 3 times, 15 cm. On its grid as made (10 cm cells) the block
    // flew apart to more than 4.6 times as wide; a lattice without jitter
    // held.
    assert_eq!(pieces(&end, 0.25), 1, "one piece");
    let (least, most) = settled(&sim);
    assert!(
        least > 2.7 && most < 3.4,
        "3 times as wide, and still: {least}..{most}"
    );
}

#[test]
fn an_elastic_block_shrinks_below_1_without_collapsing() {
    let sim = run(floating(MpmMaterial::elastic(), 0.7), FRAMES);
    let least = (2..=FRAMES)
        .map(|f| width(&sim, f))
        .fold(f32::MAX, f32::min);
    assert!(least > 0.45, "it never collapses: {least}");
    let (least, most) = settled(&sim);
    assert!(
        least > 0.6 && most < 0.8,
        "0.7 times as wide: {least}..{most}"
    );
}

#[test]
fn a_new_size_is_eased_in_and_recorded_as_swollen() {
    let sim = run(floating(MpmMaterial::elastic(), 1.5), 2);
    let first = points(&sim, 1);
    // Frame 1 is the start: nothing has swollen yet.
    assert!(first.values.get(SWOLLEN).is_none());
    let second = points(&sim, 2);
    let swollen = second.values.get(SWOLLEN).expect("the solver records it");
    assert!(swollen.iter().all(|&s| s == 1.5), "{swollen:?}");
    let w = width(&sim, 2);
    assert!(w > 1.2, "one frame in it has grown: {w}");
}

#[test]
fn a_body_sharing_a_grid_swells_over_the_frame_too() {
    let mut setup = floating(MpmMaterial::elastic(), 1.5);
    let mut other = slab(
        MpmMaterial::elastic(),
        block([0.5, 0.4, -0.05], [0.7, 0.6, 0.05]),
    );
    other.id = MpmId(crate::mpm_tests::MPM + 1);
    other.gravity_scale = 0.0;
    setup.mpms.push(other);
    let sim = run(setup, 2);
    let w = width(&sim, 2);
    assert!(w > 1.2, "one frame in it has grown: {w}");
}

#[test]
fn swollen_is_the_solvers_to_write() {
    let mut setup = floating(MpmMaterial::elastic(), 1.5);
    setup.mpms[0].values.push((SWOLLEN.into(), 2.0));
    assert!(Simulation::new(setup).is_err());
}

#[test]
fn swell_1_changes_nothing() {
    let plain = {
        let mut s = floating(MpmMaterial::elastic(), 1.0);
        s.mpms[0].values.clear();
        run(s, 8)
    };
    let one = run(floating(MpmMaterial::elastic(), 1.0), 8);
    assert_eq!(points(&one, 8).positions, points(&plain, 8).positions);
}

#[test]
fn a_liquid_leaves_swell_aside() {
    let sim = run(floating(MpmMaterial::liquid(), 1.5), 8);
    let w = width(&sim, 8);
    assert!(w < 1.15, "a liquid keeps its volume: {w}");
    assert!(points(&sim, 8).values.get(SWOLLEN).is_none());
}

#[test]
fn wild_swell_values_are_held() {
    let huge = run(floating(MpmMaterial::elastic(), 1.0e6), 3);
    let most = run(floating(MpmMaterial::elastic(), SWELL_RANGE.1), 3);
    assert_eq!(points(&huge, 3).positions, points(&most, 3).positions);
    let none = run(floating(MpmMaterial::elastic(), -4.0), 3);
    let least = run(floating(MpmMaterial::elastic(), SWELL_RANGE.0), 3);
    assert_eq!(points(&none, 3).positions, points(&least, 3).positions);
}

#[test]
fn the_position_based_solver_swells_too() {
    let mut setup = floating(MpmMaterial::elastic(), 1.5);
    setup.mpms[0].solver = MpmSolver::PositionBased { iterations: 4 };
    let sim = run(setup, FRAMES);
    let w = width(&sim, FRAMES);
    assert!(w > 1.3 && w < 1.7, "1.5 times as wide: {w}");
}

#[test]
fn a_swelling_run_resumes_the_same() {
    let setup = floating(MpmMaterial::elastic(), 1.5);
    let straight = run(setup.clone(), 10);
    let path = scratch("mpm-swell-resume").join("m.opsim");
    run(setup.clone(), 5).save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(points(&loaded, 10), points(&straight, 10));
}
