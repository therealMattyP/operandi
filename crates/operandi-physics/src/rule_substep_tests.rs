//! Rules that run every substep (rules.rs, PHYS-Q43): they run once per
//! particle substep with `dt` the substep's length, once-a-frame rules
//! still run once, and only particles take them.

use std::sync::atomic::AtomicBool;

use crate::rules::{RuleDesc, RuleTarget};
use crate::test_scenes::*;
use crate::*;

const SYSTEM: u64 = 100;
const SUBSTEPS: u32 = 5;

fn rule(target: RuleTarget, set: &str, to: &str, every_substep: bool) -> RuleDesc {
    RuleDesc {
        name: set.into(),
        target,
        when: String::new(),
        set: set.into(),
        to: to.into(),
        points: Vec::new(),
        fields: Vec::new(),
        every_substep,
    }
}

/// One still particle in the air, made at the start.
fn floating(rules: Vec<RuleDesc>) -> SimSetup {
    let mut e = EmitterDesc::new(EmitterId(200), Pose::at([0.0, 5.0, 0.0]), 2, 40);
    e.rate = 0.0;
    e.burst = 1;
    e.speed = 0.0;
    e.lifetime = 0.0;
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.emitters.push(e);
    let mut setup = falling_cubes(0, 10);
    setup.settings.substeps = SUBSTEPS;
    setup.bodies.clear();
    setup.colliders.clear();
    setup.particles = vec![system];
    setup.rules = rules;
    setup
}

fn value(sim: &Simulation, frame: i32, name: &str) -> f32 {
    let p = &sim.frame(frame).unwrap().state.particles[0];
    p.values.get(name).map_or(0.0, |v| v[0])
}

#[test]
fn a_substep_rule_runs_every_substep_and_dt_is_the_substep() {
    let target = RuleTarget::Particles(ParticleSystemId(SYSTEM));
    let setup = floating(vec![
        rule(target, "steps", "@steps + 1", true),
        rule(target, "frames", "@frames + 1", false),
        rule(target, "clock", "@clock + dt", true),
    ]);
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(6, &AtomicBool::new(false), |_| {}).unwrap();
    let per_frame = value(&sim, 6, "steps") - value(&sim, 5, "steps");
    assert_eq!(per_frame, SUBSTEPS as f32);
    assert_eq!(value(&sim, 6, "frames") - value(&sim, 5, "frames"), 1.0);
    let frame_seconds = sim.setup().settings.frame_rate.frame_seconds() as f32;
    let clock = value(&sim, 6, "clock") - value(&sim, 5, "clock");
    assert!((clock - frame_seconds).abs() < 1e-5, "{clock}");
}

#[test]
fn a_substep_rule_catches_what_a_frame_rule_misses() {
    // A fast particle crosses y = 4.9 within a frame: a substep rule sees
    // it there, a frame rule only before and after.
    let target = RuleTarget::Particles(ParticleSystemId(SYSTEM));
    let seen = |every| {
        let mut setup = floating(vec![
            rule(target, "vy", "-30", false),
            rule(target, "seen", "max(@seen, abs(@y - 4.0) < 0.15)", every),
        ]);
        setup.particles[0].emitters[0].speed = 0.0;
        let mut sim = Simulation::new(setup).unwrap();
        sim.advance_to(4, &AtomicBool::new(false), |_| {}).unwrap();
        (2..=4).map(|f| value(&sim, f, "seen")).fold(0.0, f32::max)
    };
    assert_eq!(seen(true), 1.0, "a substep lands within 0.15 of y = 4");
    assert_eq!(seen(false), 0.0, "frames step 1.25 m apart");
}

#[test]
fn only_particles_take_substep_rules() {
    let mut setup = falling_cubes(1, 10);
    setup.rules = vec![rule(RuleTarget::Bodies, "a", "1", true)];
    let Err(e) = Simulation::new(setup) else {
        panic!("refused");
    };
    let e = e.to_string();
    assert!(e.contains("every substep"), "{e}");
}
