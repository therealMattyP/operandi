//! The many-body speed target: 400 cubes live under 16 ms per frame
//! (Leo, 2026-12-05). Opt-in, release build:
//!
//!   cargo test --release -p operandi-physics speed_probe -- --ignored --nocapture

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use crate::test_scenes::*;
use crate::*;

/// Cubes in the probe scene.
const PROBE_CUBES: usize = 400;
/// Frames simulated: five seconds at 24 fps, falling, piling and settling.
const PROBE_FRAMES: i32 = 120;
/// Leo's target for one live frame, milliseconds.
const TARGET_FRAME_MS: f64 = 16.0;
/// Each cube starts turned this much further than the one before, radians.
const TILT_STEP_RADIANS: f32 = 0.37;
/// Cubes per row and column of each layer of the pile.
const GRID: usize = 10;

/// 400 tilted unit cubes in a 10 x 10 x 4 block above the ground, apart.
fn cube_block(shape: &ColliderShape) -> SimSetup {
    let (ground, ground_collider) = ground();
    let mut setup = SimSetup {
        settings: settings(PROBE_FRAMES),
        bodies: vec![ground],
        colliders: vec![ground_collider],
        kinematic_tracks: Vec::new(),
        constraint_tracks: Vec::new(),
        constraints: Vec::new(),
        flips: Vec::new(),
        forces: Vec::new(),
        goals: Vec::new(),
        hook_key: None,
        shape_hook_key: None,
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        rules: Vec::new(),
    };
    for i in 0..PROBE_CUBES {
        let (x, z, layer) = (i % GRID, (i / GRID) % GRID, i / (GRID * GRID));
        let id = 1000 + i as u64;
        let at = [
            x as f32 * 1.1 - 5.0,
            1.5 + layer as f32 * 1.8,
            z as f32 * 1.1 - 5.0,
        ];
        let mut cube = body(id, BodyKind::Dynamic, at);
        // A different tilt for every cube so the pile tumbles instead of
        // settling as neat columns.
        let half_angle = TILT_STEP_RADIANS * i as f32 * 0.5;
        let (sin, cos) = half_angle.sin_cos();
        let axis = [0.6_f32, 0.0, 0.8];
        cube.start_pose.rotation = [axis[0] * sin, 0.0, axis[2] * sin, cos];
        setup.bodies.push(cube);
        setup.colliders.push(collider(BodyId(id), shape.clone()));
    }
    setup
}

#[test]
#[ignore = "speed probe: run in release with --ignored --nocapture"]
fn four_hundred_cubes_per_frame() {
    let cube = ColliderShape::Box {
        half_extents: [0.5; 3],
    };
    probe("box", &cube, SolverMethod::Rapier);
}

/// The same pile on the AVBD solver.
#[test]
#[ignore = "speed probe: run in release with --ignored --nocapture"]
fn four_hundred_cubes_per_frame_avbd() {
    let cube = ColliderShape::Box {
        half_extents: [0.5; 3],
    };
    probe("AVBD box", &cube, SolverMethod::Avbd);
}

/// The same pile as hulls over the 8 corners: what a cube costs when it
/// isn't recognised as a box (aisPhysics' lesson from its 400-cube scene).
#[test]
#[ignore = "speed probe: run in release with --ignored --nocapture"]
fn four_hundred_hull_cubes_per_frame() {
    let corners = (0..8)
        .map(|i| [0, 1, 2].map(|axis| if i & (1 << axis) != 0 { 0.5 } else { -0.5 }))
        .collect();
    probe(
        "hull",
        &ColliderShape::ConvexHull { points: corners },
        SolverMethod::Rapier,
    );
}

fn probe(label: &str, shape: &ColliderShape, method: SolverMethod) {
    let mut setup = cube_block(shape);
    setup.settings.method = method;
    let mut sim = Simulation::new(setup).unwrap();
    let cancel = AtomicBool::new(false);
    let mut worst_ms: f64 = 0.0;
    let started = Instant::now();
    for frame in 2..=PROBE_FRAMES {
        let t = Instant::now();
        sim.advance_to(frame, &cancel, |_| {}).unwrap();
        worst_ms = worst_ms.max(t.elapsed().as_secs_f64() * 1000.0);
    }
    let mean_ms = started.elapsed().as_secs_f64() * 1000.0 / f64::from(PROBE_FRAMES - 1);
    let snapshot_bytes: usize = sim
        .cache
        .checkpoints
        .values()
        .map(|c| c.len())
        .sum::<usize>()
        / sim.cache.checkpoints.len();
    let last = sim.frame(PROBE_FRAMES).unwrap().state;
    let asleep = last.bodies.iter().filter(|b| b.asleep).count();
    let top = last
        .bodies
        .iter()
        .map(|b| b.pose.position[1])
        .fold(f32::MIN, f32::max);
    println!("after {PROBE_FRAMES} frames: {asleep} bodies asleep, highest at {top:.2} m");
    println!(
        "{PROBE_CUBES} {label} cubes: mean {mean_ms:.2} ms, worst {worst_ms:.2} ms per frame \
         (target {TARGET_FRAME_MS} ms); checkpoint {snapshot_bytes} bytes"
    );
}

/// Particles alive at once in the particle probe.
const PROBE_PARTICLES: u32 = 100_000;

/// 100k particles from a disc over the ground, with a turbulence force,
/// bouncing and rolling (stage 4). Prints the per-frame cost once all are
/// alive.
#[test]
#[ignore = "speed probe: run in release with --ignored --nocapture"]
fn a_hundred_thousand_particles_per_frame() {
    let (ground, ground_collider) = ground();
    let mut emitter = EmitterDesc::new(EmitterId(2), Pose::at([0.0, 3.0, 0.0]), 2, PROBE_FRAMES);
    emitter.source = EmitterSource::Disc { radius: 4.0 };
    emitter.rate = 0.0;
    emitter.burst = PROBE_PARTICLES;
    emitter.lifetime = 0.0;
    let mut system = ParticleSystemDesc::new(ParticleSystemId(3));
    system.max_particles = PROBE_PARTICLES;
    system.emitters.push(emitter);
    let setup = SimSetup {
        settings: settings(PROBE_FRAMES),
        bodies: vec![ground],
        colliders: vec![ground_collider],
        kinematic_tracks: Vec::new(),
        constraint_tracks: Vec::new(),
        constraints: Vec::new(),
        flips: Vec::new(),
        forces: vec![ForceDesc {
            by_value: None,
            id: ForceId(4),
            kind: ForceKind::Turbulence {
                frequency: 0.5,
                octaves: 2,
                seed: 1,
                speed: 1.0,
            },
            frame: Pose::IDENTITY,
            strength: 5.0,
            per_mass: true,
            falloff: None,
            bodies: None,
            track: None,
            surface: None,
        }],
        goals: Vec::new(),
        hook_key: None,
        shape_hook_key: None,
        particles: vec![system],
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        rules: Vec::new(),
    };
    let mut sim = Simulation::new(setup).unwrap();
    let cancel = AtomicBool::new(false);
    let mut worst_ms: f64 = 0.0;
    let started = Instant::now();
    for frame in 2..=PROBE_FRAMES {
        let t = Instant::now();
        sim.advance_to(frame, &cancel, |_| {}).unwrap();
        worst_ms = worst_ms.max(t.elapsed().as_secs_f64() * 1000.0);
    }
    let mean_ms = started.elapsed().as_secs_f64() * 1000.0 / f64::from(PROBE_FRAMES - 1);
    println!("{PROBE_PARTICLES} particles: mean {mean_ms:.2} ms, worst {worst_ms:.2} ms per frame");
}
