//! A frame stepped away from its simulation (stepper.rs): the frames are
//! those of `advance_to`, a frame given up part-way is made again the
//! same, and a setup that changes or a simulation that goes meanwhile
//! throws the frame away.

use std::sync::atomic::AtomicBool;

use crate::abort::Abort;
use crate::test_scenes::*;
use crate::*;

const FRAMES: i32 = 8;
/// The frame the tests give up: not on a checkpoint.
const GIVEN_UP: i32 = 6;

fn flag(on: bool) -> AtomicBool {
    AtomicBool::new(on)
}

/// A small scene of each kind a frame steps after the solver, by name,
/// with a checkpoint every third frame.
fn scenes() -> Vec<(&'static str, SimSetup)> {
    let mut particles = falling_cubes(1, FRAMES);
    let mut emitter = EmitterDesc::new(EmitterId(501), Pose::at([0.0, 1.0, 0.0]), 2, FRAMES);
    emitter.rate = 240.0;
    let mut system = ParticleSystemDesc::new(ParticleSystemId(500));
    system.emitters.push(emitter);
    particles.particles.push(system);
    let (points, triangles) = crate::cloth_tests::grid(5, 0.5, [0.0, 1.0, 0.0], true);
    let mut cloth = ClothDesc::new(ClothId(crate::cloth_tests::CLOTH), points, triangles);
    cloth.pinned = vec![0];
    let sand = crate::mpm_tests::slab(
        MpmMaterial::sand(),
        crate::mpm_tests::block([-0.1, 0.0, -0.05], [0.1, 0.2, 0.05]),
    );
    let smoke = crate::smoke_tests::domain(crate::smoke_tests::hot_source());
    let mut all = vec![
        ("particles", particles),
        ("cloth", crate::cloth_tests::scene(cloth, FRAMES)),
        ("material", crate::mpm_tests::scene(sand, FRAMES)),
        ("smoke", crate::smoke_tests::scene(smoke, FRAMES)),
        (
            "liquid",
            crate::flip_tests::scene(crate::flip_tests::dam(), FRAMES),
        ),
    ];
    for (_, setup) in &mut all {
        setup.settings.checkpoint_interval = 3;
    }
    all
}

fn states(sim: &Simulation) -> Vec<FrameState> {
    (sim.setup().settings.frame_start..=FRAMES)
        .map(|f| sim.frame(f).unwrap().state.clone())
        .collect()
}

/// Steps to `to` a frame at a time, the simulation free in between.
fn step_away(sim: &mut Simulation, to: i32) {
    while let Some(step) = sim.begin_frame(to).unwrap() {
        let frame = step.frame();
        let stepped = step.run(&flag(false), &flag(false));
        assert_eq!(sim.end_frame(stepped).unwrap(), FrameEnd::Stepped(frame));
    }
}

fn straight(setup: &SimSetup) -> Simulation {
    let mut sim = Simulation::new(setup.clone()).unwrap();
    sim.advance_to(FRAMES, &flag(false), |_| {}).unwrap();
    sim
}

#[test]
fn frames_stepped_away_are_the_frames_of_advance_to() {
    for (name, setup) in scenes() {
        let held = straight(&setup);
        let mut away = Simulation::new(setup).unwrap();
        step_away(&mut away, FRAMES);
        assert!(states(&away) == states(&held), "{name}");
        assert_eq!(away.cache.checkpoints, held.cache.checkpoints, "{name}");
        assert!(away.begin_frame(FRAMES).unwrap().is_none(), "{name}");
    }
}

/// Every world's long loop looks between two of its steps: told at its
/// loop's first look (after the one before the world starts and, for
/// material points, the one before the graphics card's turn), it gives
/// up. Nothing of the frame is kept, and the run that goes on makes the
/// same frames as one that was never told. Without a snapshot to go back
/// to it goes on from the checkpoint before; with one, from the frame
/// before.
#[test]
fn a_frame_given_up_part_way_is_made_again_the_same() {
    for (name, setup) in scenes() {
        let whole = states(&straight(&setup));
        for goes_back in [false, true] {
            let mut sim = Simulation::new(setup.clone()).unwrap();
            step_away(&mut sim, GIVEN_UP - 1);
            sim.slow = goes_back;
            let step = sim.begin_frame(FRAMES).unwrap().unwrap();
            assert_eq!(step.frame(), GIVEN_UP);
            let before_its_loop = if name == "material" { 2 } else { 1 };
            let stepped = step.run_until(&flag(false), &Abort::after(before_its_loop));
            assert!(stepped.gave_up(), "{name}: its loop never looked");
            assert_eq!(sim.end_frame(stepped).unwrap(), FrameEnd::GaveUp);
            assert_eq!(sim.frame_status(GIVEN_UP), FrameStatus::Missing, "{name}");
            let at = sim.stepper.as_ref().unwrap().at;
            assert_eq!(at, goes_back.then_some(GIVEN_UP - 1), "{name}");
            step_away(&mut sim, FRAMES);
            assert!(states(&sim) == whole, "{name}, goes back: {goes_back}");
        }
    }
}

/// Told before its first look, a frame gives up before any world steps.
#[test]
fn a_frame_told_at_once_gives_up_at_once() {
    for (name, setup) in scenes() {
        let mut sim = Simulation::new(setup).unwrap();
        let step = sim.begin_frame(FRAMES).unwrap().unwrap();
        let stepped = step.run(&flag(false), &flag(true));
        assert!(stepped.gave_up(), "{name}");
        assert_eq!(sim.end_frame(stepped).unwrap(), FrameEnd::GaveUp);
        assert_eq!(sim.frame_status(2), FrameStatus::Missing, "{name}");
    }
}

/// While a frame is out the cache reads as ever, and nothing else steps.
#[test]
fn the_cache_reads_while_a_frame_is_out() {
    let (_, setup) = scenes().remove(2);
    let mut sim = Simulation::new(setup).unwrap();
    step_away(&mut sim, 3);
    let name = sim.solver_name();
    let path = sim.compute_path();
    let step = sim.begin_frame(FRAMES).unwrap().unwrap();
    assert!(sim.stepping());
    assert!(sim.frame(3).is_some_and(|f| f.status == FrameStatus::Valid));
    assert_eq!(sim.frame_status(4), FrameStatus::Missing);
    assert_eq!((sim.solver_name(), sim.compute_path()), (name, path));
    assert!(
        sim.begin_frame(FRAMES).unwrap().is_none(),
        "one step at a time"
    );
    assert!(sim.advance_to(FRAMES, &flag(false), |_| {}).is_err());
    let stepped = step.run(&flag(false), &flag(false));
    assert_eq!(sim.end_frame(stepped).unwrap(), FrameEnd::Stepped(4));
    assert!(!sim.stepping());
}

/// A setup that changes while a frame is out tells the step to give up,
/// throws away what it brings back, and steps on with a stepper of its
/// own.
#[test]
fn a_changed_setup_throws_the_frame_on_its_way_away() {
    for (name, setup) in scenes() {
        let mut changed = setup.clone();
        changed.settings.gravity = [0.0, -5.0, 0.0];
        let mut sim = Simulation::new(setup).unwrap();
        step_away(&mut sim, 3);
        let step = sim.begin_frame(FRAMES).unwrap().unwrap();
        sim.update_setup(changed.clone(), 1).unwrap();
        assert!(!sim.stepping(), "{name}");
        let stepped = step.run(&flag(false), &flag(false));
        assert!(stepped.gave_up(), "{name}: it wasn't told");
        assert_eq!(sim.end_frame(stepped).unwrap(), FrameEnd::Outdated);
        assert_eq!(sim.frame_status(3), FrameStatus::Stale, "{name}");
        assert_eq!(sim.frame_status(4), FrameStatus::Missing, "{name}");
        step_away(&mut sim, FRAMES);
        assert!(states(&sim) == states(&straight(&changed)), "{name}");
    }
}

/// A frame of the setup before that comes back late, while a frame of
/// the changed setup is out, is thrown away: it neither lands in the
/// cache nor takes the place of the one that is out.
#[test]
fn a_late_frame_of_the_setup_before_is_thrown_away() {
    let (_, setup) = scenes().remove(0);
    let mut changed = setup.clone();
    changed.settings.gravity = [0.0, -5.0, 0.0];
    let mut sim = Simulation::new(setup).unwrap();
    step_away(&mut sim, 3);
    let old = sim.begin_frame(FRAMES).unwrap().unwrap();
    let old = old.run(&flag(false), &flag(false));
    assert!(!old.gave_up());
    sim.update_setup(changed.clone(), 1).unwrap();
    let new = sim.begin_frame(FRAMES).unwrap().unwrap();
    let frame = new.frame();
    assert_eq!(sim.end_frame(old).unwrap(), FrameEnd::Outdated);
    assert!(sim.stepping(), "the frame that is out is the one awaited");
    let new = new.run(&flag(false), &flag(false));
    assert_eq!(sim.end_frame(new).unwrap(), FrameEnd::Stepped(frame));
    step_away(&mut sim, FRAMES);
    assert!(states(&sim) == states(&straight(&changed)));
}

/// A step that never comes back (its worker went away) doesn't leave
/// the simulation without a stepper.
#[test]
fn a_step_that_is_dropped_is_made_up_for() {
    let (_, setup) = scenes().remove(4);
    let whole = states(&straight(&setup));
    let mut sim = Simulation::new(setup).unwrap();
    step_away(&mut sim, 5);
    let step = sim.begin_frame(FRAMES).unwrap().unwrap();
    assert!(sim.stepping());
    drop(step);
    assert!(!sim.stepping());
    step_away(&mut sim, FRAMES);
    assert!(states(&sim) == whole);
}

#[test]
fn a_simulation_that_goes_tells_its_step_to_give_up() {
    let (_, setup) = scenes().remove(3);
    let mut sim = Simulation::new(setup).unwrap();
    let step = sim.begin_frame(FRAMES).unwrap().unwrap();
    drop(sim);
    assert!(step.run(&flag(false), &flag(false)).gave_up());
}

/// The frame a run stops after gets a checkpoint, on the interval or
/// not: a cache file opened later carries on there.
#[test]
fn the_last_frame_of_a_run_leaves_a_checkpoint() {
    let (_, setup) = scenes().remove(0);
    let mut sim = Simulation::new(setup).unwrap();
    step_away(&mut sim, 4);
    assert!(!sim.cache.checkpoints.contains_key(&5));
    let step = sim.begin_frame(FRAMES).unwrap().unwrap();
    let stepped = step.run(&flag(true), &flag(false));
    assert_eq!(sim.end_frame(stepped).unwrap(), FrameEnd::Stepped(5));
    assert!(sim.cache.checkpoints.contains_key(&5));
}
