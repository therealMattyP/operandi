//! Flow forces (forces.rs `ForceKind::Flow`, PHYS-Q50): the air of a
//! smoke domain pulls particles, cloth points, material points, liquid
//! and bodies towards its own velocity; outside the domain nothing
//! moves them; in still air they fall at about gravity over the
//! strength; the pull never overshoots; a resumed run is the same; a
//! force naming a domain the setup doesn't have is refused.

use std::sync::atomic::AtomicBool;

use crate::forces::{ForceField, Probe};
use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const SYSTEM: u64 = 300;
const TUNNEL: u64 = 900;
const FLOW: u64 = 950;
const CUBE: u64 = 100;
/// The frame the particles are made on (the run starts on 1).
const MADE: i32 = 2;
/// How fast the tunnel's air blows along +X, m/s.
const BLOW: f32 = 1.5;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

/// A wind tunnel: a box of air from (-1, 0, -1) to (1.5, 1.5, 1), 0.1 m
/// voxels, open on every side, blown along +X at [`BLOW`] all through by
/// a source as big as the box; no heat, so nothing rises.
fn tunnel() -> SmokeDesc {
    let (lo, hi) = ([-1.0, 0.0, -1.0], [1.5, 1.5, 1.0]);
    let mut desc = SmokeDesc::new(SmokeId(TUNNEL), lo, hi, 0.1);
    let half = [0, 1, 2].map(|a| 0.5 * (hi[a] - lo[a]));
    let centre = [0, 1, 2].map(|a| 0.5 * (hi[a] + lo[a]));
    let mut fan = SmokeSource::new(SmokeShape::Box { half_extents: half }, Pose::at(centre));
    fan.temperature = 0.0;
    fan.velocity = [BLOW, 0.0, 0.0];
    desc.sources.push(fan);
    desc
}

/// The same box with no source: still air.
fn still_air() -> SmokeDesc {
    let mut desc = tunnel();
    desc.sources.clear();
    desc
}

/// A Flow force of `strength` (1/s) reading the tunnel.
fn flow(strength: f32) -> ForceDesc {
    ForceDesc {
        id: ForceId(FLOW),
        kind: ForceKind::Flow {
            domain: SmokeId(TUNNEL),
        },
        frame: Pose::IDENTITY,
        strength,
        per_mass: true,
        falloff: None,
        bodies: None,
        track: None,
        surface: None,
        by_value: None,
    }
}

/// One particle at each of `spots`, made on frame [`MADE`], standing
/// still with `gravity` (a share of Earth's) and no drag or colliders.
fn particles(spots: &[Vec3], gravity: f32) -> ParticleSystemDesc {
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.collide = false;
    system.gravity_scale = gravity;
    system.drag = 0.0;
    for (k, at) in spots.iter().enumerate() {
        let mut e = EmitterDesc::new(EmitterId(200 + k as u64), Pose::at(*at), MADE, MADE);
        e.source = EmitterSource::Point;
        e.rate = 0.0;
        e.burst = 1;
        e.speed = 0.0;
        e.lifetime = 0.0;
        system.emitters.push(e);
    }
    system
}

/// The particle nearest where it was made at `spot`, on `frame`: its
/// place and velocity.
fn particle(sim: &Simulation, frame: i32, k: usize) -> (Vec3, Vec3) {
    let p = &sim.frame(frame).unwrap().state.particles[0];
    (p.positions[k], p.velocities[k])
}

/// `with` and without the Flow force, the scene `setup` run to `to`.
fn both(setup: SimSetup, to: i32) -> (Simulation, Simulation) {
    let mut with = setup.clone();
    with.forces.push(flow(20.0));
    (run(with, to), run(setup, to))
}

fn mean_x(points: &[Vec3]) -> f32 {
    points.iter().map(|p| p[0]).sum::<f32>() / points.len().max(1) as f32
}

#[test]
fn particles_drift_with_the_air_and_not_outside_it() {
    let (inside, outside) = ([0.0, 0.7, 0.0], [3.0, 0.7, 0.0]);
    let mut setup = falling_cubes(0, 10);
    setup.smokes.push(tunnel());
    setup.particles.push(particles(&[inside, outside], 0.0));
    let (with, without) = both(setup, 10);
    let (moved, speed) = particle(&with, 10, 0);
    assert!(moved[0] > inside[0] + 0.3, "carried along +X: {moved:?}");
    assert!(
        speed[0] > 0.5 * BLOW && speed[0] < 1.05 * BLOW,
        "near the air's speed, not past it: {speed:?}"
    );
    assert!(moved[1].abs() - inside[1] < 0.05, "and not up or down");
    assert_eq!(
        particle(&with, 10, 1),
        (outside, [0.0; 3]),
        "outside: untouched"
    );
    assert_eq!(
        particle(&without, 10, 0),
        (inside, [0.0; 3]),
        "without the force"
    );
}

#[test]
fn in_still_air_a_particle_falls_at_gravity_over_the_strength() {
    let at = [0.0, 1.4, 0.0];
    let mut setup = falling_cubes(0, 24);
    setup.smokes.push(still_air());
    setup.particles.push(particles(&[at], 1.0));
    let (with, without) = both(setup, 24);
    // Steps of a whole substep's gravity, then the pull, settle a
    // little above g / strength (by about half the pull per substep).
    let terminal = 9.81 / 20.0;
    let (_, v) = particle(&with, 24, 0);
    assert!(
        v[1] < 0.0 && -v[1] < 1.15 * terminal && -v[1] > 0.95 * terminal,
        "held near {terminal} m/s: {v:?}"
    );
    let (_, free) = particle(&without, 24, 0);
    assert!(
        -free[1] > 5.0,
        "without the force it falls freely: {free:?}"
    );
}

#[test]
fn the_pull_brings_a_body_up_to_the_air_and_never_past_it() {
    let force = flow(1.0e6);
    let clock = crate::clock::Clock::new(&crate::test_scenes::settings(24));
    let mut field = ForceField::new(&[force], &[], &clock);
    let air = [1.0, -2.0, 0.5];
    field.set_body_air(vec![((ForceId(FLOW), BodyId(7)), air)]);
    let probe = Probe {
        id: BodyId(7),
        com: [0.0; 3],
        origin: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        linear: [0.0; 3],
        angular: [0.0; 3],
        mass: 3.0,
    };
    let push = field.pushes(&[probe], 2, 1.0, 0.01)[0];
    for (got, want) in push.linear.iter().zip(air) {
        assert!((got - want).abs() < 1e-5, "{push:?}");
    }
    let other = Probe {
        id: BodyId(8),
        ..probe
    };
    assert!(
        field.pushes(&[other], 2, 1.0, 0.01)[0].is_zero(),
        "a body with no air read: nothing"
    );
}

#[test]
fn cloth_is_blown_along() {
    use crate::cloth_tests::{CLOTH, cloth, grid};
    let (points, triangles) = grid(5, 0.3, [0.0, 0.9, 0.0], false);
    let start = mean_x(&points);
    let mut setup = crate::cloth_tests::scene(ClothDesc::new(ClothId(CLOTH), points, triangles), 8);
    setup.smokes.push(tunnel());
    let (with, without) = both(setup, 8);
    let blown = mean_x(&cloth(&with, 8).positions);
    let fell = mean_x(&cloth(&without, 8).positions);
    assert!(blown > start + 0.2, "blown along +X: {blown}");
    assert!(
        (fell - start).abs() < 0.01,
        "without the force it falls straight: {fell}"
    );
}

#[test]
fn bodies_are_blown_along_by_the_air_around_them() {
    let mut setup = falling_cubes(0, 10);
    setup.smokes.push(tunnel());
    // Weightless, so only the air moves it.
    setup.settings.gravity = [0.0; 3];
    setup
        .bodies
        .push(body(CUBE, BodyKind::Dynamic, [0.0, 0.6, 0.0]));
    setup.colliders.push(collider(
        BodyId(CUBE),
        ColliderShape::Box {
            half_extents: [0.1; 3],
        },
    ));
    assert!(setup.smokes[0].collide, "the air goes round the cube");
    let (with, without) = both(setup, 10);
    let x = |sim: &Simulation| {
        sim.frame(10)
            .unwrap()
            .state
            .body(BodyId(CUBE))
            .unwrap()
            .pose
            .position[0]
    };
    assert!(x(&with) > 0.2, "blown along +X: {}", x(&with));
    assert!(x(&without).abs() < 1e-4, "without the force it stays");
}

#[test]
fn material_and_liquid_are_blown_along() {
    let material = {
        use crate::mpm_tests::{block, points, scene, slab};
        let desc = slab(
            MpmMaterial::sand(),
            block([-0.1, 0.0, -0.1], [0.1, 0.1, 0.1]),
        );
        let mut setup = scene(desc, 8);
        setup.smokes.push(tunnel());
        let (with, without) = both(setup, 8);
        (
            mean_x(&points(&with, 8).positions),
            mean_x(&points(&without, 8).positions),
        )
    };
    assert!(material.0 > material.1 + 0.02, "sand: {material:?}");
    let liquid = {
        use crate::flip_tests::{dam, liquid, scene};
        let mut setup = scene(dam(), 6);
        setup.smokes.push(tunnel());
        let (with, without) = both(setup, 6);
        (
            mean_x(&liquid(&with, 6).positions),
            mean_x(&liquid(&without, 6).positions),
        )
    };
    assert!(liquid.0 > liquid.1 + 0.01, "water: {liquid:?}");
}

#[test]
fn a_resumed_run_is_blown_the_same() {
    let spots = [[0.0, 0.7, 0.0], [0.3, 0.2, 0.4]];
    let mut setup = falling_cubes(0, 10);
    setup.smokes.push(tunnel());
    setup.particles.push(particles(&spots, 0.5));
    setup
        .bodies
        .push(body(CUBE, BodyKind::Dynamic, [-0.4, 0.6, 0.0]));
    setup.colliders.push(collider(
        BodyId(CUBE),
        ColliderShape::Box {
            half_extents: [0.1; 3],
        },
    ));
    setup.forces.push(flow(8.0));
    setup.settings.checkpoint_interval = 4;
    let straight = run(setup.clone(), 10);
    let path = scratch("flow-force").join("f.opsim");
    let half = run(setup.clone(), 5);
    half.save(&path, 1).unwrap();
    let mut resumed = Simulation::load(&path, 1, setup).unwrap();
    resumed
        .advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    let (a, b) = (straight.frame(10).unwrap(), resumed.frame(10).unwrap());
    assert_eq!(a.state.particles, b.state.particles);
    assert_eq!(a.state.body(BodyId(CUBE)), b.state.body(BodyId(CUBE)));
}

#[test]
fn a_flow_force_reading_a_missing_domain_is_refused() {
    let mut setup = falling_cubes(1, 3);
    setup.forces.push(flow(5.0));
    let err = Simulation::new(setup).err().expect("refused").to_string();
    assert!(err.contains("smoke domain 900"), "{err}");
}
