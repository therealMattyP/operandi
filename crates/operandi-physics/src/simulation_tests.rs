//! Stepping, determinism, resume, cancel and stale frames.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::test_scenes::*;
use crate::*;

/// One unit cube resting on the ground has its centre this high, metres.
const RESTING_CUBE_Y: f32 = 0.5;
/// How close a body at rest is to where it should rest, metres.
const REST_TOLERANCE: f32 = 0.02;

fn no_cancel() -> AtomicBool {
    AtomicBool::new(false)
}

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &no_cancel(), |_| {}).unwrap();
    sim
}

/// Every frame's state, for bit-for-bit comparisons.
fn states(sim: &Simulation, to: i32) -> Vec<FrameState> {
    (sim.setup().settings.frame_start..=to)
        .map(|f| sim.frame(f).unwrap().state.clone())
        .collect()
}

fn y_of(sim: &Simulation, frame: i32, id: u64) -> f32 {
    sim.frame(frame)
        .unwrap()
        .state
        .body(BodyId(id))
        .unwrap()
        .pose
        .position[1]
}

/// A kinematic paddle that slides along x over frames 1-60.
fn with_paddle(mut setup: SimSetup, shift_from: Option<i32>) -> SimSetup {
    let id = 50;
    setup
        .bodies
        .push(body(id, BodyKind::Kinematic, [-2.0, 0.3, 0.0]));
    let shape = ColliderShape::Box {
        half_extents: [0.2, 0.3, 1.0],
    };
    setup.colliders.push(collider(BodyId(id), shape));
    let poses = (1..=60)
        .map(|f| {
            let bump = if shift_from.is_some_and(|s| f >= s) {
                0.5
            } else {
                0.0
            };
            Pose::at([-2.0 + 0.05 * f as f32, 0.3 + bump, 0.0])
        })
        .collect();
    setup.kinematic_tracks.push(KinematicTrack {
        body: BodyId(id),
        first_frame: 1,
        poses,
    });
    setup
}

both_solvers! {
    fn the_start_frame_is_cached_without_stepping() {
        let sim = Simulation::new(falling_cubes(2, 48)).unwrap();
        let status = sim.cache_status();
        assert_eq!(status.at(1), FrameStatus::Valid);
        assert_eq!(status.at(2), FrameStatus::Missing);
        assert_eq!(y_of(&sim, 1, 100), 1.0);
        assert!(sim.frame(2).is_none(), "frame() never steps");
    }
}

both_solvers! {
    fn cubes_fall_and_come_to_rest_on_the_ground() {
        let sim = run(falling_cubes(1, 72), 72);
        let y = y_of(&sim, 72, 100);
        assert!(
            (y - RESTING_CUBE_Y).abs() < REST_TOLERANCE,
            "cube rests at {y}"
        );
        assert_eq!(sim.cache_status().valid_count(), 72);
    }
}

both_solvers! {
    fn free_fall_follows_gravity() {
        let sim = run(mixed_shapes(10), 7);
        // Six frames at 24 fps: a quarter second of free fall from 2 m.
        let t: f32 = 0.25;
        let expected = 2.0 - 0.5 * 9.81 * t * t;
        let y = y_of(&sim, 7, 200);
        // Semi-implicit Euler at 96 steps per second runs about 1 cm ahead.
        assert!(
            (y - expected).abs() < 0.03,
            "sphere at {y}, expected {expected}"
        );
    }
}

both_solvers! {
    fn two_runs_give_the_same_frames() {
        let a = run(falling_cubes(6, 60), 60);
        let b = run(falling_cubes(6, 60), 60);
        assert_eq!(states(&a, 60), states(&b, 60));
    }
}

both_solvers! {
    fn resuming_from_a_checkpoint_matches_a_straight_run() {
        let straight = run(with_paddle(falling_cubes(4, 60), None), 60);

        let mut sim = run(with_paddle(falling_cubes(4, 60), None), 60);
        // Change the paddle from frame 40 on, then change it back: frames from
        // 40 go stale and are re-simulated from the checkpoint at frame 31.
        sim.update_setup(with_paddle(falling_cubes(4, 60), Some(40)), 40)
            .unwrap();
        assert_eq!(sim.cache_status().at(39), FrameStatus::Valid);
        assert_eq!(sim.cache_status().at(40), FrameStatus::Stale);
        sim.advance_to(60, &no_cancel(), |_| {}).unwrap();
        sim.update_setup(with_paddle(falling_cubes(4, 60), None), 40)
            .unwrap();
        let p = sim.advance_to(60, &no_cancel(), |_| {}).unwrap();
        assert_eq!(p.done, 29, "re-stepped from the checkpoint at frame 31");
        assert_eq!(states(&sim, 60), states(&straight, 60));
    }
}

both_solvers! {
    fn a_cancelled_run_keeps_its_frames_and_carries_on_exactly() {
        let straight = run(falling_cubes(4, 60), 60);
        let mut sim = Simulation::new(falling_cubes(4, 60)).unwrap();
        let cancel = AtomicBool::new(false);
        let p = sim
            .advance_to(60, &cancel, |p| {
                if p.done == 15 {
                    cancel.store(true, Ordering::Relaxed);
                }
            })
            .unwrap();
        assert_eq!(p.outcome, Outcome::Cancelled);
        assert_eq!((p.done, p.left), (15, 44));
        let status = sim.cache_status();
        assert_eq!(status.at(16), FrameStatus::Valid);
        assert_eq!(status.at(17), FrameStatus::Missing);
        assert!(
            sim.cache.checkpoints.contains_key(&16),
            "a resume point at the cancel"
        );

        let p = sim.advance_to(60, &no_cancel(), |_| {}).unwrap();
        assert_eq!((p.done, p.outcome), (44, Outcome::Finished));
        assert_eq!(states(&sim, 60), states(&straight, 60));
    }
}

both_solvers! {
    fn advancing_to_cached_frames_steps_nothing() {
        let mut sim = run(falling_cubes(2, 30), 30);
        let p = sim.advance_to(20, &no_cancel(), |_| {}).unwrap();
        assert_eq!((p.done, p.outcome), (0, Outcome::Finished));
        let p = sim.advance_to(500, &no_cancel(), |_| {}).unwrap();
        assert_eq!(p.done, 0, "targets past the end are clamped");
    }
}

both_solvers! {
    fn a_material_change_makes_everything_stale_but_keeps_it_visible() {
        let mut sim = run(falling_cubes(2, 30), 30);
        let mut changed = falling_cubes(2, 30);
        changed.colliders[1].friction = 0.9;
        sim.update_setup(changed, 20).unwrap();
        let status = sim.cache_status();
        assert_eq!(status.at(1), FrameStatus::Valid);
        assert!((2..=30).all(|f| status.at(f) == FrameStatus::Stale));
        assert_eq!(sim.frame(10).unwrap().status, FrameStatus::Stale);
        assert_eq!(
            sim.cache.checkpoints.len(),
            1,
            "only the fresh start remains"
        );

        sim.advance_to(30, &no_cancel(), |_| {}).unwrap();
        assert_eq!(sim.cache_status().valid_count(), 30);
    }
}

both_solvers! {
    fn the_same_setup_again_changes_nothing() {
        let mut sim = run(falling_cubes(2, 30), 30);
        let mut reordered = falling_cubes(2, 30);
        reordered.bodies.reverse();
        sim.update_setup(reordered, 1).unwrap();
        assert_eq!(sim.cache_status().valid_count(), 30);
    }
}

both_solvers! {
    fn moving_the_last_frame_keeps_earlier_frames() {
        let mut sim = run(falling_cubes(2, 30), 30);
        sim.update_setup(falling_cubes(2, 20), 21).unwrap();
        assert_eq!(sim.cache_status().frames.len(), 20);
        assert_eq!(sim.cache_status().valid_count(), 20);
        assert!(sim.cache.frames.keys().all(|&f| f <= 20));

        sim.update_setup(falling_cubes(2, 40), 21).unwrap();
        assert_eq!(sim.cache_status().valid_count(), 20);
        let p = sim.advance_to(40, &no_cancel(), |_| {}).unwrap();
        assert_eq!(p.done, 29, "carried on from the checkpoint at frame 11");
    }
}

both_solvers! {
    fn a_kinematic_body_follows_its_track() {
        let sim = run(with_paddle(falling_cubes(1, 60), None), 30);
        let paddle = sim.frame(30).unwrap().state.body(BodyId(50)).unwrap().pose;
        assert!((paddle.position[0] - (-2.0 + 0.05 * 30.0)).abs() < 1e-4);
    }
}

both_solvers! {
    fn a_kinematic_body_without_a_track_holds_still() {
        let mut setup = falling_cubes(1, 24);
        setup.bodies[1].kind = BodyKind::Kinematic;
        let sim = run(setup, 24);
        assert_eq!(y_of(&sim, 24, 100), 1.0);
    }
}

both_solvers! {
    fn mass_and_the_matching_density_move_alike() {
        let by_density = run(falling_cubes(2, 40), 40);
        let mut setup = falling_cubes(2, 40);
        for body in &mut setup.bodies[1..] {
            body.mass = MassSpec::Mass(1000.0); // a 1 m³ cube at 1000 kg/m³
        }
        let by_mass = run(setup, 40);
        let a = y_of(&by_density, 40, 101);
        let b = y_of(&by_mass, 40, 101);
        assert!((a - b).abs() < 1e-3, "{a} vs {b}");
    }
}

both_solvers! {
    fn collision_groups_can_let_a_body_through() {
        let mut setup = falling_cubes(1, 48);
        // The ground is only in group 1, the cube only looks at group 2.
        setup.colliders[0].group.member = 0b01;
        setup.colliders[1].group = CollisionGroup {
            member: 0b10,
            filter: 0b10,
        };
        let sim = run(setup, 48);
        assert!(
            y_of(&sim, 48, 100) < -1.0,
            "the cube falls through the ground"
        );
    }
}

both_solvers! {
    fn a_start_velocity_throws_the_body() {
        let mut setup = mixed_shapes(10);
        setup.bodies[1].start_velocity.linear = [3.0, 0.0, 0.0];
        let sim = run(setup, 5);
        let x = sim
            .frame(5)
            .unwrap()
            .state
            .body(BodyId(200))
            .unwrap()
            .pose
            .position[0];
        assert!(x > 0.4, "moved along x to {x}");
    }
}

both_solvers! {
    fn bodies_come_to_sleep() {
        let sim = run(falling_cubes(1, 120), 120);
        let cube = sim.frame(120).unwrap().state.body(BodyId(100)).unwrap();
        assert!(cube.asleep);

        let mut awake = falling_cubes(1, 120);
        awake.bodies[1].may_sleep = false;
        let sim = run(awake, 120);
        assert!(
            !sim.frame(120)
                .unwrap()
                .state
                .body(BodyId(100))
                .unwrap()
                .asleep
        );
    }
}

both_solvers! {
    fn a_bad_setup_is_refused_everywhere() {
        let mut bad = falling_cubes(1, 10);
        bad.settings.substeps = 0;
        assert!(Simulation::new(bad.clone()).is_err());
        let mut sim = Simulation::new(falling_cubes(1, 10)).unwrap();
        assert!(sim.update_setup(bad, 1).is_err());
        assert_eq!(
            sim.cache_status().valid_count(),
            1,
            "a refused update changes nothing"
        );
    }
}

both_solvers! {
    fn a_snapshot_of_other_bodies_is_refused() {
        let a = crate::solver::new_solver(&falling_cubes(2, 10)).unwrap();
        let mut b = crate::solver::new_solver(&falling_cubes(3, 10)).unwrap();
        assert!(b.restore(&a.snapshot().unwrap()).is_err());
        assert!(b.restore(b"garbage").is_err());
    }
}

both_solvers! {
    fn a_new_first_frame_drops_frames_before_it() {
        let mut sim = run(falling_cubes(1, 30), 30);
        let mut later = falling_cubes(1, 30);
        later.settings.frame_start = 10;
        sim.update_setup(later, 10).unwrap();
        assert!(sim.cache.frames.keys().all(|&f| f >= 10));
        assert_eq!(sim.cache_status().frames.len(), 21);
    }
}

/// Core runs long simulations on a worker thread.
#[test]
fn a_simulation_can_move_to_another_thread() {
    fn needs_send<T: Send>() {}
    needs_send::<Simulation>();
}

/// A checkpoint the solver can't read (one an older build wrote, whose
/// snapshot holds less) is passed over: stepping goes on from the one
/// before it, or from the start, to the same frames (review of #862).
#[test]
fn an_unreadable_checkpoint_resumes_from_an_earlier_one() {
    let whole = run(falling_cubes(2, 40), 40);
    let mut sim = run(falling_cubes(2, 40), 40);
    let start = sim.setup().settings.frame_start;
    for (&f, snapshot) in sim.cache.checkpoints.iter_mut() {
        if f != start {
            *snapshot = vec![1, 2, 3].into();
        }
    }
    sim.cache.frames.retain(|&f, _| f < 25);
    let cache = sim.cache.clone();
    let mut sim = Simulation::new(falling_cubes(2, 40)).unwrap();
    sim.cache = cache;
    sim.advance_to(40, &no_cancel(), |_| {}).unwrap();
    assert_eq!(states(&sim, 40), states(&whole, 40));
    assert!(
        sim.cache.checkpoints.values().all(|c| c.len() != 3),
        "the unreadable ones are gone (stepping again wrote new ones)"
    );
}
