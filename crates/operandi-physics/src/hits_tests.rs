//! Contacts as values (hits.rs): particles, cloth points and material
//! points that touch a body get `hit` and where, only when a rule reads
//! it, and rules can't set those names.

use std::sync::atomic::AtomicBool;

use crate::cloth_tests::{CLOTH, grid};
use crate::rules::{RuleDesc, RuleTarget};
use crate::test_scenes::*;
use crate::values::{HIT, HIT_AT, HIT_NORMAL, HIT_SPEED};
use crate::*;

const SYSTEM: u64 = 100;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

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

/// A ground (top at y = 0) and one still particle dropped from 1 m.
fn dropped() -> SimSetup {
    let (ground_body, ground_collider) = ground();
    let mut e = EmitterDesc::new(EmitterId(200), Pose::at([0.0, 1.0, 0.0]), 2, 40);
    e.rate = 0.0;
    e.burst = 1;
    e.speed = 0.0;
    e.lifetime = 0.0;
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.emitters.push(e);
    SimSetup {
        settings: settings(40),
        bodies: vec![ground_body],
        colliders: vec![ground_collider],
        kinematic_tracks: Vec::new(),
        constraint_tracks: Vec::new(),
        constraints: Vec::new(),
        flips: Vec::new(),
        forces: Vec::new(),
        goals: Vec::new(),
        hook_key: None,
        shape_hook_key: None,
        particles: vec![system],
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        rules: Vec::new(),
    }
}

fn particle(sim: &Simulation, frame: i32) -> ParticleFrame {
    let state = &sim.frame(frame).unwrap().state;
    state.particles[0].clone()
}

#[test]
fn a_particle_gets_hit_where_it_lands_and_a_rule_sees_it() {
    let mut setup = dropped();
    let target = RuleTarget::Particles(ParticleSystemId(SYSTEM));
    setup.rules = vec![rule(
        target,
        "@hit > 0",
        "landed",
        "if(@landed > 0, @landed, frame)",
    )];
    let sim = run(setup, 40);
    let early = particle(&sim, 3);
    assert_eq!(early.values.get(HIT), Some(&[0.0][..]), "in the air");
    let late = particle(&sim, 40);
    assert_eq!(late.values.value(HIT, 0), 1.0, "it lies on the ground");
    assert!(late.values.value(HIT_AT[1], 0).abs() < 1e-3, "on top of it");
    assert!((late.values.value(HIT_NORMAL[1], 0) - 1.0).abs() < 1e-3);
    assert!(late.values.value(HIT_SPEED, 0) < 0.5);
    let landed = late.values.value("landed", 0);
    assert!(
        landed > 3.0 && landed < 15.0,
        "the rule saw the landing: {landed}"
    );
}

#[test]
fn without_a_rule_that_reads_it_nothing_is_written() {
    let mut setup = dropped();
    let target = RuleTarget::Particles(ParticleSystemId(SYSTEM));
    setup.rules = vec![rule(target, "@y < 0.5", "low", "1")];
    let p = particle(&run(setup, 40), 40);
    assert!(p.values.get(HIT).is_none());
    assert!(p.values.get(HIT_AT[0]).is_none());
}

#[test]
fn cloth_points_on_the_ground_get_hit() {
    let (points, triangles) = grid(5, 1.0, [0.0, 0.3, 0.0], false);
    let desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    let mut setup = crate::cloth_tests::scene(desc, 30);
    let target = RuleTarget::Cloth(ClothId(CLOTH));
    setup.rules = vec![rule(target, "@hit > 0", "down", "1")];
    let sim = run(setup, 30);
    let c = &sim.frame(30).unwrap().state.cloths[0];
    let down = c.values.get("down").expect("down");
    assert!(
        down.iter().all(|&d| d == 1.0),
        "every point touched: {down:?}"
    );
    let start = &sim.frame(1).unwrap().state.cloths[0];
    assert!(start.values.get(HIT).unwrap().iter().all(|&h| h == 0.0));
}

#[test]
fn rules_cannot_set_a_hit_name() {
    let mut setup = dropped();
    let target = RuleTarget::Particles(ParticleSystemId(SYSTEM));
    setup.rules = vec![rule(target, "", HIT, "1")];
    let e = Simulation::new(setup).err().expect("refused");
    assert!(e.to_string().contains("can set a value"), "{e}");
}

#[test]
fn sand_on_the_ground_gets_hit_at_the_bottom_only() {
    use crate::mpm_tests::{MPM, column, points, run as run_mpm, scene, slab};
    let mut setup = scene(slab(MpmMaterial::sand(), column()), 3);
    let target = RuleTarget::Material(MpmId(MPM));
    setup.rules = vec![rule(target, "@hit > 0", "base", "1")];
    let p = points(&run_mpm(setup, 3), 3);
    let base = p.values.get("base").expect("base");
    for (x, b) in p.positions.iter().zip(base) {
        if x[1] > 0.2 {
            assert_eq!(*b, 0.0, "high up nothing touches: {x:?}");
        }
    }
    let low = (p.positions.iter().zip(base)).filter(|(x, _)| x[1] < 0.02);
    assert!(low.clone().count() > 0);
    assert!(
        low.clone().all(|(_, b)| *b == 1.0),
        "the bottom layer touches"
    );
}
