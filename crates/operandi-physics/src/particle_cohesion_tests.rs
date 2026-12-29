//! Particles that stick to each other (`particle_cohesion.rs`,
//! PHYS-Q72): a pair within reach pulls together and stays touching, a
//! pair further off is left alone, a particle hangs under a held one
//! when its cohesion beats its weight, and a sticky pour heaps up
//! instead of spreading over the ground.

use std::sync::atomic::AtomicBool;

use crate::test_scenes::*;
use crate::values::{COHESION, SLEEP};
use crate::*;

const SYSTEM: u64 = 100;
const FRAMES: i32 = 48;
const RADIUS: f32 = 0.05;

fn run(setup: SimSetup, to: i32) -> ParticleFrame {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim.frame(to).unwrap().state.particles[0].clone()
}

/// One still particle at `at` on frame 2 with `values`.
fn one(id: u64, at: Vec3, values: &[(&str, f32)]) -> EmitterDesc {
    let mut e = EmitterDesc::new(EmitterId(id), Pose::at(at), 2, 2);
    e.rate = 0.0;
    e.burst = 1;
    e.speed = 0.0;
    e.lifetime = 0.0;
    e.values = values.iter().map(|(n, v)| (n.to_string(), *v)).collect();
    e
}

/// A Keep Apart system of `emitters` over the ground.
fn scene(emitters: Vec<EmitterDesc>) -> SimSetup {
    let mut setup = falling_cubes(0, FRAMES);
    setup.bodies.retain(|b| b.id == GROUND_ID);
    setup.colliders.retain(|c| c.body == GROUND_ID);
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.radius = RADIUS;
    system.bounce = 0.0;
    system.keep_apart = true;
    system.emitters = emitters;
    setup.particles.push(system);
    setup
}

fn distance(p: &ParticleFrame) -> f32 {
    assert_eq!(p.len(), 2);
    let (a, b) = (p.positions[0], p.positions[1]);
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

/// Two still particles `gap` apart without gravity, both with `c`.
fn pair(gap: f32, c: f32) -> f32 {
    let values = [(COHESION, c)];
    let mut setup = scene(vec![
        one(200, [0.0, 2.0, 0.0], &values),
        one(201, [gap, 2.0, 0.0], &values),
    ]);
    setup.settings.gravity = [0.0; 3];
    distance(&run(setup, 30))
}

#[test]
fn a_pair_within_reach_pulls_together_and_stays_touching() {
    let touch = 2.0 * RADIUS;
    let d = pair(1.2 * touch, 50.0);
    assert!((d - touch).abs() < 0.03 * touch, "touching: {d}");
    let apart = pair(1.2 * touch, 0.0);
    assert!((apart - 1.2 * touch).abs() < 1e-4, "no cohesion: {apart}");
}

#[test]
fn a_pair_beyond_reach_is_left_alone() {
    let touch = 2.0 * RADIUS;
    let d = pair(1.4 * touch, 50.0);
    assert!((d - 1.4 * touch).abs() < 1e-4, "{d}");
}

/// Under a held particle, a particle hangs when `cohesion · π r²` beats
/// its weight (0.1 kg, r 0.05 m: about 125 Pa) and drops when it doesn't.
#[test]
fn a_particle_hangs_under_a_held_one_when_cohesion_beats_its_weight() {
    let hang = |c: f32| {
        let setup = scene(vec![
            one(200, [0.0, 2.0, 0.0], &[(SLEEP, 1.0), (COHESION, c)]),
            one(201, [0.0, 2.0 - 2.0 * RADIUS, 0.0], &[(COHESION, c)]),
        ]);
        let p = run(setup, FRAMES);
        p.positions[1][1]
    };
    let held = hang(250.0);
    assert!(held > 2.0 - 2.4 * RADIUS, "hangs on: {held}");
    let dropped = hang(60.0);
    assert!(dropped < 1.0, "too weak, it falls: {dropped}");
}

/// Poured in a stream on one spot, sticky particles heap up higher and
/// narrower than dry ones, which spread side by side over the ground.
#[test]
fn a_sticky_pour_heaps_up_instead_of_spreading() {
    let pour = |c: f32| {
        let mut e = one(200, [0.0, 0.5, 0.0], &[(COHESION, c)]);
        e.burst = 0;
        e.rate = 48.0;
        e.end = 22;
        let p = run(scene(vec![e]), FRAMES);
        assert!(p.len() > 30, "{}", p.len());
        assert!(p.positions.iter().flatten().all(|v| v.is_finite()));
        let top = p.positions.iter().map(|q| q[1]).fold(f32::MIN, f32::max);
        let wide = (p.positions.iter())
            .map(|q| q[0].hypot(q[2]))
            .fold(0.0f32, f32::max);
        (top, wide)
    };
    let (dry_top, dry_wide) = pour(0.0);
    let (wet_top, wet_wide) = pour(400.0);
    assert!(wet_top > dry_top + RADIUS, "{wet_top} vs {dry_top}");
    assert!(wet_wide < dry_wide, "{wet_wide} vs {dry_wide}");
}

/// A pour of many light, small sticky particles (foam bubbles) stays
/// about as far apart as dry ones: the pull of a crowd doesn't beat Keep
/// Apart and squash it into a few lumps.
#[test]
fn a_crowd_of_sticky_bubbles_does_not_squash_into_lumps() {
    let r = 0.0012;
    let spacing = |c: f32| {
        let mut e = one(200, [0.0, 0.05, 0.0], &[(COHESION, c)]);
        e.burst = 0;
        e.rate = 480.0;
        e.end = 30;
        e.speed = 0.05;
        e.spread = 1.0;
        let mut setup = scene(vec![e]);
        let s = &mut setup.particles[0];
        s.radius = r;
        s.mass = 1e-7;
        s.drag = 4.0;
        s.max_particles = 10_000;
        let p = run(setup, 36);
        let n = p.len();
        assert!(n > 400, "{n}");
        let mut nearest = vec![f32::MAX; n];
        for i in 0..n {
            for j in i + 1..n {
                let d = (0..3)
                    .map(|k| (p.positions[i][k] - p.positions[j][k]).powi(2))
                    .sum::<f32>()
                    .sqrt();
                nearest[i] = nearest[i].min(d);
                nearest[j] = nearest[j].min(d);
            }
        }
        nearest.sort_by(f32::total_cmp);
        nearest[n / 2] / (2.0 * r)
    };
    let dry = spacing(0.0);
    let wet = spacing(2.0);
    assert!(wet > 0.8 * dry, "{wet} vs {dry} of touching");
}

fn run_all(setup: SimSetup, to: i32) -> Vec<ParticleFrame> {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim.frame(to).unwrap().state.particles.clone()
}

/// With gravity turned to point away from the ground, a particle resting
/// on it clings on when `cohesion · π r²` beats its weight (about 125 Pa
/// here) and falls away when it doesn't.
#[test]
fn a_particle_clings_to_a_body_when_cohesion_beats_its_weight() {
    let cling = |c: f32| {
        let mut setup = scene(vec![one(200, [0.0, RADIUS, 0.0], &[(COHESION, c)])]);
        setup.settings.gravity = [0.0, 9.81, 0.0];
        run(setup, FRAMES).positions[0][1]
    };
    let held = cling(250.0);
    assert!(held < 1.3 * RADIUS, "clings on: {held}");
    let dropped = cling(60.0);
    assert!(dropped > 1.0, "too weak, it falls off: {dropped}");
    let dry = cling(0.0);
    assert!(dry > 1.0, "dry, it falls off: {dry}");
}

/// Two Particles items, one particle each, `gap` apart without gravity.
fn two_items(gap: f32, c: f32) -> f32 {
    let values = [(COHESION, c)];
    let mut setup = scene(vec![one(200, [0.0, 2.0, 0.0], &values)]);
    let mut other = setup.particles[0].clone();
    other.id = ParticleSystemId(SYSTEM + 1);
    other.emitters = vec![one(201, [gap, 2.0, 0.0], &values)];
    setup.particles.push(other);
    setup.settings.gravity = [0.0; 3];
    let p = run_all(setup, 30);
    let (a, b) = (p[0].positions[0], p[1].positions[0]);
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

#[test]
fn sticky_particles_of_two_items_pull_together_and_keep_apart() {
    let touch = 2.0 * RADIUS;
    let d = two_items(1.2 * touch, 50.0);
    assert!((d - touch).abs() < 0.05 * touch, "pulled to touching: {d}");
    let d = two_items(0.5 * touch, 50.0);
    assert!(d > 0.95 * touch, "kept apart: {d}");
    let dry = two_items(0.5 * touch, 0.0);
    assert!(
        (dry - 0.5 * touch).abs() < 1e-4,
        "dry ones pass as before: {dry}"
    );
}

/// `cohesionLoad` tells how hard a hanging particle pulls on its hold
/// (its weight over `cohesion · π r²`), and a rule that takes its
/// cohesion away once it is loaded past a share breaks it off for good.
#[test]
fn a_rule_on_cohesion_load_breaks_a_particle_off() {
    let hanging = |rule: Option<&str>| {
        let mut setup = scene(vec![
            one(200, [0.0, 2.0, 0.0], &[(SLEEP, 1.0), (COHESION, 250.0)]),
            one(201, [0.0, 2.0 - 2.0 * RADIUS, 0.0], &[(COHESION, 250.0)]),
        ]);
        if let Some(when) = rule {
            setup.rules = vec![crate::rules::RuleDesc {
                name: "break".into(),
                target: crate::rules::RuleTarget::Particles(ParticleSystemId(SYSTEM)),
                when: when.into(),
                set: COHESION.into(),
                to: "0".into(),
                points: Vec::new(),
                fields: Vec::new(),
                every_substep: false,
            }];
        }
        run(setup, FRAMES)
    };
    let p = hanging(None);
    let load = p.values.value(crate::values::COHESION_LOAD, 1);
    let weight = 0.1 * 9.81 / (250.0 * std::f32::consts::PI * RADIUS * RADIUS);
    assert!((load - weight).abs() < 0.1, "{load} vs {weight}");
    assert!(p.positions[1][1] > 1.85, "hangs: {:?}", p.positions[1]);
    let p = hanging(Some("@cohesionLoad > 0.3"));
    assert!(p.positions[1][1] < 1.0, "broke off: {:?}", p.positions[1]);
}
