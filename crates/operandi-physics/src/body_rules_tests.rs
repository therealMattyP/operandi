//! Values and rules on rigid bodies (body_rules.rs): `active` holds a
//! body, `goal` pulls it to a place, a rule's velocity moves it, a rule
//! on one body leaves the others alone, a force with Scale by Value
//! pushes only the bodies with that value, and the values survive the cache
//! file and a resume.

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::rules::{RuleDesc, RuleTarget};
use crate::test_scenes::*;
use crate::values::{ACTIVE, GOAL};
use crate::*;

const FRAMES: i32 = 40;
/// The first cube of `falling_cubes`, starting at y = 1.
const CUBE: BodyId = BodyId(100);
/// The second, starting at y = 2.2.
const OTHER: BodyId = BodyId(101);

fn rule(target: RuleTarget, when: &str, set: &str, to: &str) -> RuleDesc {
    RuleDesc {
        every_substep: false,
        name: set.into(),
        target,
        when: when.into(),
        set: set.into(),
        to: to.into(),
        points: Vec::new(),
        fields: Vec::new(),
    }
}

/// Two cubes apart (so they don't stack) above the ground, with `rules`.
fn cubes(rules: Vec<RuleDesc>) -> SimSetup {
    let mut setup = falling_cubes(2, FRAMES);
    setup.bodies[2].start_pose.position[0] = 3.0;
    setup.rules = rules;
    setup
}

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn height(sim: &Simulation, frame: i32, body: BodyId) -> f32 {
    let state = &sim.frame(frame).unwrap().state;
    state.body(body).unwrap().pose.position[1]
}

/// An upward push of twice gravity that scales by `lift`.
fn lift_force() -> ForceDesc {
    ForceDesc {
        id: ForceId(1),
        kind: ForceKind::Directional,
        frame: Pose::at([0.0; 3]),
        strength: 19.62,
        per_mass: true,
        falloff: None,
        bodies: None,
        track: None,
        surface: None,
        by_value: Some("lift".into()),
    }
}

both_solvers! {
    fn a_force_by_value_lifts_only_the_body_with_the_value() {
        let mut setup = cubes(vec![rule(RuleTarget::Body(OTHER), "", "lift", "1")]);
        setup.forces.push(lift_force());
        let sim = run(setup, 20);
        assert!(height(&sim, 20, OTHER) > 3.0, "lifted: {}", height(&sim, 20, OTHER));
        assert!(height(&sim, 20, CUBE) < 1.0, "falls: {}", height(&sim, 20, CUBE));
    }

    fn active_holds_a_body_until_a_rule_frees_it() {
        let free_at = 15;
        let to = format!("if(frame < {free_at}, 0, 1)");
        let sim = run(cubes(vec![rule(RuleTarget::Bodies, "", ACTIVE, &to)]), FRAMES);
        let start = height(&sim, 1, CUBE);
        assert!((height(&sim, free_at - 1, CUBE) - start).abs() < 1e-4, "held in the air");
        assert!(height(&sim, FRAMES, CUBE) < start - 0.3, "falls once active");
        let values = &sim.frame(free_at - 1).unwrap().state.body_values;
        assert_eq!(values.get(ACTIVE), Some(&[0.0, 0.0][..]));
    }

    fn goal_pulls_a_body_to_its_target_and_keeps_it_there() {
        let rules = vec![
            rule(RuleTarget::Body(CUBE), "", GOAL, "1"),
            rule(RuleTarget::Body(CUBE), "", "goalY", "3"),
        ];
        let sim = run(cubes(rules), FRAMES);
        let at = sim.frame(FRAMES).unwrap().state.body(CUBE).unwrap().pose.position;
        assert!((at[1] - 3.0).abs() < 0.05, "at its goal height: {at:?}");
        assert!(at[0].abs() < 0.05 && at[2].abs() < 0.05, "x and z from its start: {at:?}");
        assert!(height(&sim, FRAMES, OTHER) < 1.0, "the other one falls");
    }

    fn a_rule_on_one_body_moves_that_one_only() {
        let rules = vec![rule(RuleTarget::Body(OTHER), "frame < 10", "vy", "4")];
        let sim = run(cubes(rules), FRAMES);
        assert!(height(&sim, 10, OTHER) > 2.5, "pushed up");
        assert!(height(&sim, 10, CUBE) < 1.0, "falls");
        let values = &sim.frame(10).unwrap().state.body_values;
        assert!(values.is_empty(), "setting vy writes no value");
    }
}

#[test]
fn without_body_rules_nothing_changes() {
    use_method(SolverMethod::Rapier);
    let plain = run(cubes(Vec::new()), 10);
    // A rule on the bodies whose condition never holds.
    let idle = run(cubes(vec![rule(RuleTarget::Bodies, "0", "vy", "4")]), 10);
    for f in 1..=10 {
        let (a, b) = (plain.frame(f).unwrap(), idle.frame(f).unwrap());
        assert_eq!(a.state.bodies, b.state.bodies, "frame {f}");
        assert!(a.state.body_values.is_empty());
    }
}

#[test]
fn a_rule_needs_a_dynamic_body() {
    let rules = vec![rule(RuleTarget::Body(GROUND_ID), "", "vy", "1")];
    assert!(
        Simulation::new(cubes(rules)).is_err(),
        "the ground is static"
    );
    let rules = vec![rule(RuleTarget::Body(BodyId(999)), "", "vy", "1")];
    assert!(Simulation::new(cubes(rules)).is_err(), "no such body");
}

#[test]
fn body_values_survive_the_cache_file_and_a_resume_matches() {
    use_method(SolverMethod::Rapier);
    let rules = || {
        vec![
            rule(RuleTarget::Bodies, "", ACTIVE, "if(frame < 12, 0, 1)"),
            rule(RuleTarget::Bodies, "", "count", "@count + 1"),
        ]
    };
    let straight = run(cubes(rules()), FRAMES);
    let half = run(cubes(rules()), 8);
    let path = scratch("body-rules-resume").join("b.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, cubes(rules())).unwrap();
    assert_eq!(
        loaded.frame(8).unwrap().state.body_values,
        half.frame(8).unwrap().state.body_values,
        "read back"
    );
    loaded
        .advance_to(FRAMES, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [9, 12, FRAMES] {
        let (a, b) = (straight.frame(f).unwrap(), loaded.frame(f).unwrap());
        assert_eq!(a.state.body_values, b.state.body_values, "frame {f}");
        assert_eq!(a.state.bodies, b.state.bodies, "frame {f}");
    }
}
