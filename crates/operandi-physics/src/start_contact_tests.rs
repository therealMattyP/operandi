//! Contacts at the start of a run: a body placed exactly on the floor
//! rests on it, and a body that starts asleep holds still on what it rests
//! on until something hits it, at any size; a resumed run agrees with a
//! straight one.

use std::f32::consts::{PI, TAU};
use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

/// Side of the small cube, m: the size of a grain of popcorn.
const SMALL: f32 = 0.004;
/// Half sizes of a corn kernel, m: a small round body.
const KERNEL: [f32; 3] = [0.0032, 0.0017, 0.0028];
/// Side of the cube that gets hit, m.
const CUBE: f32 = 0.05;
/// How far a sleeping body may drift, m (none at all is expected).
const STILL: f32 = 1.0e-6;
/// How far a small body resting on the floor settles into it, m.
const SETTLE: f32 = 2.0e-4;
/// How far a round body placed exactly on the floor may sink at first, m:
/// Rapier finds no contact for a vertex exactly on a face, so the body
/// falls for one substep (0.5 mm at 4 substeps of a 24 fps frame) before
/// the floor holds it.
const FIRST_SUBSTEP: f32 = 6.0e-4;
/// From this frame on a round body placed on the floor is back at rest.
const BACK_AT_REST: i32 = 6;
/// How far a body a hand wide may dip into the floor it starts on, m.
const DIP: f32 = 0.001;
/// How close a woken body comes back to rest where it should, m.
const REST: f32 = 0.002;
/// How far the hit may push a body into the floor for a moment, m: far
/// less than the cube, which the lost contact let fall right through.
const DENT: f32 = 0.006;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

/// A cube of side `side` whose bottom is at y = `bottom`.
fn cube(id: u64, side: f32, bottom: f32, asleep: bool) -> (BodyDesc, ColliderDesc) {
    let mut cube = body(id, BodyKind::Dynamic, [0.0, bottom + 0.5 * side, 0.0]);
    cube.start_asleep = asleep;
    let shape = ColliderShape::Box {
        half_extents: [0.5 * side; 3],
    };
    (cube, collider(BodyId(id), shape))
}

/// A round hull (an ellipsoid of `half` sizes, by rings) whose lowest
/// point is exactly on y = 0, at `x`, `z`.
fn round(id: u64, half: [f32; 3], [x, z]: [f32; 2], asleep: bool) -> (BodyDesc, ColliderDesc) {
    let mut round = body(id, BodyKind::Dynamic, [x, half[1], z]);
    round.start_asleep = asleep;
    let mut points = Vec::new();
    for ring in 0..=8 {
        for side in 0..12 {
            let (t, a) = (PI * ring as f32 / 8.0, TAU * side as f32 / 12.0);
            let u = [t.sin() * a.cos(), t.cos(), t.sin() * a.sin()];
            points.push([0, 1, 2].map(|i| half[i] * u[i]));
        }
    }
    (
        round,
        collider(BodyId(id), ColliderShape::ConvexHull { points }),
    )
}

/// A static floor `thickness` thick and `width` wide whose top is at
/// y = 0.
fn floor(thickness: f32, width: f32) -> (BodyDesc, ColliderDesc) {
    let floor = body(GROUND_ID.0, BodyKind::Static, [0.0, -0.5 * thickness, 0.0]);
    let shape = ColliderShape::Box {
        half_extents: [0.5 * width, 0.5 * thickness, 0.5 * width],
    };
    (floor, collider(GROUND_ID, shape))
}

fn scene(parts: Vec<(BodyDesc, ColliderDesc)>, frame_end: i32) -> SimSetup {
    let mut setup = falling_cubes(0, frame_end);
    (setup.bodies, setup.colliders) = parts.into_iter().unzip();
    setup
}

fn y_of(sim: &Simulation, frame: i32, id: u64) -> (f32, bool) {
    let state = sim.frame(frame).unwrap().state;
    let body = state.body(BodyId(id)).unwrap();
    (body.pose.position[1], body.asleep)
}

/// Whether a small body placed on the floor is `off` (m) from where it
/// rests as it may be at `frame`.
fn on_the_floor(frame: i32, off: f32) -> bool {
    let sink = if frame < BACK_AT_REST {
        FIRST_SUBSTEP
    } else {
        SETTLE
    };
    off.abs() < sink
}

both_solvers! {
    // Rapier keeps a pair's contacts until the pair has moved 5 cm, and a
    // vertex exactly on a face gives none at first: a kernel placed exactly
    // on an 8 mm pan used to fall through it.
    fn a_round_body_placed_exactly_on_a_thin_floor_stays_on_it() {
        let setup = scene(vec![floor(2.0 * SMALL, 0.2), round(100, KERNEL, [0.0; 2], false)], 24);
        let sim = run(setup, 24);
        for frame in 1..=24 {
            let (y, _) = y_of(&sim, frame, 100);
            assert!(on_the_floor(frame, y - KERNEL[1]), "frame {frame}: y {y}");
        }
    }

    // The same at a hand's width used to dip 3.4 cm into the floor.
    fn a_round_body_placed_exactly_on_the_floor_barely_dips() {
        let half = KERNEL.map(|v| 50.0 * v);
        let sim = run(scene(vec![floor(0.2, 4.0), round(100, half, [0.0; 2], false)], 24), 24);
        for frame in 1..=24 {
            let (y, _) = y_of(&sim, frame, 100);
            assert!(y > half[1] - DIP, "frame {frame}: y {y}");
        }
    }

    // Rapier used to lose the floor contact of a body that went in asleep:
    // a frame of free fall (9 mm) took a 4 mm body right through an 8 mm
    // floor (rapier_sleep.rs).
    fn a_small_body_that_starts_asleep_stays_on_a_thin_floor() {
        let setup = scene(vec![floor(2.0 * SMALL, 0.4), cube(100, SMALL, 0.0, true)], 24);
        let sim = run(setup, 24);
        for frame in 1..=24 {
            let (y, asleep) = y_of(&sim, frame, 100);
            assert!((y - 0.5 * SMALL).abs() < STILL, "frame {frame}: y {y}");
            assert!(asleep, "frame {frame}: woke with nothing touching it");
        }
    }

    // Rapier sleeps whole islands, and its islands link bodies up to 2 cm
    // apart: kernels that start asleep around an awake one used to be left
    // half asleep, moved by gravity but no longer held by the pan.
    fn bodies_that_start_asleep_around_an_awake_one_stay_on_a_thin_floor() {
        let mut parts = vec![floor(2.0 * SMALL, 0.2), round(100, KERNEL, [0.0; 2], false)];
        for (id, at) in [(101, [-0.013, -0.006]), (102, [0.012, 0.007])] {
            parts.push(round(id, KERNEL, at, true));
        }
        let sim = run(scene(parts, 24), 24);
        for frame in 1..=24 {
            for id in [100, 101, 102] {
                let (y, _) = y_of(&sim, frame, id);
                assert!(on_the_floor(frame, y - KERNEL[1]), "frame {frame}: {id} at {y}");
            }
        }
    }

    fn a_body_that_starts_asleep_holds_still_until_hit_then_rests_again() {
        let low = cube(100, CUBE, 0.0, true);
        let high = cube(101, CUBE, 3.0 * CUBE, false);
        let sim = run(scene(vec![floor(CUBE, 0.4), low, high], 48), 48);
        let (start, _) = y_of(&sim, 1, 100);
        let mut woke = false;
        for frame in 1..=48 {
            let (y, asleep) = y_of(&sim, frame, 100);
            woke |= !asleep;
            if !woke {
                assert!((y - start).abs() < STILL, "frame {frame}: moved asleep");
            }
            assert!(y > 0.5 * CUBE - DENT, "frame {frame}: sank to {y}");
        }
        assert!(woke, "the falling cube never woke it");
        let (y, _) = y_of(&sim, 48, 100);
        let (top, _) = y_of(&sim, 48, 101);
        assert!((y - 0.5 * CUBE).abs() < REST, "rests at {y}");
        assert!((top - 1.5 * CUBE).abs() < REST, "the other rests at {top}");
    }

    fn a_resumed_run_with_sleeping_bodies_matches_a_straight_one() {
        let setup = || {
            let low = cube(100, SMALL, 0.0, true);
            let high = cube(101, SMALL, 2.0 * SMALL, false);
            scene(vec![floor(2.0 * SMALL, 0.4), low, high], 24)
        };
        let straight = run(setup(), 24);
        // The loaded run carries on from a restored world, not a fresh one.
        let name = format!("{}.opsim", straight.solver_name());
        let path = scratch("start-contact").join(name);
        run(setup(), 17).save(&path, 1).unwrap();
        let mut resumed = Simulation::load(&path, 1, setup()).unwrap();
        resumed
            .advance_to(24, &AtomicBool::new(false), |_| {})
            .unwrap();
        for frame in 1..=24 {
            assert_eq!(
                straight.frame(frame).unwrap().state,
                resumed.frame(frame).unwrap().state,
                "frame {frame}"
            );
        }
    }
}
