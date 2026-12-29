//! A body's own damping and share of gravity (`BodyDesc::linear_damping`,
//! `angular_damping`, `gravity_scale`) on both solvers.

use std::sync::atomic::AtomicBool;

use crate::test_scenes::*;
use crate::*;

const FRAMES: i32 = 24;
const BALL: BodyId = BodyId(100);

/// One ball high in the air, no ground, moving along x at 2 m/s and
/// spinning at 2 rad/s about y.
fn ball(set: impl FnOnce(&mut BodyDesc)) -> SimSetup {
    let mut setup = falling_cubes(0, FRAMES);
    let mut b = body(BALL.0, BodyKind::Dynamic, [0.0, 100.0, 0.0]);
    b.start_velocity.linear = [2.0, 0.0, 0.0];
    b.start_velocity.angular = [0.0, 2.0, 0.0];
    b.may_sleep = false;
    set(&mut b);
    setup.bodies.push(b);
    setup
        .colliders
        .push(collider(BALL, ColliderShape::Sphere { radius: 0.5 }));
    setup
}

fn run(setup: SimSetup) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(FRAMES, &AtomicBool::new(false), |_| {})
        .unwrap();
    sim
}

fn at_end(sim: &Simulation) -> (Vec3, Vec3) {
    let state = &sim.frame(FRAMES).unwrap().state;
    let b = state.body(BALL).unwrap();
    (b.pose.position, b.velocity.angular)
}

both_solvers! {
    fn damping_slows_motion_and_spin() {
        let (free, free_spin) = at_end(&run(ball(|_| {})));
        let (damped, damped_spin) = at_end(&run(ball(|b| {
            b.linear_damping = 2.0;
            b.angular_damping = 2.0;
        })));
        // Undamped it covers 2 m/s for 23 frames at 24 fps (about 1.9 m);
        // at 2 per second it keeps (1 - e^(-2t)) / 2 of that per second.
        assert!(free[0] > 1.8, "{free:?}");
        assert!(damped[0] < 0.7 * free[0] && damped[0] > 0.3, "{damped:?}");
        assert!(damped_spin[1] < 0.5 * free_spin[1], "{damped_spin:?} {free_spin:?}");
    }

    fn a_gravity_scale_of_zero_floats_and_a_half_falls_half_as_far() {
        let (full, _) = at_end(&run(ball(|_| {})));
        let (none, _) = at_end(&run(ball(|b| b.gravity_scale = 0.0)));
        let (half, _) = at_end(&run(ball(|b| b.gravity_scale = 0.5)));
        let drop = |p: Vec3| 100.0 - p[1];
        assert!(drop(none).abs() < 1e-3, "{none:?}");
        assert!(drop(full) > 3.0, "{full:?}");
        let ratio = drop(half) / drop(full);
        assert!((ratio - 0.5).abs() < 0.05, "{ratio}");
    }
}
