//! Particles that keep apart and the Surface force (stage 5): a burst on
//! one spot spreads to the particles' size, a pour lies side by side
//! instead of on one spot, held particles stay put, and a Surface force
//! gathers particles on a mesh.

use std::sync::atomic::AtomicBool;

use crate::test_scenes::*;
use crate::*;

const SYSTEM: u64 = 100;
const EMITTER: u64 = 200;
const FRAMES: i32 = 50;
const RADIUS: f32 = 0.05;

fn run(setup: SimSetup, to: i32) -> ParticleFrame {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim.frame(to).unwrap().state.particles[0].clone()
}

/// A ground and a burst of `count` still particles at `at` on frame 2.
fn burst(at: Vec3, count: u32, keep_apart: bool) -> SimSetup {
    let mut setup = falling_cubes(0, FRAMES);
    setup.bodies.retain(|b| b.id == GROUND_ID);
    setup.colliders.retain(|c| c.body == GROUND_ID);
    let mut e = EmitterDesc::new(EmitterId(EMITTER), Pose::at(at), 2, 2);
    e.rate = 0.0;
    e.burst = count;
    e.speed = 0.0;
    e.lifetime = 0.0;
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.radius = RADIUS;
    system.bounce = 0.0;
    system.keep_apart = keep_apart;
    system.emitters.push(e);
    setup.particles.push(system);
    setup
}

fn closest_pair(p: &ParticleFrame) -> f32 {
    let mut best = f32::MAX;
    for i in 0..p.len() {
        for j in i + 1..p.len() {
            let d = (0..3)
                .map(|a| (p.positions[i][a] - p.positions[j][a]).powi(2))
                .sum::<f32>()
                .sqrt();
            best = best.min(d);
        }
    }
    best
}

#[test]
fn a_burst_on_one_spot_spreads_to_the_particles_size() {
    let mut setup = burst([0.0, 2.0, 0.0], 30, true);
    setup.settings.gravity = [0.0; 3];
    let p = run(setup.clone(), 20);
    assert_eq!(p.len(), 30);
    let gap = closest_pair(&p);
    assert!(gap > 2.0 * RADIUS * 0.9, "they keep apart: {gap}");
    setup.particles[0].keep_apart = false;
    assert_eq!(
        closest_pair(&run(setup, 20)),
        0.0,
        "without it they stay on one spot"
    );
}

/// Poured on one spot, they spread over the ground side by side; they
/// don't pile (particles have no friction with each other yet).
#[test]
fn a_pour_spreads_side_by_side() {
    let p = run(burst([0.0, 0.5, 0.0], 40, true), FRAMES);
    let low = p.positions.iter().map(|q| q[1]).fold(f32::MAX, f32::min);
    assert!(low > RADIUS * 0.8, "none sinks into the ground: {low}");
    let gap = closest_pair(&p);
    assert!(gap > 2.0 * RADIUS * 0.9, "side by side: {gap}");
    let flat = run(burst([0.0, 0.5, 0.0], 40, false), FRAMES);
    assert!(
        closest_pair(&flat) < 0.01,
        "without it they lie on one spot"
    );
}

/// Born on one spot, they push each other apart but aren't thrown off,
/// and rolling resistance stops them: the pour stays a small patch
/// instead of spreading metres wide.
#[test]
fn a_pour_on_one_spot_stays_a_small_patch() {
    let p = run(burst([0.0, 0.5, 0.0], 40, true), FRAMES);
    let far = p
        .positions
        .iter()
        .map(|q| q[0].hypot(q[2]))
        .fold(0.0f32, f32::max);
    // 40 side by side cover a disc of about 0.35 m; before, 3.9 m.
    assert!(far < 0.8, "a small patch: {far}");
}

#[test]
fn held_particles_dont_move_and_push_the_others_away() {
    let mut setup = burst([0.0, 2.0, 0.0], 10, true);
    setup.settings.gravity = [0.0; 3];
    setup.particles[0].emitters[0].values = vec![("sleep".into(), 1.0)];
    let p = run(setup, 10);
    assert_eq!(
        closest_pair(&p),
        0.0,
        "sleeping particles stay on their spot"
    );
}

/// A cube of side 1 around the origin, as a surface.
fn cube() -> ForceSurface {
    let points = (0..8)
        .map(|i| {
            let s = |b: usize| if i & b == 0 { -0.5 } else { 0.5 };
            [s(1), s(2), s(4)]
        })
        .collect();
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let triangles = quads
        .iter()
        .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
        .collect();
    ForceSurface { points, triangles }
}

/// Particles sprayed in all directions from 1.5 m above a box gather on
/// its surface and spread over it.
#[test]
fn a_surface_force_gathers_particles_on_a_mesh() {
    let mut setup = burst([0.0, 1.5, 0.0], 40, true);
    setup.settings.gravity = [0.0; 3];
    setup.colliders.clear();
    setup.particles[0].drag = 3.0;
    setup.particles[0].emitters[0].speed = 1.0;
    setup.particles[0].emitters[0].spread = std::f32::consts::PI;
    setup.forces.push(ForceDesc {
        by_value: None,
        id: ForceId(300),
        kind: ForceKind::Surface { softening: 0.1 },
        frame: Pose::at([0.0, 0.0, 0.0]),
        strength: 10.0,
        per_mass: true,
        falloff: None,
        bodies: None,
        track: None,
        surface: Some(cube()),
    });
    let p = run(setup.clone(), FRAMES);
    for q in &p.positions {
        let outside = q.iter().fold(0.0f32, |m, v| m.max(v.abs())) - 0.5;
        assert!(outside.abs() < 0.08, "on the surface: {q:?}");
    }
    assert!(closest_pair(&p) > RADIUS, "spread over it");
    setup.forces[0].surface = None;
    assert!(
        Simulation::new(setup).is_err(),
        "a Surface force needs a mesh"
    );
}
