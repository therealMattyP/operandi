//! Values and rules on liquid particles (flip_values.rs): given values
//! reach every particle, values follow their particle by id while the
//! liquid reseeds, particles the liquid refills itself with take their
//! neighbours' values, a rule's velocity moves the liquid, `remove`
//! takes particles out, and values survive the cache file and a resume.

use std::sync::atomic::AtomicBool;

use crate::flip_tests::{dam, liquid, run, scene};
use crate::opsim_tests::scratch;
use crate::rules::{RuleDesc, RuleTarget};
use crate::*;

const FRAMES: i32 = 8;

fn rule(when: &str, set: &str, to: &str) -> RuleDesc {
    RuleDesc {
        every_substep: false,
        name: set.into(),
        target: RuleTarget::Liquid(dam().id),
        when: when.into(),
        set: set.into(),
        to: to.into(),
        points: Vec::new(),
        fields: Vec::new(),
    }
}

fn with_rules(mut desc: FlipDesc, rules: Vec<RuleDesc>) -> SimSetup {
    desc.reseed = true;
    let mut setup = scene(desc, FRAMES);
    setup.rules = rules;
    setup
}

#[test]
fn given_values_reach_every_particle_and_follow_it_by_id() {
    let mut desc = dam();
    desc.values = vec![("heat".into(), 2.0)];
    // An open floor: particles leave inside each step.
    desc.closed_walls[2] = false;
    // Once set, `mark` is the particle's own id + 1: if values were
    // shuffled when particles come and go, some would not match.
    let mark = rule("", "mark", "if(@mark > 0, @mark, @id + 1)");
    let sim = run(with_rules(desc, vec![mark]), FRAMES);
    let mut changed = false;
    for f in 1..=FRAMES {
        let l = liquid(&sim, f);
        assert!(l.values.is_consistent(l.len()), "frame {f}");
        assert!(l.values.get("heat").unwrap().iter().all(|h| *h == 2.0));
        let marks = l.values.get("mark").unwrap();
        for (id, m) in l.ids.iter().zip(marks) {
            assert_eq!(*m, (*id + 1) as f32, "frame {f}, particle {id}");
        }
        changed |= l.ids != liquid(&sim, 1).ids;
    }
    assert!(changed, "particles left through the floor");
}

#[test]
fn a_rule_lifts_the_liquid_and_remove_takes_particles_out() {
    let still = run(with_rules(dam(), Vec::new()), FRAMES);
    let lifted = run(with_rules(dam(), vec![rule("", "vy", "1")]), FRAMES);
    let mean_y = |l: &FlipFrame| l.positions.iter().map(|p| p[1]).sum::<f32>() / l.len() as f32;
    assert!(mean_y(&liquid(&lifted, FRAMES)) > mean_y(&liquid(&still, FRAMES)) + 0.05);
    let cut = run(
        with_rules(dam(), vec![rule("@y > 0.2", "remove", "1")]),
        FRAMES,
    );
    for f in 1..=FRAMES {
        let l = liquid(&cut, f);
        assert!(l.positions.iter().all(|p| p[1] <= 0.2), "frame {f}");
        assert!(l.is_consistent(), "frame {f}");
    }
    assert!(liquid(&cut, 1).len() < liquid(&still, 1).len());
}

#[test]
fn liquid_values_survive_the_cache_file_and_a_resume_matches() {
    let rules = || vec![rule("", "count", "@count + 1")];
    let straight = run(with_rules(dam(), rules()), FRAMES);
    let half = run(with_rules(dam(), rules()), 4);
    let path = scratch("flip-values").join("v.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, with_rules(dam(), rules())).unwrap();
    assert_eq!(
        liquid(&loaded, 4).values,
        liquid(&half, 4).values,
        "read back"
    );
    loaded
        .advance_to(FRAMES, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(liquid(&loaded, FRAMES), liquid(&straight, FRAMES));
    let counts = liquid(&straight, FRAMES);
    let first = liquid(&straight, 1);
    // A particle there from the start has counted every frame.
    let at = (counts.ids.iter())
        .position(|id| first.ids.contains(id))
        .unwrap();
    assert_eq!(counts.values.get("count").unwrap()[at], FRAMES as f32);
}

#[test]
fn liquid_values_are_checked() {
    let mut desc = dam();
    desc.values = vec![("hit".into(), 1.0)];
    assert!(
        Simulation::new(scene(desc, FRAMES)).is_err(),
        "a written name"
    );
    let mut setup = scene(dam(), FRAMES);
    setup.rules = vec![RuleDesc {
        target: RuleTarget::Liquid(FlipId(12345)),
        ..rule("", "a", "1")
    }];
    assert!(Simulation::new(setup).is_err(), "no such liquid");
}

#[test]
fn particles_the_liquid_refills_itself_with_take_their_neighbours_values() {
    // Dye the half of the dam nearest +Z once, on the first frame; then
    // the dam breaks and the liquid reseeds where it runs thin.
    let frames = 24;
    let mut desc = dam();
    desc.reseed = true;
    desc.keep_sheets = true;
    let mut setup = scene(desc, frames);
    setup.rules = vec![rule("frame <= 1", "dye", "if(@z > 0.125, 1, 0)")];
    let sim = run(setup, frames);
    let first = liquid(&sim, 1);
    let last = liquid(&sim, frames);
    let dye = last.values.get("dye").expect("dyed");
    let born: Vec<usize> = (0..last.len())
        .filter(|&i| last.ids[i] >= first.next_id)
        .collect();
    let dyed = born.iter().filter(|&&i| dye[i] == 1.0).count();
    println!("{} new particles, {dyed} dyed", born.len());
    assert!(born.len() > 5, "the liquid refilled itself: {}", born.len());
    // Each takes its neighbour's: about as many new ones are dyed as
    // old ones, not none.
    let old_share = dye.iter().filter(|d| **d == 1.0).count() as f32 / dye.len() as f32;
    let new_share = dyed as f32 / born.len() as f32;
    assert!(
        (new_share - old_share).abs() < 0.25,
        "new {new_share} against all {old_share}"
    );
}
