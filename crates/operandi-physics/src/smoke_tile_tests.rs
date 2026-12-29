//! Smoke frames kept in tiles and domains past 256³ (physics plan
//! section 12, `smoke_frame_tiles.rs`): a tiled frame holds exactly the
//! voxels a dense one does, a fine wide domain runs when its boxes follow
//! the smoke, and tiled frames save, load and read from older files.

use std::collections::BTreeMap;

use crate::opsim::{SMOKES_FORMAT, SMOKES_FORMAT_DENSE, smoke_frames};
use crate::opsim_tests::scratch;
use crate::smoke_island_tests::fire;
use crate::smoke_tests::{domain, run, scene, smoke, step_world};
use crate::*;

const CHANNELS: [SmokeChannel; 4] = [
    SmokeChannel::Density,
    SmokeChannel::Temperature,
    SmokeChannel::Fuel,
    SmokeChannel::Flame,
];

/// A 4 m wide domain (0.1 m voxels) with a hot source near each end,
/// giving its velocities.
fn two_fires() -> SmokeDesc {
    let mut desc = domain(fire([-1.5, 0.3, 0.0]));
    desc.sources.push(fire([1.5, 0.3, 0.0]));
    desc.domain_min = [-2.0, 0.0, -0.5];
    desc.domain_max = [2.0, 2.0, 0.5];
    desc.output_velocity = true;
    desc
}

fn nonzero(f: &SmokeFrame, c: SmokeChannel) -> BTreeMap<[u32; 3], u32> {
    f.voxels(c).map(|(v, x)| (v, x.to_bits())).collect()
}

/// The same boxes kept dense and in tiles: every voxel of every channel
/// reads the same, the tiles hold only the two plumes, and the air's
/// velocity is kept in those tiles.
#[test]
fn tiles_hold_exactly_the_voxels_of_a_dense_frame() {
    let (world, grids) = step_world(&scene(two_fires(), 10), 10);
    let dense = world.frames_within(&grids, usize::MAX).remove(0);
    let tiled = world.frames_within(&grids, 0).remove(0);
    assert!(!dense.is_tiled() && tiled.is_tiled());
    assert!(dense.is_consistent() && tiled.is_consistent());
    assert_eq!(
        (dense.active_min, dense.active_max),
        (tiled.active_min, tiled.active_max)
    );
    for c in CHANNELS {
        assert_eq!(nonzero(&dense, c), nonzero(&tiled, c), "{c:?}");
        let (a, b) = (dense.total(c), tiled.total(c));
        assert!((a - b).abs() <= 1e-9 * a.abs().max(1.0), "{c:?}: {a} {b}");
    }
    let [x, y, z] = dense.active_max;
    for k in dense.active_min[2]..z {
        for j in dense.active_min[1]..y {
            for i in dense.active_min[0]..x {
                let v = [i, j, k];
                for c in CHANNELS {
                    assert_eq!(dense.value(c, v), tiled.value(c, v), "{c:?} {v:?}");
                }
                // Velocities are kept in the tiles with smoke only.
                let near = v.map(|x| x - x % FRAME_TILE);
                let want = if tiled.tiles.contains(&near) {
                    dense.velocity_at(v)
                } else {
                    [0.0; 3]
                };
                assert_eq!(tiled.velocity_at(v), want, "{v:?}");
            }
        }
    }
    assert!(
        tiled.density.len() < dense.density.len(),
        "the air between the plumes isn't kept: {} of {}",
        tiled.density.len(),
        dense.density.len()
    );
    assert_eq!(tiled.value(SmokeChannel::Density, [9999, 0, 0]), 0.0);
}

/// A domain of 600 × 100 × 600 voxels (36 million, past 256³) with two
/// small fires at opposite corners: refused when its boxes don't follow
/// the smoke, and otherwise run in two small boxes, its frames in tiles.
#[test]
fn a_fine_wide_domain_runs_and_its_frames_are_tiled() {
    let mut desc = domain(fire([-2.8, 0.2, -2.8]));
    desc.sources.push(fire([2.8, 0.8, 2.8]));
    desc.domain_min = [-3.0, 0.0, -3.0];
    desc.domain_max = [3.0, 1.0, 3.0];
    desc.voxel_size = 0.01;
    assert_eq!(desc.dims(), Some([600, 100, 600]));
    let mut fixed = desc.clone();
    fixed.cfl = 0.0;
    assert_eq!(fixed.dims(), None, "a whole-domain box stays within 256³");
    assert!(Simulation::new(scene(fixed, 3)).is_err());

    let sim = run(scene(desc.clone(), 3), 3);
    let f = smoke(&sim, 3);
    assert!(f.is_tiled(), "{:?} {:?}", f.active_min, f.active_max);
    let hull: usize = f.active_dims().iter().map(|&n| n as usize).product();
    assert!(hull as u64 > MAX_VOXELS, "the box round both: {hull}");
    assert!(f.density.len() < hull / 50, "{} of {hull}", f.density.len());
    let near = |at: [f32; 3]| {
        let v = [0, 1, 2].map(|a| ((at[a] - f.origin[a]) / f.voxel_size) as u32);
        f.value(SmokeChannel::Density, v)
    };
    assert!(near([-2.8, 0.2, -2.8]) > 0.0 && near([2.8, 0.8, 2.8]) > 0.0);

    // Saved and loaded with its tiles.
    let dir = scratch("smoke-tiles");
    let path = dir.join("tiles.opsim");
    sim.save(&path, 1).unwrap();
    let loaded = Simulation::load(&path, 1, scene(desc, 3)).unwrap();
    assert_eq!(smoke(&loaded, 3), f);
    let _ = std::fs::remove_dir_all(dir);
}

/// Domains of 2048³ voxels whose source alone reaches more than the
/// solver holds: a ball of 1200 voxels across, a mist of small balls all
/// over the domain. Growing or not, the run neither fills the memory nor
/// fails; there is just no smoke.
#[test]
fn a_source_past_the_budget_makes_no_smoke_and_no_huge_box() {
    let mut huge = fire([0.0, 1.0, 0.0]);
    huge.shape = SmokeShape::Sphere { radius: 0.6 };
    let mut mist = fire([0.0, 1.0, 0.0]);
    let places = (0..512).map(|i| [i / 64, i / 8 % 8, i % 8].map(|v| v as f32 * 0.25 - 0.9));
    mist.shape = SmokeShape::Points {
        points: places.collect(),
        radius: 0.01,
    };
    for source in [huge, mist] {
        for grow in [false, true] {
            let mut desc = domain(source.clone());
            desc.domain_min = [-1.024, 0.0, -1.024];
            desc.domain_max = [1.024, 2.048, 1.024];
            desc.voxel_size = 0.001;
            desc.grow = grow;
            let sim = run(scene(desc, 2), 2);
            assert!(smoke(&sim, 2).density.is_empty(), "grow {grow}");
        }
    }
}

/// Format 1 wrote every frame dense: it still reads, as a dense frame.
#[test]
fn dense_frames_from_older_files_still_read() {
    let sim = run(scene(domain(fire([0.0, 0.3, 0.0])), 4), 4);
    let frame = smoke(&sim, 4);
    assert!(!frame.is_tiled() && frame.density.iter().any(|&d| d > 0.0));
    let old = (
        frame.smoke,
        frame.dims,
        frame.origin,
        frame.voxel_size,
        frame.active_min,
        frame.active_max,
        frame.density.clone(),
        frame.temperature.clone(),
        frame.fuel.clone(),
        frame.flame.clone(),
        frame.velocity.clone(),
    );
    let body = postcard::to_stdvec(&vec![(4i32, vec![old])]).unwrap();
    let read = smoke_frames(SMOKES_FORMAT_DENSE, &body).unwrap().unwrap();
    assert_eq!(read, vec![(4, vec![frame.clone()])]);
    let now = postcard::to_stdvec(&vec![(4i32, vec![frame.clone()])]).unwrap();
    let read = smoke_frames(SMOKES_FORMAT, &now).unwrap().unwrap();
    assert_eq!(read, vec![(4, vec![frame])]);
    assert!(
        smoke_frames(9, &body).unwrap().is_none(),
        "later formats are skipped"
    );
}
