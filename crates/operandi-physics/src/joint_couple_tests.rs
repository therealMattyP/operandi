//! Coupled joints (joint_couple.rs) on both solvers: a motor-driven gear
//! turns its partner at the ratio for many turns, a gear train passes the
//! motion on, a rack slides with its pinion, a rope over a pulley lets the
//! heavier load sink at the rate gravity gives; bad couplings are refused;
//! a resumed run carries on exactly.

use std::f32::consts::{FRAC_1_SQRT_2, PI, TAU};
use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const SECOND: i32 = 24;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn state(sim: &Simulation, frame: i32, id: u64) -> BodyState {
    *sim.frame(frame).unwrap().state.body(BodyId(id)).unwrap()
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

fn empty(frames: i32) -> SimSetup {
    let mut settings = settings(frames);
    settings.gravity = [0.0; 3];
    SimSetup {
        settings,
        bodies: Vec::new(),
        colliders: Vec::new(),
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
    }
}

/// A dynamic box body `id` with half size `half` at `at`.
fn add_box(s: &mut SimSetup, id: u64, at: Vec3, half: Vec3) {
    s.bodies.push(body(id, BodyKind::Dynamic, at));
    s.colliders.push(collider(
        BodyId(id),
        ColliderShape::Box { half_extents: half },
    ));
}

fn joint(
    id: u64,
    a: u64,
    frame: Pose,
    kind: ConstraintKind,
    follows: Option<Follow>,
) -> ConstraintDesc {
    ConstraintDesc {
        id: ConstraintId(id),
        body_a: BodyId(a),
        body_b: None,
        frame,
        kind,
        break_force: None,
        break_torque: None,
        collide_connected: false,
        follows,
    }
}

fn hinge(motor: Option<Motor>) -> ConstraintKind {
    ConstraintKind::Hinge {
        limits: None,
        motor,
    }
}

fn slider() -> ConstraintKind {
    ConstraintKind::Slider {
        limits: None,
        motor: None,
    }
}

fn follow(lead: u64, ratio: f32) -> Option<Follow> {
    Some(Follow {
        lead: ConstraintId(lead),
        ratio,
    })
}

/// Gears on axles along Z at x = 0, 2, 4…: the first driven at 2 rad/s,
/// each next one following the one before by `ratios`.
fn gears(ratios: &[f32], frames: i32) -> SimSetup {
    let mut s = empty(frames);
    for n in 0..=ratios.len() {
        let at = [2.0 * n as f32, 0.0, 0.0];
        add_box(&mut s, 10 + n as u64, at, [0.5, 0.5, 0.1]);
        let motor = (n == 0).then_some(Motor {
            velocity: 2.0,
            max_force: 1.0e4,
        });
        let follows = (n > 0).then(|| follow(n as u64, ratios[n - 1])).flatten();
        s.constraints.push(joint(
            1 + n as u64,
            10 + n as u64,
            x_along_z(at),
            hinge(motor),
            follows,
        ));
    }
    s
}

/// How far body `id` has turned about Z by each frame up to `to`,
/// counted on past whole turns.
fn turned(sim: &Simulation, id: u64, to: i32) -> Vec<f32> {
    let mut total = 0.0;
    let mut was = 0.0;
    let mut out = vec![0.0];
    for f in 2..=to {
        let q = state(sim, f, id).pose.rotation;
        let a = 2.0 * q[2].atan2(q[3]);
        let mut d = a - was;
        d -= TAU * ((d + PI) / TAU).floor();
        total += d;
        was = a;
        out.push(total);
    }
    out
}

both_solvers! {
    fn a_gear_turns_its_partner_at_the_ratio_for_many_turns() {
        // Over 8 s the driver turns about 2.5 times; the follower, half as
        // fast the other way, keeps the ratio to the end.
        let frames = 8 * SECOND;
        let sim = run(gears(&[-0.5], frames), frames);
        let a = turned(&sim, 10, frames);
        let b = turned(&sim, 11, frames);
        let end = a.len() - 1;
        assert!(a[end] > 12.0, "the driver turns: {}", a[end]);
        for k in [SECOND as usize, end / 2, end] {
            assert!((b[k] + 0.5 * a[k]).abs() < 0.05, "at {k}: {} against {}", b[k], a[k]);
        }
    }

    fn a_gear_train_passes_the_motion_on() {
        let frames = 3 * SECOND;
        let sim = run(gears(&[-1.0, -2.0], frames), frames);
        let a = turned(&sim, 10, frames);
        let c = turned(&sim, 12, frames);
        let end = a.len() - 1;
        assert!((c[end] - 2.0 * a[end]).abs() < 0.1, "{} against {}", c[end], a[end]);
    }

    fn a_rack_slides_with_its_pinion() {
        // A pinion of 0.1 m radius: the rack moves 0.1 m per radian.
        let frames = 2 * SECOND;
        let mut s = gears(&[], frames);
        add_box(&mut s, 20, [0.0, -1.0, 0.0], [1.0, 0.1, 0.1]);
        s.constraints.push(joint(9, 20, Pose::at([0.0, -1.0, 0.0]), slider(), follow(1, 0.1)));
        let sim = run(s, frames);
        let a = turned(&sim, 10, frames);
        let x = state(&sim, frames, 20).pose.position[0];
        let end = a.len() - 1;
        assert!(a[end] > 3.0, "the pinion turns: {}", a[end]);
        assert!((x - 0.1 * a[end]).abs() < 0.01, "{x} against {}", 0.1 * a[end]);
    }

    fn a_rope_over_a_pulley_lets_the_heavier_load_sink() {
        // Two loads on vertical slides, one twice as heavy, tied so one
        // rises as the other sinks: the heavy one sinks at g/3.
        let frames = SECOND;
        let mut s = empty(frames);
        s.settings.gravity = [0.0, -9.81, 0.0];
        add_box(&mut s, 10, [0.0, 0.0, 0.0], [0.1; 3]);
        add_box(&mut s, 11, [2.0, 0.0, 0.0], [0.1; 3]);
        s.bodies[0].mass = MassSpec::Mass(2.0);
        s.bodies[1].mass = MassSpec::Mass(1.0);
        s.constraints.push(joint(1, 10, x_along_y([0.0; 3]), slider(), None));
        s.constraints.push(joint(2, 11, x_along_y([2.0, 0.0, 0.0]), slider(), follow(1, -1.0)));
        let sim = run(s, frames);
        let heavy = state(&sim, frames, 10).pose.position[1];
        let light = state(&sim, frames, 11).pose.position[1];
        let t = (frames - 1) as f32 / SECOND as f32;
        let expected = -0.5 * 9.81 / 3.0 * t * t;
        assert!((heavy - expected).abs() < 0.1 * expected.abs(), "{heavy} against {expected}");
        assert!((light + heavy).abs() < 0.02, "the light one rises as far: {light}");
    }

    fn a_resumed_run_with_couplings_carries_on_exactly() {
        let setup = || {
            let mut s = gears(&[-0.5], 60);
            s.settings.checkpoint_interval = 10;
            s
        };
        let straight = run(setup(), 60);
        let path = scratch("joint-couple-resume").join("scene.opsim");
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
fn bad_couplings_are_refused() {
    let refused = |s: SimSetup| s.validate().unwrap_err().to_string();
    let mut s = gears(&[-1.0], 10);
    s.constraints[1].follows = follow(7, -1.0);
    assert!(refused(s).contains("missing constraint 7"));
    let mut s = gears(&[-1.0], 10);
    s.constraints[0].follows = follow(2, -1.0);
    assert!(refused(s).contains("following itself"));
    let mut s = gears(&[-1.0], 10);
    s.constraints[1].kind = ConstraintKind::Ball;
    assert!(refused(s).contains("free axis"));
    let mut s = gears(&[-1.0], 10);
    s.constraints[1].follows = follow(1, f32::NAN);
    assert!(refused(s).contains("ratio"));
}
