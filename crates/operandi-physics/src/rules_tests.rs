//! Simulation rules (rules.rs): a moving point that wakes sleeping
//! particles, a rule that pushes hot particles up, a value counted up
//! every frame, rules on material points, random numbers that stay the
//! same run to run, and the setups that are refused.

use std::sync::atomic::AtomicBool;

use crate::rules::{RuleDesc, RulePoint, RuleTarget};
use crate::test_scenes::*;
use crate::values::SLEEP;
use crate::*;

const SYSTEM: u64 = 100;
const EMITTER: u64 = 200;
const FRAMES: i32 = 24;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn particles(sim: &Simulation, frame: i32) -> ParticleFrame {
    let p = sim.frame(frame).unwrap().state.particles[0].clone();
    assert_eq!(p.len(), 11, "frame {frame}");
    p
}

/// 11 particles on a line along x at y = 1, from x = 0 to 1, made on
/// frame 2 with `values`, living to the end, no colliders.
fn row(values: &[(&str, f32)]) -> SimSetup {
    let mut e = EmitterDesc::new(EmitterId(EMITTER), Pose::at([0.5, 1.0, 0.0]), 2, 2);
    e.source = EmitterSource::Box {
        half_extents: [0.5, 0.0, 0.0],
    };
    e.rate = 0.0;
    e.burst = 11;
    e.speed = 0.0;
    e.lifetime = 0.0;
    e.values = values.iter().map(|(n, v)| (n.to_string(), *v)).collect();
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.collide = false;
    system.emitters.push(e);
    let mut setup = falling_cubes(0, FRAMES);
    setup.bodies.clear();
    setup.colliders.clear();
    setup.particles.push(system);
    setup
}

fn rule(when: &str, set: &str, to: &str) -> RuleDesc {
    RuleDesc {
        every_substep: false,
        name: "1".into(),
        target: RuleTarget::Particles(ParticleSystemId(SYSTEM)),
        when: when.into(),
        set: set.into(),
        to: to.into(),
        points: Vec::new(),
        fields: Vec::new(),
    }
}

/// A point that runs from x = 0 to x = 1 at y = 1 over the frames.
fn ember() -> RulePoint {
    RulePoint {
        name: "Ember".into(),
        first_frame: 1,
        positions: (1..=FRAMES)
            .map(|f| [(f - 1) as f32 / (FRAMES - 1) as f32, 1.0, 0.0])
            .collect(),
        follows: None,
    }
}

/// Sleeping particles wake where the ember has passed and fall; the ones
/// it hasn't reached yet stay up.
#[test]
fn a_moving_point_wakes_the_particles_it_passes() {
    let mut setup = row(&[(SLEEP, 1.0)]);
    let mut wake = rule("near(Ember) < 0.06", SLEEP, "0");
    wake.points.push(ember());
    setup.rules.push(wake);
    let sim = run(setup, 12);
    let p = particles(&sim, 12);
    // Frame 12: the ember is at x = 0.48.
    for (pos, sleep) in p.positions.iter().zip(p.values.get(SLEEP).unwrap()) {
        if pos[0] < 0.4 {
            assert_eq!(*sleep, 0.0, "{pos:?} woke");
            assert!(pos[1] < 0.99, "{pos:?} fell");
        } else if pos[0] > 0.55 {
            assert_eq!(*sleep, 1.0, "{pos:?} sleeps");
            assert_eq!(pos[1], 1.0, "{pos:?} stays");
        }
    }
}

/// A rule that sets the vertical speed of hot particles beats gravity;
/// the cold ones fall.
#[test]
fn a_rule_sets_velocity_where_it_holds() {
    let mut setup = row(&[]);
    setup.rules.push(rule("", "heat", "@x > 0.5"));
    setup.rules.push(rule("@heat > 0.5", "vy", "1"));
    let p = particles(&run(setup, 12), 12);
    for (pos, heat) in p.positions.iter().zip(p.values.get("heat").unwrap()) {
        assert_eq!(*heat, if pos[0] > 0.5 { 1.0 } else { 0.0 }, "{pos:?}");
        if *heat > 0.5 {
            assert!(pos[1] > 1.2, "{pos:?} rose");
        } else {
            assert!(pos[1] < 0.8, "{pos:?} fell");
        }
    }
}

/// A value counted up by dt every frame is the time since it started.
#[test]
fn a_counter_adds_up_the_time() {
    let mut setup = row(&[]);
    setup.rules.push(rule("", "clock", "@clock + dt"));
    let p = particles(&run(setup, 13), 13);
    let clock = p.values.get("clock").unwrap();
    // Made on frame 2, counted on frames 2 to 13.
    assert!(
        clock.iter().all(|c| (c - 12.0 / 24.0).abs() < 1e-4),
        "{clock:?}"
    );
}

/// rand() differs from particle to particle and frame to frame, and is
/// the same in two runs.
#[test]
fn random_numbers_spread_and_repeat() {
    let setup = || {
        let mut s = row(&[]);
        s.rules.push(rule("", "r", "rand()"));
        s
    };
    let a = particles(&run(setup(), 3), 3);
    let b = particles(&run(setup(), 3), 3);
    let (ra, rb) = (a.values.get("r").unwrap(), b.values.get("r").unwrap());
    assert_eq!(ra, rb);
    assert!(ra.iter().all(|r| (0.0..1.0).contains(r)));
    let mut sorted = ra.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted.dedup();
    assert_eq!(sorted.len(), ra.len(), "all different: {ra:?}");
    let later = particles(&run(setup(), 4), 4);
    assert_eq!(later.ids, a.ids);
    assert_ne!(later.values.get("r").unwrap(), ra);
}

/// A rule on sand puts the points above 0.2 m to sleep: the top of the
/// column stays, the rest slumps under it.
#[test]
fn rules_run_on_material_points() {
    use crate::mpm_tests::{block, points, scene, slab};
    let sand = slab(
        MpmMaterial::sand(),
        block([-0.1, 0.0, -0.05], [0.1, 0.4, 0.05]),
    );
    let id = sand.id;
    let mut setup = scene(sand, 12);
    let mut r = rule("@y > 0.3", SLEEP, "1");
    r.target = RuleTarget::Material(id);
    setup.rules.push(r);
    let sim = run(setup, 12);
    let (two, end) = (points(&sim, 2), points(&sim, 12));
    let asleep: Vec<usize> = (0..end.ids.len())
        .filter(|&i| end.values.value(SLEEP, i) > 0.5)
        .collect();
    assert!(!asleep.is_empty());
    for &i in &asleep {
        assert_eq!(end.positions[i], two.positions[i], "point {i} held still");
    }
}

#[test]
fn setups_with_bad_rules_are_refused() {
    let refused = |r: RuleDesc| {
        let mut setup = row(&[]);
        setup.rules.push(r);
        match Simulation::new(setup) {
            Err(e) => e.to_string(),
            Ok(_) => panic!("accepted"),
        }
    };
    let mut elsewhere = rule("", "heat", "1");
    elsewhere.target = RuleTarget::Particles(ParticleSystemId(9));
    assert!(refused(elsewhere).contains("isn't simulated"));
    assert!(refused(rule("@x >", "heat", "1")).contains("when: "));
    assert!(refused(rule("", "heat", "near(Nowhere)")).contains("has no track"));
    for name in ["stuck", "x", "age", "bad name", ""] {
        assert!(
            refused(rule("", name, "1")).contains("it can set"),
            "{name}"
        );
    }
    let mut broken = rule("", "heat", "near(Ember)");
    let mut p = ember();
    p.positions[3][0] = f32::NAN;
    broken.points.push(p);
    assert!(refused(broken).contains("isn't finite"));
}
