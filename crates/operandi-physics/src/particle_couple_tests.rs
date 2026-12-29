//! Particles pushing rigid bodies (`particle_couple.rs`).

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const SYSTEM: u64 = 100;
const BOX: BodyId = BodyId(500);
/// The box's side, metres.
const SIDE: f32 = 0.4;
/// One second at 24 frames per second.
const SECOND: i32 = 25;
/// Particles in the burst, each of `MASS` kg at `SPEED` m/s.
const COUNT: u32 = 60;
const MASS: f32 = 0.05;
const SPEED: f32 = 4.0;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn the_box(sim: &Simulation, frame: i32) -> BodyState {
    *sim.frame(frame).unwrap().state.body(BOX).unwrap()
}

fn particles(sim: &Simulation, frame: i32) -> ParticleFrame {
    sim.frame(frame).unwrap().state.particles[0].clone()
}

/// No gravity, a box of `density` floating at the origin, and a burst of
/// particles shot at it along +x from 0.8 m off on frame 2.
fn shot_at_the_box(density: f32, frames: i32) -> SimSetup {
    let mut b = body(BOX.0, BodyKind::Dynamic, [0.0; 3]);
    b.mass = MassSpec::Density(density);
    b.may_sleep = false;
    let shape = ColliderShape::Box {
        half_extents: [0.5 * SIDE; 3],
    };
    let half = std::f32::consts::FRAC_1_SQRT_2;
    // The emitter's up (+y) turned onto +x.
    let frame = Pose {
        position: [-0.8, 0.0, 0.0],
        rotation: [0.0, 0.0, -half, half],
    };
    let mut e = EmitterDesc::new(EmitterId(1), frame, 2, 2);
    e.rate = 0.0;
    e.burst = COUNT;
    e.speed = SPEED;
    e.speed_random = 0.0;
    e.spread = 0.1;
    e.lifetime = 0.0;
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.emitters.push(e);
    system.radius = 0.03;
    system.mass = MASS;
    system.drag = 0.0;
    system.bounce = 0.2;
    system.roll = false;
    system.push_bodies = true;
    let mut settings = settings(frames);
    settings.gravity = [0.0; 3];
    SimSetup {
        settings,
        bodies: vec![b],
        colliders: vec![collider(BOX, shape)],
        kinematic_tracks: Vec::new(),
        constraints: Vec::new(),
        constraint_tracks: Vec::new(),
        flips: Vec::new(),
        forces: Vec::new(),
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
    }
}

/// The particles' summed momentum along x.
fn momentum_x(p: &ParticleFrame) -> f32 {
    p.velocities.iter().map(|v| MASS * v[0]).sum()
}

both_solvers! {
    fn particles_shot_at_a_floating_box_push_it_along() {
        let sim = run(shot_at_the_box(100.0, SECOND), SECOND);
        let b = the_box(&sim, SECOND);
        assert!(b.pose.position[0] > 0.02, "the box moved {:?}", b.pose.position);
        assert!(b.velocity.linear[0] > 0.05, "it moves on: {:?}", b.velocity.linear);
        // Momentum is kept: what the box has, the particles lost.
        let mass = 100.0 * SIDE.powi(3);
        let given = COUNT as f32 * MASS * SPEED;
        let body = mass * b.velocity.linear[0];
        let left = momentum_x(&particles(&sim, SECOND));
        assert!(
            (body + left - given).abs() < 0.1 * given,
            "the box {body} and the particles {left} of {given} kg m/s"
        );
    }

    fn without_push_bodies_the_box_is_left_alone() {
        let mut setup = shot_at_the_box(100.0, SECOND);
        setup.particles[0].push_bodies = false;
        let sim = run(setup, SECOND);
        assert_eq!(the_box(&sim, SECOND).pose.position, [0.0; 3]);
    }

    fn a_light_box_is_carried_no_faster_than_the_particles() {
        // 64 g of box against 3 kg of particles.
        let sim = run(shot_at_the_box(1.0, SECOND), SECOND);
        for f in 1..=SECOND {
            let v = the_box(&sim, f).velocity.linear;
            let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            assert!(speed <= 1.1 * SPEED, "frame {f}: the box at {speed} m/s");
        }
        assert!(the_box(&sim, SECOND).pose.position[0] > 0.5, "it is carried off");
    }
}

#[test]
fn a_box_resting_on_the_ground_under_particles_stays_put() {
    // Particles rained on a box on the ground: it carries them and the
    // ground holds it.
    let mut setup = shot_at_the_box(200.0, 3 * SECOND);
    setup.settings.gravity = EARTH_GRAVITY;
    let (ground_body, ground_collider) = ground();
    setup.bodies.insert(0, ground_body);
    setup.colliders.insert(0, ground_collider);
    setup.bodies[1].start_pose = Pose::at([0.0, 0.5 * SIDE, 0.0]);
    let e = &mut setup.particles[0].emitters[0];
    e.frame = Pose::at([0.0, 1.0, 0.0]);
    e.speed = 0.0;
    e.spread = 0.0;
    let sim = run(setup, 3 * SECOND);
    let p = the_box(&sim, 3 * SECOND).pose.position;
    let slid = (p[0] * p[0] + p[2] * p[2]).sqrt();
    assert!(slid < 0.02, "the box slid {slid} m");
    assert!((p[1] - 0.5 * SIDE).abs() < 0.02, "it stands at {}", p[1]);
}

#[test]
fn pushing_gives_the_same_frames_and_a_resume_matches() {
    let setup = shot_at_the_box(100.0, 2 * SECOND);
    let straight = run(setup.clone(), 2 * SECOND);
    let again = run(setup.clone(), 2 * SECOND);
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = scratch("particle-push-resume").join("p.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(2 * SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [3, SECOND + 1, 2 * SECOND] {
        let a = (particles(&straight, f), the_box(&straight, f));
        assert_eq!(a, (particles(&again, f), the_box(&again, f)), "frame {f}");
        if f > SECOND {
            assert_eq!(
                a,
                (particles(&loaded, f), the_box(&loaded, f)),
                "frame {f} after a resume"
            );
        }
    }
}
