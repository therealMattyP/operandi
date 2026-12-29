//! Liquid sources (`flip_source.rs`): a nozzle pours what moves through
//! it, a still source keeps its shape full and no fuller, a source runs
//! only in its frames and seeds nothing inside a body, runs repeat and
//! resume bit for bit, setups without sources read and write as before,
//! and bad sources are refused.

use std::sync::atomic::AtomicBool;

use crate::flip_tests::{DX, bytes, liquid, run, scene, tank};
use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

/// A box of voxels from voxel `lo` (inclusive) to `hi` (exclusive) of the
/// test tank, as a source moving at `velocity`.
fn source_box(lo: [i32; 3], hi: [i32; 3], velocity: Vec3) -> FlipSource {
    let half = [0, 1, 2].map(|a| 0.5 * (hi[a] - lo[a]) as f32 * DX);
    let centre = [0, 1, 2].map(|a| 0.5 * (hi[a] + lo[a]) as f32 * DX);
    let mut source = FlipSource::new(FlipShape::Box { half_extents: half }, Pose::at(centre));
    source.velocity = velocity;
    source
}

/// Whether `p` lies in the voxels `lo..hi` of the tank.
fn in_voxels(p: Vec3, lo: [i32; 3], hi: [i32; 3]) -> bool {
    (0..3).all(|a| p[a] >= lo[a] as f32 * DX && p[a] < hi[a] as f32 * DX)
}

/// A nozzle of 2 × 2 voxels pointing down at 1 m/s, high in the tank.
fn nozzle() -> FlipDesc {
    let mut desc = tank();
    desc.sources
        .push(source_box([11, 9, 2], [13, 11, 4], [0.0, -1.0, 0.0]));
    // Counting particles measures the source only without reseeding.
    desc.reseed = false;
    desc
}

#[test]
fn a_nozzle_pours_what_moves_through_it() {
    let sim = run(scene(nozzle(), 12), 12);
    let area = f64::from(2.0 * DX).powi(2);
    let filled = 8.0 * f64::from(DX).powi(3);
    for frame in [6, 12] {
        // Its own voxels, and what left them at 1 m/s in the steps into
        // frames 2 to `frame` (frame 1 is the start).
        let expected = filled + area * 1.0 * f64::from(frame - 1) / 24.0;
        let got = liquid(&sim, frame).volume();
        assert!(
            (got / expected - 1.0).abs() < 0.1,
            "frame {frame}: {got} m³ vs {expected}"
        );
    }
    // The stream leaves the nozzle at its speed (and gravity adds to it).
    let end = liquid(&sim, 12);
    let below: Vec<f32> = (end.positions.iter().zip(&end.velocities))
        .filter(|(p, _)| in_voxels(**p, [11, 6, 2], [13, 9, 4]))
        .map(|(_, v)| v[1])
        .collect();
    assert!(!below.is_empty());
    let mean = below.iter().sum::<f32>() / below.len() as f32;
    assert!(
        mean < -0.9,
        "the stream below the nozzle moves at {mean} m/s"
    );
}

#[test]
fn a_still_source_keeps_its_shape_full_and_no_fuller() {
    let mut desc = tank();
    let (lo, hi) = ([0, 0, 0], [4, 4, 6]);
    desc.sources.push(source_box(lo, hi, [0.0; 3]));
    desc.reseed = false;
    let ppc = desc.particles_per_cell as usize;
    let sim = run(scene(desc, 24), 24);
    let voxels = 4 * 4 * 6;
    let mut volumes = Vec::new();
    for frame in [2, 12, 24] {
        let f = liquid(&sim, frame);
        let inside = (f.positions.iter())
            .filter(|p| in_voxels(**p, lo, hi))
            .count();
        // Every voxel refilled as the liquid flows out, none twice over.
        assert!(
            inside >= voxels * ppc * 3 / 4 && inside <= voxels * ppc * 5 / 4,
            "frame {frame}: {inside} particles in a source of {voxels} voxels"
        );
        volumes.push(f.volume());
    }
    // The liquid that flows away is made up, so the pool grows.
    assert!(
        volumes[1] > volumes[0] && volumes[2] > volumes[1],
        "{volumes:?}"
    );
}

#[test]
fn a_source_runs_only_in_its_frames() {
    let mut desc = nozzle();
    desc.sources[0].start = 3;
    desc.sources[0].end = 6;
    let sim = run(scene(desc, 10), 10);
    assert!(liquid(&sim, 2).is_empty());
    assert!(!liquid(&sim, 3).is_empty());
    // The tank is closed: nothing leaves and nothing more comes.
    assert_eq!(liquid(&sim, 7).len(), liquid(&sim, 6).len());
    assert_eq!(liquid(&sim, 10).len(), liquid(&sim, 6).len());
}

#[test]
fn a_source_seeds_no_liquid_inside_a_body() {
    let mut desc = tank();
    desc.sources
        .push(source_box([8, 0, 0], [16, 4, 6], [0.0; 3]));
    let mut setup = scene(desc, 2);
    // A block over the source's +X half.
    let block = 2;
    setup.bodies.push(body(
        block,
        BodyKind::Static,
        [14.0 * DX, 2.0 * DX, 3.0 * DX],
    ));
    setup.colliders.push(collider(
        BodyId(block),
        ColliderShape::Box {
            half_extents: [2.0 * DX, 2.0 * DX, 4.0 * DX],
        },
    ));
    let sim = run(setup, 2);
    let f = liquid(&sim, 2);
    assert!(!f.is_empty());
    let inside = |p: &Vec3| in_voxels(*p, [12, 0, 0], [16, 4, 6]);
    assert!(
        !f.positions.iter().any(inside),
        "liquid seeded in the block"
    );
}

/// A dam, a nozzle over it and a still source in the far corner.
fn sourced() -> SimSetup {
    let mut desc = crate::flip_tests::dam();
    desc.sources
        .push(source_box([11, 9, 2], [13, 11, 4], [0.5, -1.0, 0.0]));
    desc.sources
        .push(source_box([20, 0, 0], [24, 2, 6], [0.0; 3]));
    let mut setup = scene(desc, 10);
    setup.settings.checkpoint_interval = 4;
    setup
}

#[test]
fn sources_rerun_and_resume_bit_for_bit() {
    let straight = run(sourced(), 10);
    assert_eq!(bytes(&run(sourced(), 10), 1..=10), bytes(&straight, 1..=10));
    let dir = scratch("flip-source-resume");
    let path = dir.join("flip.opsim");
    run(sourced(), 6).save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, sourced()).unwrap();
    loaded
        .advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(bytes(&loaded, 1..=10), bytes(&straight, 1..=10));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_setup_without_sources_reads_and_writes_as_before() {
    let desc = tank();
    let text = serde_json::to_string(&desc).unwrap();
    assert!(!text.contains("sources"));
    let read: FlipDesc = serde_json::from_str(&text).unwrap();
    assert!(read.sources.is_empty());
    assert_eq!(read, desc);
}

#[test]
fn bad_sources_are_refused() {
    let refused = |change: &dyn Fn(&mut FlipSource)| {
        let mut desc = nozzle();
        change(&mut desc.sources[0]);
        matches!(
            scene(desc, 2).validate(),
            Err(PhysicsError::InvalidSetup(_))
        )
    };
    assert!(!refused(&|_| {}));
    assert!(refused(&|s| s.shape = FlipShape::Points {
        points: vec![[0.5, 0.25, 0.125]]
    }));
    assert!(refused(&|s| {
        s.start = 5;
        s.end = 4;
    }));
    // One triangle has no inside.
    assert!(refused(&|s| s.shape = FlipShape::Mesh {
        triangles: vec![[[0.4, 0.3, 0.1], [0.6, 0.3, 0.1], [0.5, 0.4, 0.1]]]
    }));
    assert!(refused(&|s| s.velocity = [f32::NAN, 0.0, 0.0]));
    assert!(refused(&|s| s.shape = FlipShape::Sphere { radius: 0.0 }));
}
