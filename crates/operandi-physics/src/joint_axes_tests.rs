//! Custom joints (joint_axes.rs) on both solvers: set up as a hinge, a
//! slider or glue they do what those do; springs on an axis settle and
//! close; several free turns keep a locked twist; a resumed run carries
//! on exactly.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_4};
use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const CUBE: u64 = 10;
const OTHER: u64 = 11;
const MOVE_X: usize = 0;
const MOVE_Y: usize = 1;
const TURN_X: usize = 3;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn state(sim: &Simulation, frame: i32, id: u64) -> BodyState {
    *sim.frame(frame).unwrap().state.body(BodyId(id)).unwrap()
}

fn length(a: Vec3) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn rotate(q: Quat, v: Vec3) -> Vec3 {
    let [x, y, z, w] = q;
    let t = [
        2.0 * (y * v[2] - z * v[1]),
        2.0 * (z * v[0] - x * v[2]),
        2.0 * (x * v[1] - y * v[0]),
    ];
    [
        v[0] + w * t[0] + (y * t[2] - z * t[1]),
        v[1] + w * t[1] + (z * t[0] - x * t[2]),
        v[2] + w * t[2] + (x * t[1] - y * t[0]),
    ]
}

/// All six axes locked but `free`, which gets `axis`.
fn axes_with(free: usize, axis: JointAxis) -> JointAxes {
    let mut axes = [JointAxis::LOCKED; 6];
    axes[free] = axis;
    axes
}

/// Gravity, a unit cube (a tonne) at `position` and a custom joint to
/// the world with `axes` in `frame`.
fn cube_on(position: Vec3, frames: i32, axes: JointAxes, frame: Pose) -> SimSetup {
    let b = body(CUBE, BodyKind::Dynamic, position);
    let c = collider(
        BodyId(CUBE),
        ColliderShape::Box {
            half_extents: [0.5; 3],
        },
    );
    SimSetup {
        settings: settings(frames),
        bodies: vec![b],
        colliders: vec![c],
        kinematic_tracks: Vec::new(),
        constraint_tracks: Vec::new(),
        constraints: vec![ConstraintDesc {
            id: ConstraintId(1),
            body_a: BodyId(CUBE),
            body_b: None,
            frame,
            kind: ConstraintKind::Custom { axes },
            break_force: None,
            break_torque: None,
            collide_connected: false,
            follows: None,
        }],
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
    }
}

/// A frame whose X axis points along world Z (−90° about Y).
fn x_along_z(position: Vec3) -> Pose {
    Pose {
        position,
        rotation: [0.0, -FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2],
    }
}

/// A frame whose X axis points along world Y (90° about Z).
fn x_along_y(position: Vec3) -> Pose {
    Pose {
        position,
        rotation: [0.0, 0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2],
    }
}

both_solvers! {
    fn a_custom_joint_with_one_free_turn_is_a_hinge() {
        // A door on a vertical axis along its edge, pushed and spun about
        // every axis: it swings about y and nothing else.
        let start = [0.5, 0.0, 0.0];
        let mut setup = cube_on(start, 36, axes_with(TURN_X, JointAxis::FREE), x_along_y([0.0; 3]));
        setup.settings.gravity = [0.0; 3];
        setup.bodies[0].start_velocity = Velocity {
            linear: [0.0, 0.0, 1.0],
            angular: [0.5, 0.0, 0.5],
        };
        let sim = run(setup, 36);
        for frame in [12, 24, 36] {
            let s = state(&sim, frame, CUBE);
            let up = rotate(s.pose.rotation, [0.0, 1.0, 0.0]);
            assert!(up[1] > 0.99, "frame {frame}: the axis tilted to {up:?}");
            let edge = rotate(s.pose.rotation, [-0.5, 0.0, 0.0]);
            let at = [s.pose.position[0] + edge[0], s.pose.position[1] + edge[1], s.pose.position[2] + edge[2]];
            assert!(length(at) < 0.02, "frame {frame}: the edge left its place: {at:?}");
        }
        let turned = rotate(state(&sim, 36, CUBE).pose.rotation, [1.0, 0.0, 0.0]);
        assert!(turned[2].abs() > 0.3, "it swung: {turned:?}");
    }

    fn a_limited_turn_stops_at_its_limit() {
        // A plank hinged at one end about z falls; it turns 45° down at most.
        let limited = JointAxis {
            mode: AxisMode::Limited { lower: -FRAC_PI_4, upper: FRAC_PI_4 },
            drive: None,
        };
        let sim = run(cube_on([0.5, 0.0, 0.0], 48, axes_with(TURN_X, limited), x_along_z([0.0; 3])), 48);
        for frame in [24, 36, 48] {
            let along = rotate(state(&sim, frame, CUBE).pose.rotation, [1.0, 0.0, 0.0]);
            let angle = along[1].atan2(along[0]).abs();
            assert!(angle < FRAC_PI_4 + 0.08, "frame {frame}: turned {angle}");
        }
        let along = rotate(state(&sim, 48, CUBE).pose.rotation, [1.0, 0.0, 0.0]);
        assert!(along[1] < -0.6, "it fell to the limit: {along:?}");
    }

    fn a_motor_on_a_turn_drives_at_its_speed() {
        let motor = JointAxis {
            mode: AxisMode::Free,
            drive: Some(AxisDrive::Motor { velocity: 2.0, max_force: 1.0e5 }),
        };
        let mut setup = cube_on([0.0; 3], 48, axes_with(TURN_X, motor), x_along_z([0.0; 3]));
        setup.settings.gravity = [0.0; 3];
        let w = state(&run(setup, 48), 48, CUBE).velocity.angular;
        assert!((w[2] - 2.0).abs() < 0.2, "spins at {w:?}");
        assert!(w[0].abs() < 0.05 && w[1].abs() < 0.05, "only about the axle: {w:?}");
    }

    fn a_limited_move_slides_and_stops_at_its_limit() {
        // A rail along x tilted 15° down: the cube slides 0.5 m to the
        // limit without turning or leaving the rail.
        let tilt = -std::f32::consts::FRAC_PI_6 / 2.0;
        let frame = Pose { position: [0.0; 3], rotation: [0.0, 0.0, tilt.sin(), tilt.cos()] };
        let limited = JointAxis { mode: AxisMode::Limited { lower: -0.5, upper: 0.5 }, drive: None };
        let s = state(&run(cube_on([0.0; 3], 48, axes_with(MOVE_X, limited), frame), 48), 48, CUBE);
        let rail = rotate(frame.rotation, [1.0, 0.0, 0.0]);
        let along: f32 = (0..3).map(|i| s.pose.position[i] * rail[i]).sum();
        let off: Vec3 = std::array::from_fn(|i| s.pose.position[i] - rail[i] * along);
        assert!(length(off) < 0.02, "stays on the rail: {off:?}");
        assert!((along - 0.5).abs() < 0.05, "stops at the limit: {along}");
        assert!(s.pose.rotation[3].abs() > 0.999, "doesn't turn: {:?}", s.pose.rotation);
    }

    fn a_spring_on_a_move_settles_under_the_weight() {
        // Suspension: a tonne on a vertical move with 100 kN/m and enough
        // damping settles 9.81e3 / 1e5 m below where it started.
        let spring = JointAxis {
            mode: AxisMode::Limited { lower: -0.5, upper: 0.5 },
            drive: Some(AxisDrive::Spring { target: 0.0, stiffness: 1.0e5, damping: 2.0e4 }),
        };
        let sim = run(cube_on([0.0; 3], 96, axes_with(MOVE_Y, spring), Pose::IDENTITY), 96);
        let s = state(&sim, 96, CUBE);
        let sag = -9.81e3 / 1.0e5;
        assert!((s.pose.position[1] - sag).abs() < 0.01, "settled at {:?}", s.pose.position);
        assert!(s.pose.position[0].abs() < 0.01 && s.pose.position[2].abs() < 0.01);
    }

    fn a_spring_on_a_turn_closes_like_a_door_closer() {
        // A door pushed open swings back to its target and stays there.
        let closer = JointAxis {
            mode: AxisMode::Free,
            drive: Some(AxisDrive::Spring { target: 0.0, stiffness: 2.0e3, damping: 1.0e3 }),
        };
        let mut setup = cube_on([0.5, 0.0, 0.0], 120, axes_with(TURN_X, closer), x_along_y([0.0; 3]));
        setup.settings.gravity = [0.0; 3];
        setup.bodies[0].start_velocity = Velocity { linear: [0.0, 0.0, -1.0], angular: [0.0, 2.0, 0.0] };
        // Asleep, a slow door would stop short of shut.
        setup.bodies[0].may_sleep = false;
        let sim = run(setup, 120);
        let widest = (1..=120)
            .map(|f| rotate(state(&sim, f, CUBE).pose.rotation, [1.0, 0.0, 0.0])[2].abs())
            .fold(0.0f32, f32::max);
        assert!(widest > 0.2, "it opened: {widest}");
        let end = rotate(state(&sim, 120, CUBE).pose.rotation, [1.0, 0.0, 0.0]);
        assert!(end[2].abs() < 0.05, "it closed again: {end:?}");
    }

    fn a_spring_target_holds_a_turn_like_a_servo() {
        // No gravity: a stiff spring with target 0.5 rad turns the cube there.
        let servo = JointAxis {
            mode: AxisMode::Free,
            drive: Some(AxisDrive::Spring { target: 0.5, stiffness: 5.0e4, damping: 1.0e4 }),
        };
        let mut setup = cube_on([0.0; 3], 96, axes_with(TURN_X, servo), x_along_z([0.0; 3]));
        setup.settings.gravity = [0.0; 3];
        let along = rotate(state(&run(setup, 96), 96, CUBE).pose.rotation, [1.0, 0.0, 0.0]);
        let angle = along[1].atan2(along[0]);
        assert!((angle - 0.5).abs() < 0.03, "turned to {angle}");
    }

    fn a_custom_joint_with_every_axis_locked_holds_like_glue() {
        let start = [0.0, 2.0, 0.0];
        let sim = run(cube_on(start, 24, [JointAxis::LOCKED; 6], Pose::at(start)), 24);
        let s = state(&sim, 24, CUBE);
        let off: Vec3 = std::array::from_fn(|i| s.pose.position[i] - start[i]);
        assert!(length(off) < 0.01, "{:?}", s.pose.position);
        assert!(s.pose.rotation[3].abs() > 0.9999);
    }

    fn free_moves_and_swings_keep_a_locked_twist() {
        // Two turns free, the twist about x locked, all moves locked: spun
        // about every axis without gravity, the cube never twists about x.
        let mut axes = [JointAxis::LOCKED; 6];
        axes[4] = JointAxis::FREE;
        axes[5] = JointAxis::FREE;
        let mut setup = cube_on([0.0; 3], 48, axes, Pose::IDENTITY);
        setup.settings.gravity = [0.0; 3];
        setup.bodies[0].start_velocity.angular = [1.0, 0.6, 0.4];
        let sim = run(setup, 48);
        let mut swung = 0.0f32;
        for frame in [12, 24, 36, 48] {
            let q = state(&sim, frame, CUBE).pose.rotation;
            let twist = 2.0 * q[0].atan2(q[3]);
            assert!(twist.abs() < 0.1, "frame {frame}: twisted {twist}");
            swung = swung.max(2.0 * (q[1] * q[1] + q[2] * q[2]).sqrt());
        }
        assert!(swung > 0.2, "it swung: {swung}");
    }

    fn a_resumed_run_with_custom_joints_carries_on_exactly() {
        let setup = || {
            let motor = JointAxis {
                mode: AxisMode::Limited { lower: -1.0, upper: 1.0 },
                drive: Some(AxisDrive::Motor { velocity: 1.5, max_force: 2.0e4 }),
            };
            let spring = JointAxis {
                mode: AxisMode::Free,
                drive: Some(AxisDrive::Spring { target: 0.0, stiffness: 5.0e4, damping: 2.0e3 }),
            };
            let mut axes = axes_with(TURN_X, motor);
            axes[MOVE_Y] = spring;
            let mut setup = cube_on([1.0, 0.0, 0.0], 60, axes, x_along_z([0.0; 3]));
            let b = body(OTHER, BodyKind::Dynamic, [2.0, 0.0, 0.0]);
            setup.bodies.push(b);
            setup.colliders.push(collider(BodyId(OTHER), ColliderShape::Box { half_extents: [0.4; 3] }));
            setup.constraints.push(ConstraintDesc {
                id: ConstraintId(2),
                body_a: BodyId(OTHER),
                body_b: Some(BodyId(CUBE)),
                frame: Pose::at([1.5, 0.0, 0.0]),
                kind: ConstraintKind::Ball,
                break_force: None,
                break_torque: None,
                collide_connected: false,
                follows: None,
            });
            setup.settings.checkpoint_interval = 10;
            setup
        };
        let straight = run(setup(), 60);
        let path = scratch("custom-joints-resume").join("scene.opsim");
        run(setup(), 30).save(&path, 1).unwrap();
        let mut resumed = Simulation::load(&path, 1, setup()).unwrap();
        resumed.advance_to(60, &AtomicBool::new(false), |_| {}).unwrap();
        for frame in [31, 45, 60] {
            assert_eq!(
                resumed.frame(frame).unwrap().state,
                straight.frame(frame).unwrap().state,
                "frame {frame}"
            );
        }
    }
}

#[test]
fn bad_custom_axes_are_refused() {
    let flipped = JointAxis {
        mode: AxisMode::Limited {
            lower: 1.0,
            upper: -1.0,
        },
        drive: None,
    };
    let setup = cube_on([0.0; 3], 4, axes_with(MOVE_X, flipped), Pose::IDENTITY);
    assert!(Simulation::new(setup).is_err());
    let weak = JointAxis {
        mode: AxisMode::Free,
        drive: Some(AxisDrive::Spring {
            target: 0.0,
            stiffness: -1.0,
            damping: 0.0,
        }),
    };
    let setup = cube_on([0.0; 3], 4, axes_with(TURN_X, weak), Pose::IDENTITY);
    assert!(Simulation::new(setup).is_err());
}

#[test]
fn a_custom_joint_reads_back_from_its_saved_form() {
    let mut axes = [JointAxis::LOCKED; 6];
    axes[TURN_X] = JointAxis {
        mode: AxisMode::Limited {
            lower: -0.5,
            upper: 0.25,
        },
        drive: Some(AxisDrive::Motor {
            velocity: 1.0,
            max_force: 5.0,
        }),
    };
    axes[MOVE_Y] = JointAxis::FREE;
    let kind = ConstraintKind::Custom { axes };
    let text = serde_json::to_string(&kind).unwrap();
    let back: ConstraintKind = serde_json::from_str(&text).unwrap();
    assert_eq!(back, kind, "{text}");
}
