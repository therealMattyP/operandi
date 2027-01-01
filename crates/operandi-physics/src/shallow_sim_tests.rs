//! Shallow water in a simulation (shallow_solver.rs): a light box floats at
//! the depth Archimedes says and a heavy one sinks, a box dropped in makes
//! waves and keeps the water's volume, a run resumed from a checkpoint
//! gives the same frames as a straight one, and a setup with a bad domain
//! is refused.

use std::sync::atomic::AtomicBool;

use crate::shallow_solver::{shallow_frame, world_desc};
use crate::test_scenes::*;
use crate::*;

const POOL: u64 = 500;
const BOX: BodyId = BodyId(100);
/// The floating box's edge, metres.
const EDGE: f32 = 0.2;

/// A 1.6 m pool, 0.3 m deep, over the ground, and a box of `density`
/// kg/m³ dropped from `drop` metres above the floor.
fn pool_with_box(density: f32, drop: f32, frames: i32) -> SimSetup {
    let mut setup = falling_cubes(0, frames);
    let mut b = body(BOX.0, BodyKind::Dynamic, [0.0, drop, 0.0]);
    b.mass = MassSpec::Density(density);
    setup.bodies.push(b);
    setup.colliders.push(collider(
        BOX,
        ColliderShape::Box {
            half_extents: [EDGE / 2.0; 3],
        },
    ));
    let mut desc = ShallowDesc::new(ShallowId(POOL), [-0.8, -0.5, -0.8], [0.8, 1.0, 0.8], 0.02);
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [1.0, 1.0],
        level: 0.3,
        velocity: [0.0; 2],
    });
    setup.worlds.push(world_desc(&desc).unwrap());
    setup
}

fn simulate(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn water(sim: &Simulation, frame: i32) -> ShallowFrame {
    shallow_frame(&sim.frame(frame).unwrap().state.worlds[0]).unwrap()
}

fn box_y(sim: &Simulation, frame: i32) -> f32 {
    sim.frame(frame)
        .unwrap()
        .state
        .body(BOX)
        .unwrap()
        .pose
        .position[1]
}

#[test]
fn a_light_box_floats_at_the_depth_archimedes_says() {
    let sim = simulate(pool_with_box(500.0, 0.45, 144), 144);
    // Half as dense as water: half under, on average over its last
    // second (the small closed pool still sloshes from the drop).
    let (mut sum, mut low, mut high) = (0.0f32, f32::INFINITY, f32::NEG_INFINITY);
    for frame in 120..=144 {
        let level = water(&sim, frame).sample(0.6, 0.6).unwrap().height;
        let under = level - (box_y(&sim, frame) - EDGE / 2.0);
        sum += under;
        (low, high) = (low.min(under), high.max(under));
    }
    let mean = sum / 25.0;
    assert!(
        (mean - EDGE / 2.0).abs() < 0.15 * EDGE / 2.0,
        "{mean} m under water, not about {}",
        EDGE / 2.0
    );
    assert!(
        high - low < EDGE / 2.0,
        "it bobs from {low} to {high} m under"
    );
    // Upright, and where it fell in.
    let b = sim.frame(144).unwrap().state.body(BOX).unwrap().pose;
    assert!(
        b.rotation[3].abs() > 0.95,
        "it turned over: {:?}",
        b.rotation
    );
    assert!(
        b.position[0].abs() < 0.05 && b.position[2].abs() < 0.05,
        "it drifted: {:?}",
        b.position
    );
}

#[test]
fn a_heavy_box_sinks_to_the_floor() {
    let sim = simulate(pool_with_box(2500.0, 0.45, 72), 72);
    let y = box_y(&sim, 72);
    assert!((y - EDGE / 2.0).abs() < 0.02, "it rests on the floor: {y}");
}

#[test]
fn a_box_dropped_in_makes_waves_and_keeps_the_water() {
    let sim = simulate(pool_with_box(500.0, 0.6, 24), 24);
    let start = water(&sim, 1);
    let start_volume = start.volume();
    let mut rippled = 0.0f32;
    for frame in 2..=24 {
        let w = water(&sim, frame);
        let rel = (w.volume() - start_volume).abs() / start_volume;
        assert!(rel < 1.0e-4, "frame {frame}: volume changed by {rel}");
        let away = w.sample(0.5, 0.0).unwrap().height;
        rippled = rippled.max((away - 0.3).abs());
    }
    assert!(rippled > 2.0e-3, "a wave reached the side: {rippled} m");
}

#[test]
fn a_resumed_run_gives_the_same_frames() {
    let setup = pool_with_box(500.0, 0.45, 30);
    let straight = simulate(setup.clone(), 30);
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(14, &AtomicBool::new(false), |_| {}).unwrap();
    let path = std::env::temp_dir().join(format!("shallow-resume-{}.opsim", std::process::id()));
    sim.save(&path, 1).unwrap();
    let setup = sim.setup().clone();
    drop(sim);
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(30, &AtomicBool::new(false), |_| {})
        .unwrap();
    std::fs::remove_file(&path).ok();
    for frame in [14, 22, 30] {
        let (a, b) = (straight.frame(frame).unwrap(), loaded.frame(frame).unwrap());
        assert_eq!(a.state.worlds, b.state.worlds, "water of frame {frame}");
        assert_eq!(a.state.bodies, b.state.bodies, "bodies of frame {frame}");
    }
}

#[test]
fn a_domain_without_size_is_refused() {
    let mut setup = falling_cubes(0, 10);
    let desc = ShallowDesc::new(ShallowId(POOL), [0.0; 3], [0.0, 1.0, 1.0], 0.1);
    setup.worlds.push(world_desc(&desc).unwrap());
    let error = Simulation::new(setup).err().expect("refused");
    assert!(error.to_string().contains("shallow water"), "{error}");
}

#[test]
fn the_surface_mesh_does_not_poke_out_beside_a_floating_box() {
    let sim = simulate(pool_with_box(500.0, 0.45, 72), 72);
    let w = water(&sim, 72);
    assert!(w.lift.iter().any(|&l| l > 0.0), "the box pushes the water");
    let open_top = (0..w.depth.len())
        .filter(|&c| w.lift[c] <= 0.0)
        .map(|c| w.surface[c])
        .fold(f32::MIN, f32::max);
    let mesh = w.surface_mesh();
    let top = mesh.positions.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
    assert!(
        top <= open_top + 1e-4,
        "{top} over the open water's {open_top}"
    );
}
