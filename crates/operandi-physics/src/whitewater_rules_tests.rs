//! Whitewater as elements (plan B3, whitewater.rs): its particles age and
//! keep their values by id, the solver writes their kind, rules set
//! values and velocities and take particles out, a smoke source follows
//! the ones a rule marks (spray turns into mist), an emitter emits from
//! them, a whitewater that something reads is simulated with the rest
//! while one only rules read is still made again on its own, a cache
//! file keeps the values, and bad setups are refused.

use std::sync::atomic::AtomicBool;

use crate::flip_tests::{DX, dam, scene};
use crate::opsim_tests::scratch;
use crate::rules::{RuleDesc, RuleTarget};
use crate::simulation::STEPPED;
use crate::test_scenes::*;
use crate::values::REMOVE;
use crate::*;

/// The dam's liquid (flip_tests.rs).
const LIQUID: FlipId = FlipId(700);
const WHITE: WhitewaterId = WhitewaterId(900);
const SMOKE: SmokeId = SmokeId(950);
const DROPS: u64 = 960;
/// By this frame the dam has broken and run along the tank's floor.
const END: i32 = 16;

/// Whitewater that comes early and in numbers, so short runs show it.
fn lively() -> WhitewaterDesc {
    WhitewaterDesc {
        id: WHITE,
        liquid: LIQUID,
        trapped_air_rate: 2000.0,
        wave_crest_rate: 2000.0,
        speed_range: [0.2, 1.5],
        ..WhitewaterDesc::default()
    }
}

fn rule(when: &str, set: &str, to: &str) -> RuleDesc {
    RuleDesc {
        every_substep: false,
        name: set.into(),
        target: RuleTarget::Whitewater(WHITE),
        when: when.into(),
        set: set.into(),
        to: to.into(),
        points: Vec::new(),
        fields: Vec::new(),
    }
}

/// The dam break with a whitewater and `rules` on it.
fn splash(rules: Vec<RuleDesc>, frames: i32) -> SimSetup {
    let mut setup = scene(dam(), frames);
    setup.whitewaters.push(lively());
    setup.rules = rules;
    setup
}

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn white(sim: &Simulation, frame: i32) -> WhitewaterFrame {
    sim.frame(frame).unwrap().state.whitewaters[0].clone()
}

/// Cold air over the dam's tank, with one source that follows the
/// whitewater, `by_value` deciding which particles emit.
fn mist_domain(by_value: Option<&str>) -> SmokeDesc {
    let mut desc = SmokeDesc::new(SMOKE, [0.0; 3], [1.0, 0.5, 0.25], 0.05);
    desc.density_weight = 0.0;
    let mut source = SmokeSource::new(
        SmokeShape::Sphere { radius: 0.05 },
        Pose::at([0.9, 0.45, 0.2]),
    );
    source.temperature = 0.0;
    source.from = Some(SmokeFrom::Whitewater {
        whitewater: WHITE,
        radius: 0.03,
    });
    source.by_value = by_value.map(str::to_owned);
    desc.sources.push(source);
    desc
}

fn density(sim: &Simulation, frame: i32) -> f32 {
    let f = &sim.frame(frame).unwrap().state.smokes[0];
    f.voxels(SmokeChannel::Density).map(|(_, d)| d).sum()
}

#[test]
fn whitewater_particles_age_and_keep_their_values_by_id() {
    // Every particle gets a number from its id once and keeps it.
    let sim = run(splash(vec![rule("@age == 0", "tag", "@id * 2")], END), END);
    let end = white(&sim, END);
    assert!(end.len() > 100, "{}", end.len());
    assert!(end.is_consistent());
    let tags = end.values.get("tag").unwrap();
    for (i, id) in end.ids.iter().enumerate() {
        assert_eq!(tags[i], (*id as f32) * 2.0, "particle {id}");
    }
    // Ages count up a frame at a time from when the particle was made.
    let before = white(&sim, END - 1);
    let dt = settings(END).frame_rate.frame_seconds() as f32;
    let old = before
        .ids
        .iter()
        .position(|id| end.ids.contains(id))
        .unwrap();
    let now = end
        .ids
        .iter()
        .position(|id| *id == before.ids[old])
        .unwrap();
    assert!((end.ages[now] - before.ages[old] - dt).abs() < 1e-5);
    assert!(end.ages.contains(&0.0), "the new ones are 0");
}

#[test]
fn the_solver_writes_each_particles_kind_where_something_reads_it() {
    let sim = run(splash(vec![rule("", "seen", "1")], END), END);
    let end = white(&sim, END);
    let kinds = end.values.get(WHITEWATER_KIND).unwrap();
    for (k, kind) in kinds.iter().zip(&end.kinds) {
        assert_eq!(*k, kind.number());
    }
    assert!(end.count(WhitewaterKind::Spray) > 0);
    assert!(end.count(WhitewaterKind::Foam) + end.count(WhitewaterKind::Bubble) > 0);
    // Without a reader it carries no values at all: the frames are as
    // they were before whitewater had values.
    let plain = run(splash(Vec::new(), END), END);
    assert!(white(&plain, END).values.is_empty());
}

#[test]
fn a_rule_takes_out_whitewater_and_steers_it() {
    let plain = run(splash(Vec::new(), END), END);
    assert!(white(&plain, END).count(WhitewaterKind::Spray) > 0);
    // Spray is taken out the frame it is spray.
    let rules = vec![rule(&format!("@{WHITEWATER_KIND} == 0"), REMOVE, "1")];
    let dry = run(splash(rules, END), END);
    for frame in 2..=END {
        assert_eq!(
            white(&dry, frame).count(WhitewaterKind::Spray),
            0,
            "{frame}"
        );
    }
    assert!(!white(&dry, END).is_empty(), "foam and bubbles stay");
    // Spray that is sent up climbs where the plain spray falls.
    let up = vec![rule(&format!("@{WHITEWATER_KIND} == 0"), "vy", "2")];
    let up = run(splash(up, END), END);
    let rise = |sim: &Simulation| {
        let w = white(sim, END);
        let spray = (w.kinds.iter().zip(&w.velocities))
            .filter(|(k, _)| **k == WhitewaterKind::Spray)
            .map(|(_, v)| v[1]);
        spray.clone().sum::<f32>() / spray.count().max(1) as f32
    };
    assert!(rise(&up) > 1.0, "{}", rise(&up));
    assert!(rise(&plain) < rise(&up));
}

/// The waterfall's way to mist: spray that has flown a while is marked
/// as mist, a smoke source follows what is marked, and the marked spray
/// goes a little later. Built from rules and a source alone.
fn misty(frames: i32) -> SimSetup {
    let spray = format!("@{WHITEWATER_KIND} == 0");
    let mut setup = splash(
        vec![
            rule(&format!("{spray} && @age > 0.05"), "mist", "1"),
            rule("@mist > 0.5 && @age > 0.2", REMOVE, "1"),
        ],
        frames,
    );
    setup.smokes.push(mist_domain(Some("mist")));
    setup
}

#[test]
fn spray_turns_into_mist_by_rules_and_a_smoke_source() {
    let sim = run(misty(END), END);
    assert!(density(&sim, END) > 0.0, "the marked spray makes mist");
    let end = white(&sim, END);
    let mist = end.values.get("mist").unwrap();
    for (m, age) in mist.iter().zip(&end.ages) {
        if *m > 0.5 {
            assert!(*age <= 0.2 + 1e-4, "marked spray goes");
        }
    }
    // Nothing is marked: no mist, though there is spray.
    let mut unmarked = splash(Vec::new(), END);
    unmarked.smokes.push(mist_domain(Some("mist")));
    let unmarked = run(unmarked, END);
    assert!(white(&unmarked, END).count(WhitewaterKind::Spray) > 0);
    assert_eq!(density(&unmarked, END), 0.0);
    // Without a value every particle emits, foam and bubbles too.
    let mut all = splash(Vec::new(), END);
    all.smokes.push(mist_domain(None));
    assert!(density(&run(all, END), END) > density(&sim, END));
}

#[test]
fn an_emitter_emits_from_whitewater_and_inherits_its_kind() {
    let mut drops = ParticleSystemDesc::new(ParticleSystemId(DROPS));
    drops.collide = false;
    let mut e = EmitterDesc::new(EmitterId(961), Pose::at([0.0; 3]), 1, 1000);
    e.source = EmitterSource::Elements {
        from: RuleTarget::Whitewater(WHITE),
        value: "drip".into(),
        inherit_values: true,
    };
    e.rate = 1.0;
    e.speed = 0.0;
    e.spread = 0.0;
    drops.emitters.push(e);
    let rules = vec![rule("", "drip", &format!("@{WHITEWATER_KIND} == 0"))];
    let mut setup = splash(rules, END);
    setup.particles.push(drops);
    let sim = run(setup, END);
    let p = &sim.frame(END).unwrap().state.particles[0];
    assert!(p.len() > 10, "{}", p.len());
    // Every drop came from spray and says so.
    let kinds = p.values.get(WHITEWATER_KIND).unwrap();
    assert!(kinds.iter().all(|&k| k == 0.0));
    // Born inside the tank (with a voxel to spare for the flight since).
    assert!(p.positions.iter().all(|q| q[0] > -DX && q[0] < 1.0 + DX));
}

#[test]
fn whitewater_that_reaches_out_is_simulated_with_the_rest() {
    let fresh = run(misty(8), 8);
    // A change to its rules alone: only the whitewater is made again
    // while nothing else reads it.
    let ruled = |to: &str| splash(vec![rule("", "tag", to)], 8);
    let mut sim = run(ruled("1"), 8);
    sim.update_setup(ruled("2"), 1).unwrap();
    STEPPED.with(|n| n.set(0));
    sim.advance_to(8, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(STEPPED.with(|n| n.get()), 0, "nothing stepped");
    assert!(
        white(&sim, 8)
            .values
            .get("tag")
            .unwrap()
            .iter()
            .all(|&t| t == 2.0)
    );
    // A rule on it before a rule on something else: the other rule's
    // randomness goes by its place, so a change steps everything again.
    let ahead = |to: &str| {
        let mut liquid = rule("", "wet", "rand()");
        liquid.target = RuleTarget::Liquid(LIQUID);
        splash(vec![rule("", "tag", to), liquid], 8)
    };
    assert_ne!(
        ahead("1").hash_without_whitewater(),
        ahead("2").hash_without_whitewater()
    );
    // A smoke source follows it: a change steps everything again.
    assert!(misty(8).whitewater_reaches_out());
    assert!(!ruled("1").whitewater_reaches_out());
    let mut sim = fresh;
    let mut changed = misty(8);
    changed.whitewaters[0].seed = 3;
    sim.update_setup(changed.clone(), 1).unwrap();
    STEPPED.with(|n| n.set(0));
    sim.advance_to(8, &AtomicBool::new(false), |_| {}).unwrap();
    assert!(STEPPED.with(|n| n.get()) > 0, "stepped again");
    assert_eq!(
        postcard::to_stdvec(&sim.frame(8).unwrap().state).unwrap(),
        postcard::to_stdvec(&run(changed, 8).frame(8).unwrap().state).unwrap(),
    );
}

#[test]
fn a_cache_file_keeps_the_whitewaters_values_and_ages() {
    let sim = run(misty(10), 10);
    let dir = scratch("whitewater-values");
    let path = dir.join("white.opsim");
    sim.save(&path, 1).unwrap();
    let loaded = Simulation::load(&path, 1, misty(10)).unwrap();
    for frame in 1..=10 {
        assert_eq!(white(&loaded, frame), white(&sim, frame), "frame {frame}");
    }
    assert!(white(&loaded, 10).values.get("mist").is_some());
}

#[test]
fn bad_rules_on_whitewater_are_refused() {
    let refused = |setup: SimSetup, words: &str| {
        let message = Simulation::new(setup).err().expect("taken").to_string();
        assert!(message.contains(words), "{message}");
    };
    let mut missing = rule("", "tag", "1");
    missing.target = RuleTarget::Whitewater(WhitewaterId(1));
    refused(splash(vec![missing], 4), "isn't simulated");
    let mut substep = rule("", "tag", "1");
    substep.every_substep = true;
    refused(splash(vec![substep], 4), "every substep");
    let mut smoke = splash(Vec::new(), 4);
    let mut lost = mist_domain(None);
    lost.sources[0].from = Some(SmokeFrom::Whitewater {
        whitewater: WhitewaterId(1),
        radius: 0.03,
    });
    smoke.smokes.push(lost);
    refused(smoke, "whitewater 1");
}

#[test]
fn a_rule_reads_how_deep_a_particle_is_below_the_surface() {
    let sim = run(splash(vec![rule("", "under", "@depth > 0")], END), END);
    let end = white(&sim, END);
    let depths = end.values.get(WHITEWATER_DEPTH).expect("depth written");
    let under = end.values.get("under").unwrap();
    let most = WHITEWATER_DEPTH_REACH * DX;
    // Bubbles are under the surface, spray above it. A particle's kind
    // is taken where it starts its last substep, so a few that cross the
    // surface in it read the other side.
    let mut wrong = 0;
    for (i, kind) in end.kinds.iter().enumerate() {
        let d = depths[i];
        assert!((-most - 1e-5..=most + 1e-5).contains(&d), "{d}");
        assert_eq!(under[i], f32::from(d > 0.0));
        wrong += usize::from(match kind {
            WhitewaterKind::Bubble => d <= 0.0,
            WhitewaterKind::Spray => d >= 0.0,
            WhitewaterKind::Foam => false,
        });
    }
    assert!(wrong * 20 < end.len(), "{wrong} of {}", end.len());
    assert!(end.count(WhitewaterKind::Bubble) > 0);
    // Rules that don't read it leave it out.
    let plain = run(splash(vec![rule("", "seen", "1")], END), END);
    assert!(white(&plain, END).values.get(WHITEWATER_DEPTH).is_none());
}
