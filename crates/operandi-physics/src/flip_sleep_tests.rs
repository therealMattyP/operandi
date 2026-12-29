//! A liquid that starts asleep (flip_sleep.rs, #2519): it stands in its
//! starting shape until a moving body touches it or a rule wakes part of
//! it, then all of it flows. The tank's walls and a static block it
//! touches don't wake it.

use crate::flip_tests::{BLOCK, dam, liquid, run, scene};
use crate::rules::{RuleDesc, RuleTarget};
use crate::test_scenes::*;
use crate::values::SLEEP;
use crate::*;

const FRAMES: i32 = 16;
const BALL: u64 = 5;

fn asleep_dam() -> FlipDesc {
    let mut desc = dam();
    desc.values = vec![(SLEEP.into(), 1.0)];
    desc
}

/// The furthest the liquid reaches along +X.
fn front(f: &FlipFrame) -> f32 {
    f.positions.iter().map(|p| p[0]).fold(0.0, f32::max)
}

fn all_asleep(f: &FlipFrame) -> bool {
    f.values
        .get(SLEEP)
        .is_some_and(|s| s.iter().all(|v| *v > 0.5))
}

#[test]
fn an_asleep_liquid_stands_still_beside_a_static_block() {
    let mut setup = scene(asleep_dam(), FRAMES);
    // A static block right against the column's open side.
    setup
        .bodies
        .push(body(BLOCK, BodyKind::Static, [0.3, 0.1, 0.125]));
    setup.colliders.push(collider(
        BodyId(BLOCK),
        ColliderShape::Box {
            half_extents: [0.05, 0.1, 0.1],
        },
    ));
    let sim = run(setup, FRAMES);
    let first = liquid(&sim, 1);
    let last = liquid(&sim, FRAMES);
    assert_eq!(first.positions, last.positions, "it hasn't moved");
    assert!(last.velocities.iter().all(|v| *v == [0.0; 3]));
    assert!(all_asleep(&last));
    // Awake, the same column has run far along the tank by then.
    let awake = run(scene(dam(), FRAMES), FRAMES);
    assert!(front(&liquid(&awake, FRAMES)) > 0.4);
}

#[test]
fn a_falling_ball_wakes_the_whole_liquid() {
    let mut setup = scene(asleep_dam(), FRAMES);
    // A ball dropped onto the column's top (0.375 m).
    setup
        .bodies
        .push(body(BALL, BodyKind::Dynamic, [0.125, 0.48, 0.125]));
    setup.colliders.push(collider(
        BodyId(BALL),
        ColliderShape::Sphere { radius: 0.04 },
    ));
    let sim = run(setup, FRAMES);
    assert_eq!(
        liquid(&sim, 2).positions,
        liquid(&sim, 1).positions,
        "asleep until the ball gets there"
    );
    let last = liquid(&sim, FRAMES);
    assert!(!all_asleep(&last));
    assert!(
        last.values.get(SLEEP).unwrap().iter().all(|v| *v == 0.0),
        "all of it woke"
    );
    assert!(front(&last) > 0.3, "it flows: {}", front(&last));
}

#[test]
fn a_rule_waking_some_particles_wakes_all() {
    let mut setup = scene(asleep_dam(), FRAMES);
    setup.rules = vec![RuleDesc {
        every_substep: false,
        name: "wake".into(),
        target: RuleTarget::Liquid(dam().id),
        when: "@y > 0.3".into(),
        set: SLEEP.into(),
        to: "0".into(),
        points: Vec::new(),
        fields: Vec::new(),
    }];
    let sim = run(setup, FRAMES);
    let last = liquid(&sim, FRAMES);
    assert!(last.values.get(SLEEP).unwrap().iter().all(|v| *v <= 0.5));
    assert!(front(&last) > 0.3, "{}", front(&last));
}

#[test]
fn an_asleep_liquid_resumes_asleep_from_a_checkpoint() {
    let straight = run(scene(asleep_dam(), FRAMES), FRAMES);
    let mut sim = run(scene(asleep_dam(), FRAMES), 8);
    sim.advance_to(FRAMES, &std::sync::atomic::AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(liquid(&sim, FRAMES), liquid(&straight, FRAMES));
}
