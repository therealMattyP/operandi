//! Constraints (stage 2) on both solvers: each joint holds what it should
//! and frees what it should, limits stop, motors drive, springs settle,
//! joints break past their limits, and a resumed run carries on exactly.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_4};
use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const HANGING: u64 = 10;
const OTHER: u64 = 11;
/// A unit cube of water weighs this much, kg.
const CUBE_MASS: f32 = 1000.0;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn state(sim: &Simulation, frame: i32, id: u64) -> BodyState {
    *sim.frame(frame).unwrap().state.body(BodyId(id)).unwrap()
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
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

/// A cube's body and collider at `position`.
fn cube(id: u64, position: Vec3) -> (BodyDesc, ColliderDesc) {
    let shape = ColliderShape::Box {
        half_extents: [0.5; 3],
    };
    (
        body(id, BodyKind::Dynamic, position),
        collider(BodyId(id), shape),
    )
}

/// Gravity, one cube at `position` and `constraint` on it (nothing else,
/// so nothing gets in the way).
fn one_cube(position: Vec3, frames: i32, constraint: ConstraintDesc) -> SimSetup {
    let (b, c) = cube(HANGING, position);
    SimSetup {
        settings: settings(frames),
        bodies: vec![b],
        colliders: vec![c],
        kinematic_tracks: Vec::new(),
        constraint_tracks: Vec::new(),
        constraints: vec![constraint],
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

fn joint(kind: ConstraintKind, frame: Pose) -> ConstraintDesc {
    ConstraintDesc {
        id: ConstraintId(1),
        body_a: BodyId(HANGING),
        body_b: None,
        frame,
        kind,
        break_force: None,
        break_torque: None,
        collide_connected: false,
        follows: None,
    }
}

/// A frame whose X axis points along world Y (90° about Z).
fn x_along_y(position: Vec3) -> Pose {
    Pose {
        position,
        rotation: [0.0, 0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2],
    }
}

/// A frame whose X axis points along world Z (−90° about Y).
fn x_along_z(position: Vec3) -> Pose {
    Pose {
        position,
        rotation: [0.0, -FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2],
    }
}

/// Where the point that started at `p` on the cube is at `frame`.
fn follows(sim: &Simulation, frame: i32, start: Vec3, p: Vec3) -> Vec3 {
    let s = state(sim, frame, HANGING);
    let local = sub(p, start);
    let turned = rotate(s.pose.rotation, local);
    [
        s.pose.position[0] + turned[0],
        s.pose.position[1] + turned[1],
        s.pose.position[2] + turned[2],
    ]
}

both_solvers! {
    fn a_ball_joint_pendulum_keeps_its_length_and_swings() {
        // Pivot at the origin, the cube's corner on it, hanging sideways.
        let start = [1.0, 0.0, 0.0];
        let pivot = [0.5, 0.0, 0.0];
        let sim = run(one_cube(start, 48, joint(ConstraintKind::Ball, Pose::at(pivot))), 48);
        let mut lowest = f32::INFINITY;
        for frame in 1..=48 {
            let anchor = follows(&sim, frame, start, pivot);
            assert!(length(sub(anchor, pivot)) < 0.02, "frame {frame}: {anchor:?}");
            lowest = lowest.min(state(&sim, frame, HANGING).pose.position[1]);
        }
        assert!(lowest < -0.3, "it swung down: {lowest}");
    }

    fn a_heavy_weight_on_a_light_chain_gains_no_energy() {
        // Thirty 1 kg links held out level from a pivot, a 100 kg block on
        // the end, let go. Rapier's chain stretched under the block and,
        // pulled back together, swung it 70 cm above where it started.
        let (links, pitch, top) = (30u64, 0.12f32, 10.0f32);
        let mut setup = one_cube([0.0, top, 0.0], 96, joint(ConstraintKind::Ball, Pose::at([0.0, top, 0.0])));
        setup.bodies.clear();
        setup.colliders.clear();
        setup.constraints.clear();
        let along_x = [0.0, 0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2];
        let mut masses = Vec::new();
        for i in 0..links {
            let mut link = body(100 + i, BodyKind::Dynamic, [(i as f32 + 0.5) * pitch, top, 0.0]);
            link.start_pose.rotation = along_x;
            link.mass = MassSpec::Mass(1.0);
            setup.bodies.push(link);
            let shape = ColliderShape::Capsule { half_height: 0.04, radius: 0.02 };
            setup.colliders.push(collider(BodyId(100 + i), shape));
            let mut ball = joint(ConstraintKind::Ball, Pose::at([i as f32 * pitch, top, 0.0]));
            ball.id = ConstraintId(1000 + i);
            ball.body_a = BodyId(100 + i);
            ball.body_b = i.checked_sub(1).map(|j| BodyId(100 + j));
            setup.constraints.push(ball);
            masses.push((100 + i, 1.0));
        }
        let end = links as f32 * pitch;
        let mut block = body(200, BodyKind::Dynamic, [end + 0.15, top, 0.0]);
        block.mass = MassSpec::Mass(100.0);
        setup.bodies.push(block);
        let shape = ColliderShape::Box { half_extents: [0.15; 3] };
        setup.colliders.push(collider(BodyId(200), shape));
        let mut last = joint(ConstraintKind::Ball, Pose::at([end, top, 0.0]));
        last.id = ConstraintId(1100);
        last.body_a = BodyId(200);
        last.body_b = Some(BodyId(100 + links - 1));
        setup.constraints.push(last);
        masses.push((200, 100.0));
        let sim = run(setup, 96);
        let energy = |frame: i32| -> f32 {
            (masses.iter())
                .map(|&(id, m)| {
                    let s = state(&sim, frame, id);
                    let v = length(s.velocity.linear);
                    0.5 * m * v * v + m * 9.81 * s.pose.position[1]
                })
                .sum()
        };
        let start = energy(1);
        // The block's fall alone is worth 100 kg · g · 3.75 m, about 3.7 kJ.
        let most = (2..=96).map(energy).fold(f32::MIN, f32::max);
        assert!(most < start + 40.0, "the chain gained {} J", most - start);
    }

    fn a_hinge_turns_about_its_axis_only() {
        // A door hinged on a vertical axis along its edge, pushed sideways
        // and spun about every axis: it swings about y and nothing else.
        let start = [0.5, 0.0, 0.0];
        let edge = [0.0, 0.0, 0.0];
        let mut setup = one_cube(start, 36, joint(
            ConstraintKind::Hinge { limits: None, motor: None },
            x_along_y(edge),
        ));
        setup.settings.gravity = [0.0; 3];
        setup.bodies[0].start_velocity = Velocity {
            linear: [0.0, 0.0, 1.0],
            angular: [0.5, 0.0, 0.5],
        };
        let sim = run(setup, 36);
        for frame in [12, 24, 36] {
            let up = rotate(state(&sim, frame, HANGING).pose.rotation, [0.0, 1.0, 0.0]);
            assert!(up[1] > 0.99, "frame {frame}: the axis tilted to {up:?}");
            let anchor = follows(&sim, frame, start, edge);
            assert!(length(anchor) < 0.02, "frame {frame}: the edge left its place: {anchor:?}");
        }
        let turned = rotate(state(&sim, 36, HANGING).pose.rotation, [1.0, 0.0, 0.0]);
        assert!(turned[2].abs() > 0.3, "it swung: {turned:?}");
    }

    fn a_hinge_stops_at_its_limit() {
        // A plank hinged at one end about z falls; the limit lets it turn
        // 45° down at most.
        let start = [0.5, 0.0, 0.0];
        let limits = Some([-FRAC_PI_4, FRAC_PI_4]);
        let sim = run(one_cube(start, 48, joint(
            ConstraintKind::Hinge { limits, motor: None },
            x_along_z([0.0, 0.0, 0.0]),
        )), 48);
        for frame in [24, 36, 48] {
            let along = rotate(state(&sim, frame, HANGING).pose.rotation, [1.0, 0.0, 0.0]);
            let angle = along[1].atan2(along[0]).abs();
            assert!(angle < FRAC_PI_4 + 0.08, "frame {frame}: turned {angle}");
        }
        let along = rotate(state(&sim, 48, HANGING).pose.rotation, [1.0, 0.0, 0.0]);
        assert!(along[1] < -0.6, "it fell to the limit: {along:?}");
    }

    fn a_hinge_motor_drives_at_its_speed() {
        // A wheel on an axle along z, no gravity: the motor spins it up to
        // 2 rad/s, turning positively about the axle (A against the world).
        let mut setup = one_cube([0.0; 3], 48, joint(
            ConstraintKind::Hinge {
                limits: None,
                motor: Some(Motor { velocity: 2.0, max_force: 1.0e5 }),
            },
            x_along_z([0.0; 3]),
        ));
        setup.settings.gravity = [0.0; 3];
        let sim = run(setup, 48);
        let w = state(&sim, 48, HANGING).velocity.angular;
        assert!((w[2] - 2.0).abs() < 0.2, "spins at {w:?}");
        assert!(w[0].abs() < 0.05 && w[1].abs() < 0.05, "only about the axle: {w:?}");
    }

    fn a_weak_motor_cannot_lift_its_load() {
        // The same wheel, off centre under gravity: a motor of 10 N·m can't
        // hold up a tonne a metre out, so it ends up hanging.
        let start = [1.0, 0.0, 0.0];
        let sim = run(one_cube(start, 72, joint(
            ConstraintKind::Hinge {
                limits: None,
                motor: Some(Motor { velocity: 2.0, max_force: 10.0 }),
            },
            x_along_z([0.0; 3]),
        )), 72);
        let lowest = (1..=72)
            .map(|f| state(&sim, f, HANGING).pose.position[1])
            .fold(f32::INFINITY, f32::min);
        assert!(lowest < -0.8, "it swung down: {lowest}");
    }

    fn a_slider_slides_along_its_axis_and_stops_at_its_limit() {
        // A slider along x tilted 30° down: the cube slides down the rail
        // to the limit 0.5 m away and doesn't turn or leave the rail.
        let tilt = -std::f32::consts::FRAC_PI_6 / 2.0;
        let frame = Pose {
            position: [0.0; 3],
            rotation: [0.0, 0.0, tilt.sin(), tilt.cos()],
        };
        let sim = run(one_cube([0.0; 3], 48, joint(
            ConstraintKind::Slider { limits: Some([-0.5, 0.5]), motor: None },
            frame,
        )), 48);
        let s = state(&sim, 48, HANGING);
        let rail = rotate(frame.rotation, [1.0, 0.0, 0.0]);
        let along: f32 = (0..3).map(|i| s.pose.position[i] * rail[i]).sum();
        let off = sub(s.pose.position, rail.map(|r| r * along));
        assert!(length(off) < 0.02, "stays on the rail: {off:?}");
        // The slider measures the cube against the world: it slid +0.5.
        assert!((along - 0.5).abs() < 0.05, "stops at the limit: {along}");
        let q = s.pose.rotation;
        assert!(q[3].abs() > 0.999, "doesn't turn: {q:?}");
    }

    fn glue_holds_a_cube_in_the_air() {
        let start = [0.0, 2.0, 0.0];
        let sim = run(one_cube(start, 24, joint(ConstraintKind::Fixed, Pose::at(start))), 24);
        let s = state(&sim, 24, HANGING);
        assert!(length(sub(s.pose.position, start)) < 0.01, "{:?}", s.pose.position);
        assert!(s.pose.rotation[3].abs() > 0.9999);
        assert!(sim.frame(24).unwrap().state.broken.is_empty());
    }

    fn glued_cubes_fall_as_one() {
        // Two cubes glued side by side fall, the pair spinning: they keep
        // their distance and turn alike.
        let (a, ca) = cube(HANGING, [0.0, 3.0, 0.0]);
        let (mut b, cb) = cube(OTHER, [1.0, 3.0, 0.0]);
        b.start_velocity.linear = [0.0, 3.0, 0.0];
        let glue = ConstraintDesc {
            body_b: Some(BodyId(OTHER)),
            ..joint(ConstraintKind::Fixed, Pose::at([0.5, 3.0, 0.0]))
        };
        let setup = SimSetup {
            settings: settings(24),
            bodies: vec![a, b],
            colliders: vec![ca, cb],
            kinematic_tracks: Vec::new(),
            constraint_tracks: Vec::new(),
            constraints: vec![glue],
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
        let sim = run(setup, 24);
        let (sa, sb) = (state(&sim, 24, HANGING), state(&sim, 24, OTHER));
        let gap = length(sub(sa.pose.position, sb.pose.position));
        assert!((gap - 1.0).abs() < 0.02, "kept apart by {gap}");
        let dot: f32 = (0..4).map(|i| sa.pose.rotation[i] * sb.pose.rotation[i]).sum();
        assert!(dot.abs() > 0.999, "turned alike");
        assert!(sa.pose.position[1] < 2.0, "fell");
        assert!(sa.velocity.angular[2].abs() > 0.5, "the pair spins");
    }

    fn glue_breaks_past_its_break_force() {
        // A tonne weighs about 9.8 kN: glue rated 2 kN breaks at once and
        // the cube falls; glue rated 50 kN holds.
        let start = [0.0, 2.0, 0.0];
        let rated = |force| ConstraintDesc {
            break_force: Some(force),
            ..joint(ConstraintKind::Fixed, Pose::at(start))
        };
        let weak = run(one_cube(start, 24, rated(2_000.0)), 24);
        assert_eq!(weak.frame(24).unwrap().state.broken, vec![ConstraintId(1)]);
        assert_eq!(weak.frame(1).unwrap().state.broken, vec![], "intact at the start");
        assert!(state(&weak, 24, HANGING).pose.position[1] < 0.0, "fell");
        let strong = run(one_cube(start, 24, rated(50_000.0)), 24);
        assert!(strong.frame(24).unwrap().state.broken.is_empty());
        let y = state(&strong, 24, HANGING).pose.position[1];
        assert!((y - 2.0).abs() < 0.01, "held at {y}");
        let _ = CUBE_MASS;
    }

    fn a_hinge_breaks_past_its_break_torque() {
        // A cube hinged about x half a metre from its centre: its weight
        // pulls about 4.9 kN·m about z, which the hinge holds. Rated 1 kN·m
        // it breaks; rated 10 kN·m it holds.
        let rated = |torque| {
            let hinge = ConstraintDesc {
                break_torque: Some(torque),
                ..joint(ConstraintKind::Hinge { limits: None, motor: None }, Pose::at([0.0; 3]))
            };
            run(one_cube([0.5, 0.0, 0.0], 24, hinge), 24)
        };
        assert_eq!(rated(1_000.0).frame(24).unwrap().state.broken, vec![ConstraintId(1)]);
        let held = rated(10_000.0);
        assert!(held.frame(24).unwrap().state.broken.is_empty());
        let y = state(&held, 24, HANGING).pose.position[1];
        assert!(y.abs() < 0.02, "held up: {y}");
    }

    fn a_spring_settles_where_its_pull_meets_the_weight() {
        // k = 100 kN/m, rest 1 m: a tonne hangs 1 m + 9.81e3/1e5 m below.
        let anchor = [0.0, 0.0, 0.0];
        let start = [0.0, -1.0, 0.0];
        let spring = ConstraintKind::Spring {
            anchor_b: anchor,
            rest_length: 1.0,
            stiffness: 1.0e5,
            damping: 2.0e4,
        };
        // The spring runs from the frame (on the cube) to the anchor (on
        // the world): body B is the world, so its anchor is world space.
        let sim = run(one_cube(start, 96, joint(spring, Pose::at(start))), 96);
        let y = state(&sim, 96, HANGING).pose.position[1];
        let expected = -(1.0 + 9.81 * CUBE_MASS / 1.0e5);
        assert!((y - expected).abs() < 0.02, "hangs at {y}, expected {expected}");
    }

    fn joined_bodies_do_not_collide_unless_asked() {
        // Two overlapping cubes on a ball joint, no gravity: without
        // collisions between them they stay put; with them they push apart.
        let make = |collide| {
            let (a, ca) = cube(HANGING, [0.0; 3]);
            let (b, cb) = cube(OTHER, [0.6, 0.0, 0.0]);
            let mut setup = SimSetup {
                settings: settings(12),
                bodies: vec![a, b],
                colliders: vec![ca, cb],
                kinematic_tracks: Vec::new(),
                constraint_tracks: Vec::new(),
                constraints: vec![ConstraintDesc {
                    body_b: Some(BodyId(OTHER)),
                    collide_connected: collide,
                    ..joint(ConstraintKind::Ball, Pose::at([0.3, 0.0, 0.0]))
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
            };
            setup.settings.gravity = [0.0; 3];
            run(setup, 12)
        };
        let calm = make(false);
        let moved = length(state(&calm, 12, OTHER).velocity.linear)
            + length(state(&calm, 12, HANGING).velocity.linear);
        assert!(moved < 0.01, "nothing pushes: {moved}");
        assert!(calm.frame(12).unwrap().contacts.is_empty());
        let pushed = make(true);
        assert!(!pushed.frame(12).unwrap().contacts.is_empty(), "they touch");
    }

    fn a_resumed_run_with_joints_carries_on_exactly() {
        // A pendulum whose glue breaks part way, saved after frame 30 and
        // opened again: it carries on from the checkpoint as if nothing
        // happened, broken joint included.
        let setup = || {
            let (a, ca) = cube(HANGING, [1.0, 0.0, 0.0]);
            let (b, cb) = cube(OTHER, [2.0, 0.0, 0.0]);
            let mut setup = SimSetup {
                settings: settings(60),
                bodies: vec![a, b],
                colliders: vec![ca, cb],
                kinematic_tracks: Vec::new(),
                constraint_tracks: Vec::new(),
                constraints: vec![
                    joint(ConstraintKind::Ball, Pose::at([0.5, 0.0, 0.0])),
                    ConstraintDesc {
                        id: ConstraintId(2),
                        body_b: Some(BodyId(OTHER)),
                        break_force: Some(15_000.0),
                        ..joint(ConstraintKind::Fixed, Pose::at([1.5, 0.0, 0.0]))
                    },
                ],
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
            setup.settings.checkpoint_interval = 10;
            setup
        };
        let straight = run(setup(), 60);
        let path = scratch("joints-resume").join("scene.opsim");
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
        let broke = straight.frame(60).unwrap().state.broken.clone();
        assert_eq!(broke, vec![ConstraintId(2)], "the glue broke on the swing");
    }

    fn broken_joints_save_and_open_with_the_cache() {
        let start = [0.0, 2.0, 0.0];
        let weak = ConstraintDesc {
            break_force: Some(2_000.0),
            ..joint(ConstraintKind::Fixed, Pose::at(start))
        };
        let sim = run(one_cube(start, 12, weak.clone()), 12);
        let path = scratch("joints-broken").join("scene.opsim");
        sim.save(&path, 7).unwrap();
        let back = Simulation::load(&path, 7, one_cube(start, 12, weak)).unwrap();
        for frame in 1..=12 {
            assert_eq!(
                back.frame(frame).unwrap().state.broken,
                sim.frame(frame).unwrap().state.broken
            );
        }
    }

    fn constraints_are_drawn_until_they_break() {
        let start = [0.0, 2.0, 0.0];
        let hinge = joint(
            ConstraintKind::Hinge { limits: None, motor: None },
            Pose::at(start),
        );
        let sim = run(one_cube(start, 4, hinge), 4);
        let draw = sim.debug_draw(4, DebugDrawOptions::ALL).unwrap();
        let lines = draw.lines.iter().filter(|l| l.kind == DebugKind::Constraint).count();
        assert_eq!(lines, 2, "body to joint, and the axis");
        let weak = ConstraintDesc {
            break_force: Some(1.0),
            ..joint(ConstraintKind::Fixed, Pose::at(start))
        };
        let broken = run(one_cube(start, 4, weak), 4);
        let draw = broken.debug_draw(4, DebugDrawOptions::ALL).unwrap();
        assert!(draw.lines.iter().all(|l| l.kind != DebugKind::Constraint));
    }
}

#[test]
fn bad_constraints_are_refused() {
    let start = [0.0; 3];
    let check = |c: ConstraintDesc| {
        Simulation::new(one_cube(start, 4, c))
            .err()
            .unwrap()
            .to_string()
    };
    let base = joint(ConstraintKind::Ball, Pose::at(start));
    let missing = ConstraintDesc {
        body_b: Some(BodyId(99)),
        ..base.clone()
    };
    assert!(check(missing).contains("missing body"));
    let itself = ConstraintDesc {
        body_b: Some(BodyId(HANGING)),
        ..base.clone()
    };
    assert!(check(itself).contains("itself"));
    let limits = joint(
        ConstraintKind::Hinge {
            limits: Some([1.0, -1.0]),
            motor: None,
        },
        Pose::at(start),
    );
    assert!(check(limits).contains("limit"));
    let zero = ConstraintDesc {
        break_force: Some(0.0),
        ..base.clone()
    };
    assert!(check(zero).contains("break"));
    let mut twice = one_cube(start, 4, base.clone());
    twice.constraints.push(base);
    assert!(
        Simulation::new(twice)
            .err()
            .unwrap()
            .to_string()
            .contains("twice")
    );
}

#[test]
fn a_setup_without_constraints_keeps_its_hash() {
    // Setups (and caches) from before stage 2 must not go stale.
    let setup = falling_cubes(2, 10);
    let json = serde_json::to_string(&setup).unwrap();
    assert!(!json.contains("constraints"));
    assert_eq!(setup.setup_hash(), falling_cubes(2, 10).setup_hash());
}

#[test]
fn touching_boxes_pair_up_for_glue() {
    let unit = |id: u64, x: f32| (BodyId(id), [x, 0.0, 0.0], [x + 1.0, 1.0, 1.0]);
    let boxes = [unit(3, 2.0), unit(1, 0.0), unit(2, 1.0), unit(4, 5.0)];
    let pairs = touching_pairs(&boxes, 0.001);
    assert_eq!(pairs, vec![[BodyId(1), BodyId(2)], [BodyId(2), BodyId(3)]]);
    assert!(touching_pairs(&[unit(1, 0.0), unit(2, 1.1)], 0.01).is_empty());
    assert_eq!(touching_pairs(&[unit(1, 0.0), unit(2, 1.1)], 0.06).len(), 1);
}
