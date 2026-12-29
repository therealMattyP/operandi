//! Emitting from elements (element_emit.rs): particles are born where a
//! particle system's, cloth's, material body's, liquid's or body's
//! elements have the emitter's value above 0 at the end of the frame
//! before, `rate × value` each (a fraction by chance, the same every run),
//! with the element's velocity times Inherit and its values; fireworks
//! burst in three stages by `generation`; a resumed run emits the same;
//! and the setups that are refused.

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::rules::{RuleDesc, RuleTarget};
use crate::test_scenes::*;
use crate::values::{GENERATION, REMOVE};
use crate::*;

/// The particles that emit, and the ones they emit.
const SOURCE: u64 = 500;
const SPARKS: u64 = 510;
const CUBE: BodyId = BodyId(100);
/// The frame the source particles are made on (the run starts on 1).
const MADE: i32 = 2;
const SPOTS: [Vec3; 3] = [[0.0, 1.0, 0.0], [0.5, 1.2, 0.0], [-0.4, 0.8, 0.3]];

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

/// A system that floats where it is put: no gravity, drag or collisions.
fn floating(id: u64) -> ParticleSystemDesc {
    let mut system = ParticleSystemDesc::new(ParticleSystemId(id));
    system.collide = false;
    system.gravity_scale = 0.0;
    system.drag = 0.0;
    system
}

/// One still particle at each of `spots`, made on frame [`MADE`], living
/// to the end.
fn sources(spots: &[Vec3]) -> ParticleSystemDesc {
    let mut system = floating(SOURCE);
    for (k, at) in spots.iter().enumerate() {
        let mut e = EmitterDesc::new(EmitterId(600 + k as u64), Pose::at(*at), MADE, MADE);
        e.rate = 0.0;
        e.burst = 1;
        e.speed = 0.0;
        e.lifetime = 0.0;
        system.emitters.push(e);
    }
    system
}

/// An emitter that emits `rate` particles per unit of `value` from the
/// elements of `from`, still (no speed, no spread), all frames.
fn from_elements(id: u64, from: RuleTarget, value: &str, rate: f32) -> EmitterDesc {
    let mut e = EmitterDesc::new(EmitterId(id), Pose::at([0.0; 3]), 1, 1000);
    e.source = EmitterSource::Elements {
        from,
        value: value.into(),
        inherit_values: true,
    };
    e.rate = rate;
    e.speed = 0.0;
    e.spread = 0.0;
    e.lifetime = 0.0;
    e
}

/// A system [`SPARKS`] fed by one [`from_elements`] emitter.
fn sparks(from: RuleTarget, value: &str, rate: f32) -> ParticleSystemDesc {
    let mut system = floating(SPARKS);
    system.emitters.push(from_elements(700, from, value, rate));
    system
}

fn rule(target: RuleTarget, set: &str, to: &str) -> RuleDesc {
    RuleDesc {
        every_substep: false,
        name: set.into(),
        target,
        when: String::new(),
        set: set.into(),
        to: to.into(),
        points: Vec::new(),
        fields: Vec::new(),
    }
}

const ON_SOURCE: RuleTarget = RuleTarget::Particles(ParticleSystemId(SOURCE));

/// The ground, the [`sources`] at [`SPOTS`] and `rules` on them, and
/// sparks from them by `burst`.
fn bursting(rules: Vec<RuleDesc>, rate: f32, frames: i32) -> SimSetup {
    let mut setup = falling_cubes(0, frames);
    setup.particles.push(sources(&SPOTS));
    setup.particles.push(sparks(ON_SOURCE, "burst", rate));
    setup.rules = rules;
    setup
}

fn system(sim: &Simulation, frame: i32, id: u64) -> ParticleFrame {
    let state = &sim.frame(frame).unwrap().state;
    (state.particles.iter())
        .find(|p| p.system == ParticleSystemId(id))
        .expect("the system")
        .clone()
}

fn near(a: Vec3, b: Vec3, tolerance: f32) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= tolerance)
}

#[test]
fn particles_are_born_where_a_value_is_set_the_frame_before() {
    let at_five = rule(ON_SOURCE, "burst", "frame == 5");
    let sim = run(bursting(vec![at_five], 4.0, 8), 8);
    assert!(
        system(&sim, 5, SPARKS).is_empty(),
        "set at the end of frame 5"
    );
    let born = system(&sim, 6, SPARKS);
    assert_eq!(born.len(), 4 * SPOTS.len(), "4 per source");
    for at in SPOTS {
        let here = born
            .positions
            .iter()
            .filter(|p| near(**p, at, 1e-6))
            .count();
        assert_eq!(here, 4, "4 still sparks at {at:?}");
    }
    assert_eq!(system(&sim, 8, SPARKS).len(), born.len(), "only once");
}

#[test]
fn a_fraction_emits_by_chance_the_same_every_run() {
    let spots: Vec<Vec3> = (0..200).map(|k| [k as f32 * 0.01, 1.0, 0.0]).collect();
    let mut setup = falling_cubes(0, 12);
    setup.particles.push(sources(&spots));
    setup.particles.push(sparks(ON_SOURCE, "burst", 1.0));
    setup.rules = vec![rule(ON_SOURCE, "burst", "0.25")];
    let a = run(setup.clone(), 12);
    // Frames 3 to 12 emit: 10 frames of 200 sources at a quarter each.
    let born = system(&a, 12, SPARKS);
    let expected = 10.0 * 200.0 * 0.25;
    let share = born.len() as f32 / expected;
    assert!(
        (0.9..1.1).contains(&share),
        "{} born, {expected} expected",
        born.len()
    );
    assert_eq!(
        system(&run(setup, 12), 12, SPARKS),
        born,
        "the same every run"
    );
}

#[test]
fn new_particles_take_the_elements_values_and_count_generations() {
    for inherit in [true, false] {
        let mut setup = bursting(
            vec![
                rule(ON_SOURCE, "heat", "7"),
                rule(ON_SOURCE, "burst", "frame == 3"),
                rule(ON_SOURCE, REMOVE, "@burst"),
            ],
            2.0,
            6,
        );
        let e = &mut setup.particles[1].emitters[0];
        e.values = vec![("glow".into(), 2.0)];
        let EmitterSource::Elements { inherit_values, .. } = &mut e.source else {
            unreachable!()
        };
        *inherit_values = inherit;
        let sim = run(setup, 6);
        assert!(
            system(&sim, 4, SOURCE).is_empty(),
            "the sources are removed"
        );
        let born = system(&sim, 5, SPARKS);
        assert_eq!(born.len(), 2 * SPOTS.len(), "emitted before they went");
        let all = |name: &str, want: f32| {
            let n = born.len();
            (0..n).all(|i| born.values.value(name, i) == want)
        };
        assert!(all(GENERATION, 1.0), "the sources' generation 0, plus 1");
        assert!(all(REMOVE, 0.0) && all("burst", 0.0), "not what made them");
        assert!(
            all("heat", if inherit { 7.0 } else { 0.0 }),
            "inherit {inherit}"
        );
        assert!(all("glow", 2.0), "the emitter's own values");
    }
}

#[test]
fn fireworks_burst_in_three_stages() {
    let mut rocket = floating(SOURCE);
    let mut launch = EmitterDesc::new(EmitterId(600), Pose::at([0.0, 1.0, 0.0]), MADE, MADE);
    launch.rate = 0.0;
    launch.burst = 1;
    launch.speed = 0.0;
    launch.lifetime = 0.0;
    rocket.emitters.push(launch);
    let mut burst = from_elements(601, ON_SOURCE, "burst", 6.0);
    burst.speed = 2.0;
    burst.spread = std::f32::consts::PI;
    rocket.emitters.push(burst);
    let mut setup = falling_cubes(0, 24);
    setup.particles.push(rocket);
    setup.rules = vec![
        rule(ON_SOURCE, "burst", "@age > 0.1 && @generation < 2"),
        rule(ON_SOURCE, REMOVE, "@burst"),
    ];
    let sim = run(setup, 24);
    let count = |frame: i32, generation: f32| {
        let p = system(&sim, frame, SOURCE);
        (0..p.len())
            .filter(|&i| p.values.value(GENERATION, i) == generation)
            .count()
    };
    assert_eq!((count(4, 0.0), count(4, 1.0)), (1, 0), "the rocket rises");
    let middle = (3..24).find(|&f| count(f, 1.0) == 6).expect("six sparks");
    assert_eq!(count(middle, 0.0), 0, "the rocket burst and went");
    assert_eq!(
        (count(24, 0.0), count(24, 1.0), count(24, 2.0)),
        (0, 0, 36),
        "each spark burst into six once"
    );
}

#[test]
fn cloth_points_shed_particles_with_their_motion() {
    use crate::cloth_tests::{CLOTH, cloth, grid, scene};
    let (points, triangles) = grid(5, 1.0, [0.0, 2.0, 0.0], true);
    let count = points.len();
    let mut setup = scene(ClothDesc::new(ClothId(CLOTH), points, triangles), 6);
    let target = RuleTarget::Cloth(ClothId(CLOTH));
    let mut ash = sparks(target, "ash", 1.0);
    ash.emitters[0].inherit = 1.0;
    setup.particles.push(ash);
    setup.rules = vec![rule(target, "ash", "frame == 3")];
    let sim = run(setup, 5);
    let points = cloth(&sim, 3);
    let born = system(&sim, 4, SPARKS);
    assert_eq!(born.len(), count, "one per point");
    let dt = 1.0 / 24.0;
    for (at, v) in points.positions.iter().zip(&points.velocities) {
        let moved = [at[0] + v[0] * dt, at[1] + v[1] * dt, at[2] + v[2] * dt];
        let found = (born.positions.iter().zip(&born.velocities))
            .any(|(p, w)| near(*p, moved, 1e-4) && near(*w, *v, 1e-5));
        assert!(found, "a spark left {at:?} at {v:?}");
    }
}

#[test]
fn liquid_and_material_particles_emit() {
    let liquid = {
        use crate::flip_tests::{dam, liquid, scene};
        let desc = dam();
        let target = RuleTarget::Liquid(desc.id);
        let mut setup = scene(desc, 5);
        setup.particles.push(sparks(target, "spray", 1.0));
        setup.rules = vec![rule(target, "spray", "frame == 3")];
        let sim = run(setup, 4);
        (liquid(&sim, 3).len(), system(&sim, 4, SPARKS).len())
    };
    assert!(liquid.0 > 0);
    assert_eq!(liquid.0, liquid.1, "a spark from every liquid particle");
    let material = {
        use crate::mpm_tests::{block, points, scene, slab};
        let desc = slab(
            MpmMaterial::sand(),
            block([-0.1, 0.0, -0.1], [0.1, 0.1, 0.1]),
        );
        let target = RuleTarget::Material(desc.id);
        let mut setup = scene(desc, 5);
        setup.particles.push(sparks(target, "dust", 1.0));
        setup.rules = vec![rule(target, "dust", "frame == 3")];
        let sim = run(setup, 4);
        (
            points(&sim, 3).positions.len(),
            system(&sim, 4, SPARKS).len(),
        )
    };
    assert!(material.0 > 0);
    assert_eq!(material.0, material.1, "a spark from every material point");
}

#[test]
fn bodies_emit_where_their_value_is_set() {
    for (from, want) in [(RuleTarget::Bodies, 6), (RuleTarget::Body(CUBE), 3)] {
        let mut setup = falling_cubes(2, 8);
        setup.bodies[2].start_pose.position[0] = 3.0;
        let mut steam = sparks(from, "pop", 3.0);
        steam.emitters[0].inherit = 1.0;
        setup.particles.push(steam);
        setup.rules = vec![rule(RuleTarget::Bodies, "pop", "frame == 6")];
        let sim = run(setup, 7);
        let born = system(&sim, 7, SPARKS);
        assert_eq!(born.len(), want, "from {from:?}");
        let cube = *sim.frame(6).unwrap().state.body(CUBE).unwrap();
        let v = cube.velocity.linear;
        let dt = 1.0 / 24.0;
        let p = cube.pose.position;
        let moved = [p[0] + v[0] * dt, p[1] + v[1] * dt, p[2] + v[2] * dt];
        let here = born
            .positions
            .iter()
            .filter(|q| near(**q, moved, 1e-4))
            .count();
        assert_eq!(here, 3, "three leave the cube with its motion");
    }
}

#[test]
fn a_resumed_run_emits_the_same() {
    let mut setup = bursting(vec![rule(ON_SOURCE, "burst", "rand() * 0.6")], 2.0, 10);
    setup.particles[1].emitters[0].speed = 1.0;
    setup.particles[1].emitters[0].spread = 1.0;
    setup.settings.checkpoint_interval = 4;
    let straight = run(setup.clone(), 10);
    let path = scratch("element-emit").join("e.opsim");
    run(setup.clone(), 5).save(&path, 1).unwrap();
    let mut resumed = Simulation::load(&path, 1, setup).unwrap();
    resumed
        .advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    let born = system(&straight, 10, SPARKS);
    assert!(!born.is_empty());
    assert_eq!(system(&resumed, 10, SPARKS), born);
}

#[test]
fn emitters_from_missing_elements_or_bad_names_are_refused() {
    let refused = |from: RuleTarget, value: &str| {
        let mut setup = falling_cubes(1, 3);
        setup.particles.push(sparks(from, value, 1.0));
        match Simulation::new(setup) {
            Err(e) => e.to_string(),
            Ok(_) => panic!("{from:?} {value:?} should be refused"),
        }
    };
    let missing = RuleTarget::Particles(ParticleSystemId(999));
    assert!(refused(missing, "burst").contains("doesn't have"));
    assert!(refused(RuleTarget::Body(GROUND_ID), "burst").contains("doesn't have"));
    assert!(refused(RuleTarget::Bodies, "a b").contains("letters, digits"));
    let mut fine = falling_cubes(1, 3);
    fine.particles
        .push(sparks(RuleTarget::Body(CUBE), "burst", 1.0));
    assert!(Simulation::new(fine).is_ok(), "a dynamic body emits");
}
