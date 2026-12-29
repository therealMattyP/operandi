//! Tests that need a scene of their own. The shared behaviour tests
//! (resting, free fall, resume, cancel, stale frames, kinematics, mass,
//! groups, sleep, mesh shapes, the cache file) run on both solvers through
//! `test_scenes::both_solvers`; these add what AVBD is chosen for (tall
//! stacks, heavy on light), friction, and the cross-machine fingerprint.

use std::sync::atomic::AtomicBool;

use crate::test_scenes::*;
use crate::*;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn pose_of(sim: &Simulation, frame: i32, id: u64) -> Pose {
    sim.frame(frame)
        .unwrap()
        .state
        .body(BodyId(id))
        .unwrap()
        .pose
}

/// A ground and `count` unit cubes stacked straight up, 1 mm apart.
fn straight_stack(count: u64, frame_end: i32) -> SimSetup {
    let mut setup = falling_cubes(0, frame_end);
    for i in 0..count {
        let id = 100 + i;
        let y = 0.5 + 1.001 * i as f32;
        setup
            .bodies
            .push(body(id, BodyKind::Dynamic, [0.0, y, 0.0]));
        let shape = ColliderShape::Box {
            half_extents: [0.5; 3],
        };
        setup.colliders.push(collider(BodyId(id), shape));
    }
    setup
}

/// FNV-1a over the bits of every pose and velocity of every frame.
fn fingerprint(sim: &Simulation, to: i32) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for frame in sim.setup().settings.frame_start..=to {
        for b in &sim.frame(frame).unwrap().state.bodies {
            let p = b.pose;
            let v = b.velocity;
            let numbers = p
                .position
                .iter()
                .chain(&p.rotation)
                .chain(&v.linear)
                .chain(&v.angular);
            for n in numbers {
                for byte in n.to_bits().to_le_bytes() {
                    hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
                }
            }
        }
    }
    hash
}

both_solvers! {
    fn a_tall_stack_stands() {
        let sim = run(straight_stack(8, 120), 120);
        let top = pose_of(&sim, 120, 107).position;
        assert!(top[0].abs() < 0.05 && top[2].abs() < 0.05, "top drifted to {top:?}");
        assert!((top[1] - 7.5).abs() < 0.05, "top at {}", top[1]);
    }

    fn friction_holds_a_box_on_a_slope_or_lets_it_slide() {
        let slide = |friction: f32| {
            let sim = run(on_a_slope(friction), 48);
            let a = pose_of(&sim, 1, 100).position;
            let b = pose_of(&sim, 48, 100).position;
            let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        };
        // tan 20° is about 0.36.
        let held = slide(0.8);
        let slid = slide(0.05);
        assert!(held < 0.05, "a grippy box moved {held} m");
        assert!(slid > 1.0, "a slippery box moved only {slid} m");
    }

    fn a_bouncy_ball_bounces_and_a_dead_one_does_not() {
        // A 0.5 m ball dropped from 2.5 m; with bounce 0.8 it should come
        // back up about 0.8² of the way (1.6 m), less what the solver loses
        // (measured: AVBD 1.55 m, Rapier 1.0 m).
        let rebound = |bounce: f32| {
            let mut setup = falling_cubes(0, 60);
            setup.colliders[0].restitution = bounce;
            setup.bodies.push(body(100, BodyKind::Dynamic, [0.0, 3.0, 0.0]));
            let mut ball = collider(BodyId(100), ColliderShape::Sphere { radius: 0.5 });
            ball.restitution = bounce;
            setup.colliders.push(ball);
            let sim = run(setup, 60);
            let heights: Vec<f32> = (1..=60).map(|f| pose_of(&sim, f, 100).position[1] - 0.5).collect();
            let low = (0..heights.len())
                .min_by(|&i, &j| heights[i].total_cmp(&heights[j]))
                .unwrap();
            heights[low..].iter().copied().fold(0.0, f32::max)
        };
        let bouncy = rebound(0.8);
        let dead = rebound(0.0);
        assert!((0.9..2.0).contains(&bouncy), "the bouncy ball came back {bouncy} m");
        assert!(dead < 0.05, "the dead ball came back {dead} m");
    }

    fn a_rolling_ball_stays_on_the_ground() {
        // A 3 cm ball sent off at 1 m/s: it slides, starts to roll, and
        // must stay on the ground (AVBD once read the turn as the contact
        // opening and let it sink through the floor).
        let mut setup = falling_cubes(0, 48);
        let mut ball = body(100, BodyKind::Dynamic, [0.0, 0.03, 0.0]);
        ball.mass = MassSpec::Density(100.0);
        ball.start_velocity.linear = [1.0, 0.0, 0.0];
        setup.bodies.push(ball);
        setup
            .colliders
            .push(collider(BodyId(100), ColliderShape::Sphere { radius: 0.03 }));
        let sim = run(setup, 48);
        for frame in 1..=48 {
            let y = pose_of(&sim, frame, 100).position[1];
            assert!((y - 0.03).abs() < 0.003, "frame {frame}: the ball is at {y}");
        }
        let x = pose_of(&sim, 48, 100).position[0];
        assert!(x > 0.8, "the ball stopped at {x}");
    }

    fn a_toppling_column_of_balls_lands_on_the_ground() {
        // Six light balls stacked a little askew topple over; every one ends
        // up resting on the ground, none in or under it.
        let mut setup = falling_cubes(0, 48);
        for n in 0..6u64 {
            let at = [0.015 * n as f32, 0.031 + 0.0605 * n as f32, 0.0];
            let mut ball = body(100 + n, BodyKind::Dynamic, at);
            ball.mass = MassSpec::Density(100.0);
            setup.bodies.push(ball);
            let shape = ColliderShape::Sphere { radius: 0.03 };
            setup.colliders.push(collider(BodyId(100 + n), shape));
        }
        let sim = run(setup, 48);
        for n in 0..6 {
            let y = pose_of(&sim, 48, 100 + n).position[1];
            assert!(y > 0.025, "ball {n} sank to {y}");
        }
    }

    fn a_stack_of_bricks_does_not_sink_into_itself() {
        // Twelve 7 cm bricks stacked exactly touching. AVBD let each one
        // sink about g·h² into the one below before its contacts stiffened,
        // and the stack fell asleep 8 mm short, whatever the bricks' size.
        let half = [0.12, 0.035, 0.0575];
        let mut setup = falling_cubes(0, 24);
        for n in 0..12u64 {
            let at = [0.0, half[1] * (2 * n + 1) as f32, 0.0];
            let mut brick = body(100 + n, BodyKind::Dynamic, at);
            brick.mass = MassSpec::Density(1900.0);
            setup.bodies.push(brick);
            let shape = ColliderShape::Box { half_extents: half };
            setup.colliders.push(collider(BodyId(100 + n), shape));
        }
        let sim = run(setup, 24);
        let top = pose_of(&sim, 24, 111).position[1];
        let sank = half[1] * 23.0 - top;
        // Rapier's contacts are soft springs (30 Hz by default), so its
        // stack still settles about 4 mm a brick. That is Rapier's own
        // tuning, kept on purpose; this only guards it from getting worse.
        let most = match sim.setup().settings.method {
            SolverMethod::Avbd => 0.002,
            _ => 0.06,
        };
        assert!(sank < most, "the top brick sank {sank} m");
    }

    fn the_results_are_the_same_on_every_machine() {
        // Pinned on an Apple-silicon Mac; Linux and Windows CI check the
        // same bits. A change here means the solver's maths changed (or,
        // for Rapier, its version): re-pin only on purpose.
        let sim = run(mixed_shapes(48), 48);
        let expected = match sim.setup().settings.method {
            SolverMethod::Avbd => PINNED_AVBD,
            _ => PINNED_RAPIER,
        };
        assert_eq!(fingerprint(&sim, 48), expected, "{:#x}", fingerprint(&sim, 48));
    }
}

/// AVBD only: Rapier lets the light cube sink 8 cm into the ground here
/// (what this solver is for).
#[test]
fn a_heavy_box_rests_on_a_light_one() {
    // A 0.5 m cube of 10 kg under a 2 m box of 80 t: 8000 to 1.
    let mut setup = falling_cubes(0, 72);
    setup.settings.method = SolverMethod::Avbd;
    let mut light = body(100, BodyKind::Dynamic, [0.0, 0.25, 0.0]);
    light.mass = MassSpec::Mass(10.0);
    let mut heavy = body(101, BodyKind::Dynamic, [0.0, 1.51, 0.0]);
    heavy.mass = MassSpec::Mass(80_000.0);
    setup.bodies.extend([light, heavy]);
    let small = ColliderShape::Box {
        half_extents: [0.25; 3],
    };
    let big = ColliderShape::Box {
        half_extents: [1.0; 3],
    };
    setup.colliders.push(collider(BodyId(100), small));
    setup.colliders.push(collider(BodyId(101), big));
    let sim = run(setup, 72);
    let light = pose_of(&sim, 72, 100).position[1];
    let heavy = pose_of(&sim, 72, 101).position[1];
    assert!((light - 0.25).abs() < 0.03, "the light cube is at {light}");
    assert!((heavy - 1.5).abs() < 0.06, "the heavy box is at {heavy}");
}

/// AVBD only: Newton's cradle. Five steel balls hang 0.1 mm apart and
/// the first swings in from 30°: the swing must pass through the still
/// middle balls to the last one. (Rapier's simultaneous contact solve
/// moves the middle balls off with it at any substep count.)
#[test]
fn newtons_cradle_passes_the_swing_through() {
    let (radius, length, pivot_y) = (0.02_f32, 0.2_f32, 0.3_f32);
    let rest_x = |i: u64| (i as f32 - 2.0) * (2.0 * radius + 1.0e-4);
    let mut setup = falling_cubes(0, 13);
    setup.settings.method = SolverMethod::Avbd;
    setup.bodies.clear();
    setup.colliders.clear();
    // sin and cos of 30°, written out so no machine's sin() is used.
    let (sin30, cos30) = (0.5_f32, 0.866_025_4_f32);
    for i in 0..5 {
        let (dx, dy) = if i == 0 {
            (-length * sin30, length * (1.0 - cos30))
        } else {
            (0.0, 0.0)
        };
        let at = [rest_x(i) + dx, pivot_y - length + dy, 0.0];
        let mut ball = body(10 + i, BodyKind::Dynamic, at);
        ball.mass = MassSpec::Density(7800.0);
        ball.may_sleep = false;
        setup.bodies.push(ball);
        let mut c = collider(BodyId(10 + i), ColliderShape::Sphere { radius });
        c.friction = 0.0;
        c.restitution = 0.98;
        setup.colliders.push(c);
        setup.constraints.push(ConstraintDesc {
            id: ConstraintId(10 + i),
            body_a: BodyId(10 + i),
            body_b: None,
            frame: Pose::at([rest_x(i), pivot_y, 0.0]),
            kind: ConstraintKind::Ball,
            break_force: None,
            break_torque: None,
            collide_connected: false,
            follows: None,
        });
    }
    let start = length * (1.0 - cos30);
    let sim = run(setup, 13);
    let (mut rise, mut middle) = (0.0_f32, 0.0_f32);
    for frame in 1..=13 {
        rise = rise.max(pose_of(&sim, frame, 14).position[1] - (pivot_y - length));
        for i in 1..4 {
            let x = pose_of(&sim, frame, 10 + i).position[0];
            middle = middle.max((x - rest_x(i)).abs());
        }
    }
    assert!(middle < 0.003, "the middle balls swung {middle} m");
    assert!(
        rise > 0.55 * start,
        "the last ball rose {rise} m of {start} m"
    );
}

/// The fingerprints of `mixed_shapes(48)` on each solver.
const PINNED_RAPIER: u64 = 0x1c43_a351_2bd7_311b;
const PINNED_AVBD: u64 = 0x949f_b7f7_357d_43f9;

/// A static ramp tilted 20° about z and a unit cube resting on it.
fn on_a_slope(friction: f32) -> SimSetup {
    // sin and cos of 10° and 20°, written out so no machine's sin() is used.
    const SIN_HALF: f32 = 0.173_648_18;
    const COS_HALF: f32 = 0.984_807_7;
    const SIN: f32 = 0.342_020_15;
    const COS: f32 = 0.939_692_6;
    let tilt = [0.0, 0.0, SIN_HALF, COS_HALF];
    let mut setup = falling_cubes(0, 48);
    setup.bodies.clear();
    setup.colliders.clear();
    let mut ramp = body(1, BodyKind::Static, [0.0; 3]);
    ramp.start_pose.rotation = tilt;
    let mut ramp_collider = collider(
        BodyId(1),
        ColliderShape::Box {
            half_extents: [6.0, 0.5, 2.0],
        },
    );
    ramp_collider.friction = friction;
    // The ramp's top face normal is (-sin, cos, 0); the cube sits on it.
    let up = 1.0005;
    let mut cube = body(100, BodyKind::Dynamic, [-SIN * up, COS * up, 0.0]);
    cube.start_pose.rotation = tilt;
    let mut cube_collider = collider(
        BodyId(100),
        ColliderShape::Box {
            half_extents: [0.5; 3],
        },
    );
    cube_collider.friction = friction;
    setup.bodies.extend([ramp, cube]);
    setup.colliders.extend([ramp_collider, cube_collider]);
    setup
}

#[test]
fn the_solver_choice_is_part_of_the_setup_hash_only_when_set() {
    let rapier = falling_cubes(1, 10);
    let mut avbd = rapier.clone();
    avbd.settings.method = SolverMethod::Avbd;
    assert_ne!(rapier.setup_hash(), avbd.setup_hash());
    let json = serde_json::to_string(&rapier).unwrap();
    assert!(
        !json.contains("method"),
        "the default stays out: old hashes hold"
    );
    let back: SimSetup = serde_json::from_str(&serde_json::to_string(&avbd).unwrap()).unwrap();
    assert_eq!(back.settings.method, SolverMethod::Avbd);
}

#[test]
fn each_solver_names_itself_in_the_cache() {
    let mut setup = falling_cubes(1, 10);
    assert_eq!(
        Simulation::new(setup.clone()).unwrap().solver_name(),
        "rapier"
    );
    setup.settings.method = SolverMethod::Avbd;
    assert_eq!(Simulation::new(setup).unwrap().solver_name(), "avbd");
}
