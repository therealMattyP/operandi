//! Forces, goals and events (stage 3) on both solvers.

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const BOX: u64 = 10;
const OTHER: u64 = 11;
/// One second at 24 frames per second.
const SECOND: i32 = 25;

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

fn cube(id: u64, position: Vec3) -> (BodyDesc, ColliderDesc) {
    let shape = ColliderShape::Box {
        half_extents: [0.5; 3],
    };
    (
        body(id, BodyKind::Dynamic, position),
        collider(BodyId(id), shape),
    )
}

/// Cubes at `positions` (ids from `BOX` on), no gravity, `forces`.
fn floating(positions: &[Vec3], frames: i32, forces: Vec<ForceDesc>) -> SimSetup {
    let (bodies, colliders) = positions
        .iter()
        .enumerate()
        .map(|(i, &p)| cube(BOX + i as u64, p))
        .unzip();
    let mut settings = settings(frames);
    settings.gravity = [0.0; 3];
    SimSetup {
        settings,
        bodies,
        colliders,
        kinematic_tracks: Vec::new(),
        constraint_tracks: Vec::new(),
        constraints: Vec::new(),
        flips: Vec::new(),
        forces,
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

fn force(kind: ForceKind, strength: f32) -> ForceDesc {
    ForceDesc {
        by_value: None,
        id: ForceId(1),
        kind,
        frame: Pose::IDENTITY,
        strength,
        per_mass: true,
        falloff: None,
        bodies: None,
        track: None,
        surface: None,
    }
}

both_solvers! {
    fn a_directional_force_per_mass_accelerates_at_its_strength() {
        // 2 m/s² up for a second: 2 m/s, about 1 m.
        let sim = run(floating(&[[0.0; 3]], SECOND, vec![force(ForceKind::Directional, 2.0)]), SECOND);
        let s = state(&sim, SECOND, BOX);
        assert!((s.velocity.linear[1] - 2.0).abs() < 0.02, "{:?}", s.velocity);
        assert!((s.pose.position[1] - 1.0).abs() < 0.05, "{:?}", s.pose);
        assert!(s.velocity.linear[0].abs() < 1.0e-4 && s.velocity.linear[2].abs() < 1.0e-4);
    }

    fn a_force_in_newtons_moves_a_heavy_body_less() {
        // A unit cube of water is 1000 kg: 1000 N give it 1 m/s².
        let push = ForceDesc {
            per_mass: false,
            ..force(ForceKind::Directional, 1000.0)
        };
        let mut setup = floating(&[[0.0; 3], [3.0, 0.0, 0.0]], SECOND, vec![push]);
        setup.bodies[1].mass = MassSpec::Mass(4000.0);
        let sim = run(setup, SECOND);
        let light = state(&sim, SECOND, BOX).velocity.linear[1];
        let heavy = state(&sim, SECOND, OTHER).velocity.linear[1];
        assert!((light - 1.0).abs() < 0.02, "{light}");
        assert!((heavy - 0.25).abs() < 0.01, "{heavy}");
    }

    fn the_force_frame_turns_the_axis() {
        // The Y axis turned a quarter about Z points along -X.
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let push = ForceDesc {
            frame: Pose { position: [0.0; 3], rotation: [0.0, 0.0, half, half] },
            ..force(ForceKind::Directional, 1.0)
        };
        let sim = run(floating(&[[0.0; 3]], SECOND, vec![push]), SECOND);
        let v = state(&sim, SECOND, BOX).velocity.linear;
        assert!((v[0] + 1.0).abs() < 0.02 && v[1].abs() < 1.0e-3, "{v:?}");
    }

    fn a_falloff_leaves_bodies_outside_it_alone() {
        let push = ForceDesc {
            falloff: Some(ForceFalloff {
                region: FalloffRegion::Sphere { radius: 2.0 },
                curve: FalloffCurve::Linear,
                invert: false,
            }),
            ..force(ForceKind::Directional, 2.0)
        };
        // One at the centre, one well outside the sphere.
        let sim = run(floating(&[[0.0; 3], [10.0, 0.0, 0.0]], 6, vec![push]), 6);
        assert!(state(&sim, 6, BOX).velocity.linear[1] > 0.3);
        assert_eq!(state(&sim, 6, OTHER).velocity.linear, [0.0; 3]);
    }

    fn falloff_curves_and_invert_weigh_as_documented() {
        let at = |curve: FalloffCurve, invert: bool, x: f32| {
            let push = ForceDesc {
                falloff: Some(ForceFalloff {
                    region: FalloffRegion::Box { half_extents: [4.0, 100.0, 100.0] },
                    curve,
                    invert,
                }),
                ..force(ForceKind::Directional, 24.0)
            };
            // One frame: a kick of strength × weight / 24.
            let sim = run(floating(&[[x, 0.0, 0.0]], 2, vec![push]), 2);
            state(&sim, 2, BOX).velocity.linear[1]
        };
        assert!((at(FalloffCurve::Linear, false, 2.0) - 0.5).abs() < 1.0e-3);
        assert!((at(FalloffCurve::EaseIn, false, 2.0) - 0.75).abs() < 1.0e-3);
        assert!((at(FalloffCurve::EaseOut, false, 2.0) - 0.25).abs() < 1.0e-3);
        assert!((at(FalloffCurve::Smooth, false, 2.0) - 0.5).abs() < 1.0e-3);
        assert!((at(FalloffCurve::Linear, true, 3.0) - 0.75).abs() < 1.0e-3);
    }

    fn radial_pushes_out_and_newton_pulls_in() {
        let out = run(floating(&[[3.0, 0.0, 0.0]], 12, vec![force(ForceKind::Radial, 1.0)]), 12);
        assert!(state(&out, 12, BOX).velocity.linear[0] > 0.4);
        let newton = force(ForceKind::Newton { softening: 0.1 }, 9.0);
        let near = run(floating(&[[3.0, 0.0, 0.0]], 12, vec![newton.clone()]), 12);
        let far = run(floating(&[[6.0, 0.0, 0.0]], 12, vec![newton]), 12);
        let (vn, vf) = (
            state(&near, 12, BOX).velocity.linear[0],
            state(&far, 12, BOX).velocity.linear[0],
        );
        assert!(vn < 0.0 && vf < 0.0, "both fall in: {vn} {vf}");
        // Twice as far: about a quarter of the pull.
        let ratio = vf / vn;
        assert!((ratio - 0.25).abs() < 0.03, "{ratio}");
    }

    fn drag_slows_a_moving_body_and_its_spin() {
        let mut setup = floating(&[[0.0; 3]], SECOND, vec![force(ForceKind::Drag { angular: 2.0 }, 2.0)]);
        setup.bodies[0].start_velocity = Velocity { linear: [4.0, 0.0, 0.0], angular: [0.0, 3.0, 0.0] };
        let sim = run(setup, SECOND);
        let v = state(&sim, SECOND, BOX).velocity;
        // e^-2 of the start after a second.
        let expected = 4.0 * (-2.0f32).exp();
        assert!((v.linear[0] - expected).abs() < 0.1, "{:?}", v.linear);
        assert!(v.angular[1] < 3.0 * 0.2 && v.angular[1] > 0.0, "{:?}", v.angular);
    }

    fn wind_brings_a_body_to_its_speed() {
        let wind = force(ForceKind::Wind { speed: 3.0 }, 4.0);
        let sim = run(floating(&[[0.0; 3]], 3 * SECOND, vec![wind]), 3 * SECOND);
        let v = state(&sim, 3 * SECOND, BOX).velocity.linear[1];
        assert!((v - 3.0).abs() < 0.05, "{v}");
    }

    fn a_vortex_turns_bodies_around_its_axis() {
        let vortex = force(ForceKind::Vortex { inward: 0.0 }, 1.0);
        let sim = run(floating(&[[3.0, 0.0, 0.0]], 6, vec![vortex]), 6);
        let v = state(&sim, 6, BOX).velocity.linear;
        // Counter-clockwise looking down +Y from above: at +X it moves to -Z.
        assert!(v[2] < -0.1 && v[0].abs() < 0.02 && v[1].abs() < 1.0e-4, "{v:?}");
    }

    fn turbulence_is_the_same_every_run_and_changes_with_its_seed() {
        let turbulence = |seed| ForceDesc {
            kind: ForceKind::Turbulence { frequency: 0.7, octaves: 3, seed, speed: 0.5 },
            ..force(ForceKind::Directional, 5.0)
        };
        let positions = [[0.3, 0.1, 0.2], [4.0, 0.0, 0.0], [0.0, 0.0, 4.0]];
        let a = run(floating(&positions, 12, vec![turbulence(3)]), 12);
        let b = run(floating(&positions, 12, vec![turbulence(3)]), 12);
        let c = run(floating(&positions, 12, vec![turbulence(4)]), 12);
        assert_eq!(a.frame(12).unwrap().state, b.frame(12).unwrap().state);
        assert_ne!(a.frame(12).unwrap().state, c.frame(12).unwrap().state);
        let moved = (0..3).map(|i| length(state(&a, 12, BOX + i).velocity.linear));
        assert!(moved.clone().all(|m| m > 0.01), "every body is pushed");
    }

    fn a_force_reaches_only_the_bodies_it_names() {
        let push = ForceDesc {
            bodies: Some(vec![BodyId(OTHER)]),
            ..force(ForceKind::Directional, 2.0)
        };
        let sim = run(floating(&[[0.0; 3], [3.0, 0.0, 0.0]], 6, vec![push]), 6);
        assert_eq!(state(&sim, 6, BOX).velocity.linear, [0.0; 3]);
        assert!(state(&sim, 6, OTHER).velocity.linear[1] > 0.3);
    }

    fn an_animated_strength_switches_on_at_its_frame() {
        // Off for frames 1-12, on from 13.
        let mut strengths = vec![0.0; 12];
        strengths.push(2.0);
        let push = ForceDesc {
            track: Some(ForceTrack { first_frame: 1, frames: Vec::new(), strengths }),
            ..force(ForceKind::Directional, 99.0)
        };
        let sim = run(floating(&[[0.0; 3]], 24, vec![push]), 24);
        assert_eq!(state(&sim, 12, BOX).velocity.linear, [0.0; 3]);
        // Frames 13-24 at 2 m/s²: half a second, 1 m/s.
        let v = state(&sim, 24, BOX).velocity.linear[1];
        assert!((v - 1.0).abs() < 0.02, "{v}");
    }

    fn a_wind_wakes_a_resting_pile() {
        let mut setup = falling_cubes(3, 120);
        let sim = run(setup.clone(), 72);
        assert!(sim.frame(72).unwrap().state.bodies.iter().skip(1).all(|b| b.asleep), "settled");
        let mut strengths = vec![0.0; 72];
        strengths.push(6.0);
        setup.forces.push(ForceDesc {
            frame: Pose { position: [0.0; 3], rotation: [0.0, 0.0, -std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2] },
            track: Some(ForceTrack { first_frame: 1, frames: Vec::new(), strengths }),
            ..force(ForceKind::Wind { speed: 6.0 }, 0.0)
        });
        let sim = run(setup, 96);
        let moved = sim.frame(96).unwrap().state.bodies.iter().skip(1).any(|b| b.pose.position[0] > 1.0);
        assert!(moved, "the wind blew a cube along +X");
    }

    fn a_goal_pulls_a_body_to_its_pose_and_holds_it() {
        let mut setup = floating(&[[0.0; 3]], 3 * SECOND, Vec::new());
        setup.settings.gravity = EARTH_GRAVITY;
        let turned = [0.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, std::f32::consts::FRAC_1_SQRT_2];
        setup.goals.push(GoalDesc {
            body: BodyId(BOX),
            first_frame: 1,
            poses: vec![Pose { position: [2.0, 1.0, 0.0], rotation: turned }],
            stiffness: 400.0,
            damping: 40.0,
            angular_stiffness: 400.0,
            angular_damping: 40.0,
        });
        let sim = run(setup, 3 * SECOND);
        let s = state(&sim, 3 * SECOND, BOX);
        let p = s.pose.position;
        // Gravity sags it a little: 9.81 / 400 m.
        assert!((p[0] - 2.0).abs() < 0.01 && (p[1] - 1.0).abs() < 0.05, "{p:?}");
        let dot: f32 = (0..4).map(|i| s.pose.rotation[i] * turned[i]).sum();
        assert!(dot.abs() > 0.999, "{:?}", s.pose.rotation);
    }

    fn a_resumed_run_with_forces_carries_on_exactly() {
        let setup = || {
            let turbulence = ForceDesc {
                kind: ForceKind::Turbulence { frequency: 0.5, octaves: 2, seed: 9, speed: 1.0 },
                ..force(ForceKind::Directional, 4.0)
            };
            let mut s = floating(&[[0.0; 3], [2.0, 0.0, 0.0]], 40, vec![turbulence, ForceDesc { id: ForceId(2), ..force(ForceKind::Drag { angular: 0.5 }, 0.5) }]);
            s.settings.checkpoint_interval = 10;
            s
        };
        let straight = run(setup(), 40);
        let path = scratch("forces-resume").join("scene.opsim");
        run(setup(), 20).save(&path, 1).unwrap();
        let mut resumed = Simulation::load(&path, 1, setup()).unwrap();
        resumed.advance_to(40, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(straight.frame(40).unwrap().state, resumed.frame(40).unwrap().state);
    }

    fn a_landing_is_an_impact_event_once() {
        let sim = run(falling_cubes(1, 48), 48);
        let mut impacts = Vec::new();
        for f in 2..=48 {
            let events = events_between(sim.frame(f - 1), sim.frame(f).unwrap(), 1.0);
            impacts.extend(events.into_iter().map(|e| (f, e)));
        }
        assert_eq!(impacts.len(), 1, "{impacts:?}");
        let (_, SimEvent::Impact { bodies, impulse, .. }) = impacts[0] else {
            panic!("an impact");
        };
        assert_eq!(bodies[0], GROUND_ID);
        assert!(impulse >= 1.0);
    }
}

#[test]
fn a_broken_constraint_is_an_event_on_its_frame() {
    let now = FrameState {
        frame: 5,
        bodies: Vec::new(),
        broken: vec![ConstraintId(3)],
        flips: Vec::new(),
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        shapes: Vec::new(),
        body_values: Default::default(),
        constraint_values: Default::default(),
    };
    let before = FrameState {
        frame: 4,
        bodies: Vec::new(),
        broken: Vec::new(),
        flips: Vec::new(),
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        shapes: Vec::new(),
        body_values: Default::default(),
        constraint_values: Default::default(),
    };
    let view = |state| FrameView {
        state,
        contacts: &[],
        status: FrameStatus::Valid,
    };
    let events = events_between(Some(view(&before)), view(&now), 0.0);
    assert_eq!(
        events,
        vec![SimEvent::Broke {
            constraint: ConstraintId(3)
        }]
    );
    assert!(events_between(Some(view(&now)), view(&now), 0.0).is_empty());
}

#[test]
fn bad_forces_and_goals_are_refused_with_a_reason() {
    let refused = |setup: SimSetup| setup.validate().unwrap_err().to_string();
    let bad = force(ForceKind::Newton { softening: -1.0 }, 1.0);
    assert!(refused(floating(&[[0.0; 3]], 2, vec![bad])).contains("force 1"));
    let missing = ForceDesc {
        bodies: Some(vec![BodyId(99)]),
        ..force(ForceKind::Directional, 1.0)
    };
    assert!(refused(floating(&[[0.0; 3]], 2, vec![missing])).contains("missing body 99"));
    let flat = ForceDesc {
        falloff: Some(ForceFalloff {
            region: FalloffRegion::Sphere { radius: 0.0 },
            curve: FalloffCurve::Linear,
            invert: false,
        }),
        ..force(ForceKind::Directional, 1.0)
    };
    assert!(refused(floating(&[[0.0; 3]], 2, vec![flat])).contains("falloff"));
    let twice = vec![
        force(ForceKind::Radial, 1.0),
        force(ForceKind::Drag { angular: 0.0 }, 1.0),
    ];
    assert!(refused(floating(&[[0.0; 3]], 2, twice)).contains("twice"));
    let mut on_ground = falling_cubes(1, 2);
    on_ground.goals.push(GoalDesc {
        body: GROUND_ID,
        first_frame: 1,
        poses: vec![Pose::IDENTITY],
        stiffness: 1.0,
        damping: 1.0,
        angular_stiffness: 0.0,
        angular_damping: 0.0,
    });
    assert!(refused(on_ground).contains("not dynamic"));
}

#[test]
fn a_setup_without_forces_keeps_its_hash() {
    // Forces and goals are left out of the serialised form while empty.
    let json = serde_json::to_string(&falling_cubes(2, 10)).unwrap();
    assert!(!json.contains("forces") && !json.contains("goals"));
}

/// Lifts the body with this id at 3 m/s², nothing else.
struct Lift(u64);

impl hooks::StepHook for Lift {
    fn key(&self) -> u64 {
        self.0
    }
    fn pushes(&self, step: &hooks::HookStep<'_>) -> Vec<hooks::HookPush> {
        step.bodies
            .iter()
            .filter(|b| b.id == BodyId(self.0))
            .map(|b| hooks::HookPush {
                body: b.id,
                linear: [0.0, 3.0 * step.h, 0.0],
                angular: [0.0; 3],
                torque: [0.0; 3],
            })
            .collect()
    }
}

#[test]
fn a_step_hook_pushes_bodies_and_its_key_guards_the_cache() {
    use std::sync::Arc;
    let mut setup = floating(&[[0.0; 3], [3.0, 0.0, 0.0]], SECOND, Vec::new());
    setup.hook_key = Some(OTHER);
    let mut sim = Simulation::new(setup.clone()).unwrap();
    let never = AtomicBool::new(false);
    let refused = sim.advance_to(SECOND, &never, |_| {}).unwrap_err();
    assert!(refused.to_string().contains("hook"), "{refused}");
    sim.set_hook(Some(Arc::new(Lift(OTHER))));
    sim.advance_to(SECOND, &never, |_| {}).unwrap();
    assert_eq!(state(&sim, SECOND, BOX).velocity.linear, [0.0; 3]);
    let v = state(&sim, SECOND, OTHER).velocity.linear[1];
    assert!((v - 3.0).abs() < 0.02, "{v}");
    // A hook with another key doesn't run on these frames.
    sim.set_hook(Some(Arc::new(Lift(BOX))));
    assert!(sim.advance_to(SECOND, &never, |_| {}).is_err());
    // A new key in the setup makes the frames stale, and the new hook runs.
    setup.hook_key = Some(BOX);
    sim.update_setup(setup, 1).unwrap();
    sim.advance_to(SECOND, &never, |_| {}).unwrap();
    assert!(state(&sim, SECOND, BOX).velocity.linear[1] > 2.9);
    assert_eq!(state(&sim, SECOND, OTHER).velocity.linear, [0.0; 3]);
}
