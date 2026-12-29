//! Constraints whose settings change during the run (constraint_drive.rs)
//! on both solvers: a keyed motor speeds up, a keyed off joint lets go,
//! a rule brakes a motor, a resumed run carries on exactly; and what the
//! values say and how a track is checked.

use std::sync::atomic::AtomicBool;

use crate::constraint_drive::{settings_of, with_settings};
use crate::opsim_tests::scratch;
use crate::rules::{RuleDesc, RuleTarget};
use crate::test_scenes::*;
use crate::*;

const WHEEL: u64 = 10;
const JOINT: u64 = 1;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn state(sim: &Simulation, frame: i32) -> BodyState {
    *sim.frame(frame).unwrap().state.body(BodyId(WHEEL)).unwrap()
}

/// How fast the wheel turns about world Z.
fn spin(sim: &Simulation, frame: i32) -> f32 {
    state(sim, frame).velocity.angular[2]
}

fn hinge(speed: f32) -> ConstraintKind {
    ConstraintKind::Hinge {
        limits: None,
        motor: Some(Motor {
            velocity: speed,
            max_force: 1.0e5,
        }),
    }
}

/// Without gravity, a wheel (a tonne) on a hinge about world Z to the
/// world, with `kind`, that never sleeps.
fn wheel(kind: ConstraintKind, frames: i32) -> SimSetup {
    let mut b = body(WHEEL, BodyKind::Dynamic, [0.0; 3]);
    b.may_sleep = false;
    let c = collider(
        BodyId(WHEEL),
        ColliderShape::Box {
            half_extents: [0.5; 3],
        },
    );
    let mut settings = settings(frames);
    settings.gravity = [0.0; 3];
    SimSetup {
        settings,
        bodies: vec![b],
        colliders: vec![c],
        kinematic_tracks: Vec::new(),
        constraints: vec![ConstraintDesc {
            id: ConstraintId(JOINT),
            body_a: BodyId(WHEEL),
            body_b: None,
            // X along world Z.
            frame: Pose {
                position: [0.0; 3],
                rotation: [
                    0.0,
                    -std::f32::consts::FRAC_1_SQRT_2,
                    0.0,
                    std::f32::consts::FRAC_1_SQRT_2,
                ],
            },
            kind,
            break_force: None,
            break_torque: None,
            collide_connected: false,
            follows: None,
        }],
        constraint_tracks: Vec::new(),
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

/// The motor's speed keyed: 0 up to frame 10, then 5 rad/s.
fn ramp(frames: i32) -> ConstraintTrack {
    ConstraintTrack {
        constraint: ConstraintId(JOINT),
        first_frame: 1,
        kinds: (1..=frames)
            .map(|f| hinge(if f < 10 { 0.0 } else { 5.0 }))
            .collect(),
        enabled: Vec::new(),
    }
}

fn rule(when: &str, set: &str, to: &str) -> RuleDesc {
    RuleDesc {
        name: set.into(),
        target: RuleTarget::Constraint(ConstraintId(JOINT)),
        when: when.into(),
        set: set.into(),
        to: to.into(),
        points: Vec::new(),
        fields: Vec::new(),
        every_substep: false,
    }
}

both_solvers! {
    fn a_keyed_motor_speed_changes_during_the_run() {
        let mut setup = wheel(hinge(0.0), 40);
        setup.constraint_tracks = vec![ramp(40)];
        let sim = run(setup, 40);
        assert!(spin(&sim, 8).abs() < 0.05, "still at frame 8: {}", spin(&sim, 8));
        let fast = spin(&sim, 40).abs();
        assert!((fast - 5.0).abs() < 0.25, "5 rad/s at frame 40: {fast}");
    }

    fn a_constraint_keyed_off_lets_go() {
        // A ball joint holds the cube up against gravity until frame 20.
        let mut setup = wheel(ConstraintKind::Ball, 40);
        setup.settings.gravity = EARTH_GRAVITY;
        setup.constraint_tracks = vec![ConstraintTrack {
            constraint: ConstraintId(JOINT),
            first_frame: 1,
            kinds: vec![ConstraintKind::Ball],
            enabled: (1..=40).map(|f| f < 20).collect(),
        }];
        let sim = run(setup, 40);
        let y = |f| state(&sim, f).pose.position[1];
        assert!(y(19).abs() < 0.01, "held at frame 19: {}", y(19));
        assert!(y(40) < -0.5, "falls after frame 20: {}", y(40));
    }

    fn a_rule_brakes_a_motor() {
        let mut setup = wheel(hinge(3.0), 40);
        setup.rules = vec![rule("frame >= 20", "motorSpeed", "0")];
        let sim = run(setup, 40);
        let turning = spin(&sim, 18).abs();
        assert!((turning - 3.0).abs() < 0.2, "3 rad/s at frame 18: {turning}");
        assert!(spin(&sim, 40).abs() < 0.05, "stopped by frame 40: {}", spin(&sim, 40));
        let values = &sim.frame(40).unwrap().state.constraint_values;
        assert_eq!(values.value("motorSpeed", 0), 0.0);
        assert_eq!(values.value("motorStrength", 0), 1.0e5);
    }

    fn a_rule_can_turn_a_constraint_on_later() {
        let mut setup = wheel(ConstraintKind::Ball, 40);
        setup.settings.gravity = EARTH_GRAVITY;
        setup.constraint_tracks = vec![ConstraintTrack {
            constraint: ConstraintId(JOINT),
            first_frame: 1,
            kinds: vec![ConstraintKind::Ball],
            enabled: vec![false],
        }];
        setup.rules = vec![rule("frame >= 10", "enabled", "1")];
        let sim = run(setup, 40);
        let y = |f| state(&sim, f).pose.position[1];
        assert!(y(9) < -0.05, "falls while off: {}", y(9));
        // Turned on, the joint pulls the cube back up towards its frame
        // (AVBD gently: it takes a few per cent of the gap each frame).
        assert!(y(40) > -0.25 && y(40) >= y(11) - 0.01, "pulled back: {} -> {}", y(11), y(40));
    }

    fn a_resumed_run_with_changing_constraints_carries_on_exactly() {
        let setup = || {
            let mut setup = wheel(hinge(1.0), 60);
            setup.constraint_tracks = vec![ramp(60)];
            setup.rules = vec![rule("frame >= 35", "motorSpeed", "@motorSpeed * 0.9")];
            setup.settings.checkpoint_interval = 10;
            setup
        };
        let straight = run(setup(), 60);
        let path = scratch("changing-constraints-resume").join("scene.opsim");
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
fn values_read_back_as_the_settings() {
    let kinds = [
        hinge(2.0),
        ConstraintKind::Slider {
            limits: Some([-0.5, 0.5]),
            motor: None,
        },
        ConstraintKind::Spring {
            anchor_b: [0.0, 1.0, 0.0],
            rest_length: 1.0,
            stiffness: 100.0,
            damping: 3.0,
        },
    ];
    for kind in kinds {
        for on in [true, false] {
            let s = settings_of(&kind, on);
            assert_eq!(with_settings(&kind, &s), (kind.clone(), on));
        }
    }
}

#[test]
fn values_reach_a_custom_constraints_driven_axis() {
    let mut axes = [JointAxis::LOCKED; 6];
    axes[3] = JointAxis::FREE;
    let kind = ConstraintKind::Custom { axes };
    let mut s = settings_of(&kind, true);
    s[2] = 50.0; // motorStrength
    s[1] = 4.0; // motorSpeed
    s[6] = -1.0; // lower
    s[7] = 1.0; // upper
    let (ConstraintKind::Custom { axes }, true) = with_settings(&kind, &s) else {
        panic!("a custom constraint stays one");
    };
    assert_eq!(
        axes[3].mode,
        AxisMode::Limited {
            lower: -1.0,
            upper: 1.0
        }
    );
    assert_eq!(
        axes[3].drive,
        Some(AxisDrive::Motor {
            velocity: 4.0,
            max_force: 50.0
        })
    );
    assert!(axes[..3].iter().all(|a| a.is_locked()));
}

#[test]
fn a_track_that_changes_the_type_is_refused() {
    let mut setup = wheel(hinge(0.0), 10);
    setup.constraint_tracks = vec![ConstraintTrack {
        constraint: ConstraintId(JOINT),
        first_frame: 1,
        kinds: vec![hinge(0.0), ConstraintKind::Ball],
        enabled: Vec::new(),
    }];
    let e = setup.validate().unwrap_err().to_string();
    assert!(e.contains("changes its type"), "{e}");
    setup.constraint_tracks[0].kinds = Vec::new();
    let e = setup.validate().unwrap_err().to_string();
    assert!(e.contains("is empty"), "{e}");
}

#[test]
fn constraint_tracks_leave_the_static_hash_alone() {
    let plain = wheel(hinge(0.0), 20);
    let mut keyed = plain.clone();
    keyed.constraint_tracks = vec![ramp(20)];
    assert_eq!(plain.static_hash(), keyed.static_hash());
    assert_ne!(plain.setup_hash(), keyed.setup_hash());
}
