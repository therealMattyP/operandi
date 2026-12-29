//! Whitewater in a simulation (whitewater_world.rs): a setup's whitewater
//! is made with its liquid, a run that stopped and a file carry on to the
//! same, a change to the whitewater alone steps no frame (also frame by
//! frame away from the simulation, and under a frame that is out), a
//! frame given up is made again the same, the spill file and the cache
//! file hold it, a body keeps it out, and a setup that can't be is
//! refused.

use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::flip_tests::{BLOCK, dam, liquid, run, scene};
use crate::opsim_tests::scratch;
use crate::simulation::STEPPED;
use crate::test_scenes::*;
use crate::whitewater_tests::TANK;
use crate::*;

/// The dam's liquid (flip_tests.rs).
const LIQUID: FlipId = FlipId(700);
const WHITE: WhitewaterId = WhitewaterId(900);
/// By this frame the dam has broken and run along the tank's floor.
const END: i32 = 22;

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

/// Another whitewater of the same liquid.
fn calmer() -> WhitewaterDesc {
    WhitewaterDesc {
        wave_crest_rate: 700.0,
        seed: 5,
        ..lively()
    }
}

/// The dam break with a whitewater.
fn splash(desc: WhitewaterDesc, frames: i32) -> SimSetup {
    let mut setup = scene(dam(), frames);
    setup.whitewaters.push(desc);
    setup
}

fn white(sim: &Simulation, frame: i32) -> WhitewaterFrame {
    sim.frame(frame).unwrap().state.whitewaters[0].clone()
}

/// Every frame's whitewater, for bit-for-bit comparisons.
fn bytes(sim: &Simulation, frames: RangeInclusive<i32>) -> Vec<Vec<u8>> {
    frames
        .map(|f| postcard::to_stdvec(&sim.frame(f).unwrap().state.whitewaters).unwrap())
        .collect()
}

/// Every frame's liquid.
fn water(sim: &Simulation, frames: RangeInclusive<i32>) -> Vec<Vec<u8>> {
    crate::flip_tests::bytes(sim, frames)
}

fn go(sim: &mut Simulation, to: i32) {
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
}

/// Whether every one of `frames` has status `all`.
fn are(sim: &Simulation, frames: RangeInclusive<i32>, all: FrameStatus) -> bool {
    frames.into_iter().all(|f| sim.frame_status(f) == all)
}

#[test]
fn a_setups_whitewater_is_made_from_its_liquid_frame_by_frame() {
    let sim = run(splash(lively(), END), END);
    let start = white(&sim, 1);
    assert_eq!(start.whitewater, WHITE);
    assert!(start.is_empty());
    // What the solver makes of each frame's liquid in the liquid's tank,
    // under the setup's gravity and over one frame's time.
    let world = WhitewaterWorld {
        domain: TANK,
        gravity: EARTH_GRAVITY,
        bodies: None,
        push: None,
        crosses: None,
        forces: None,
        read_depth: false,
    };
    let dt = settings(END).frame_rate.frame_seconds() as f32;
    let mut state = start;
    for frame in 2..=END {
        whitewater_step(
            &lively(),
            &liquid(&sim, frame),
            &world,
            dt,
            frame,
            &mut state,
        );
        assert_eq!(white(&sim, frame), state, "frame {frame}");
    }
    assert!(state.len() > 100, "{}", state.len());
    // A setup without whitewater has none in its frames.
    let plain = run(scene(dam(), 3), 3);
    assert!(plain.frame(3).unwrap().state.whitewaters.is_empty());
}

#[test]
fn a_run_that_stopped_and_a_file_carry_on_to_the_same_whitewater() {
    let straight = run(splash(lively(), END), END);
    // The settings' checkpoints are at frames 1, 11 and 21. The runs
    // below stop at 14: there is whitewater by 11 already, so carrying
    // on with none shows.
    let stop = 14;
    assert!(white(&straight, 11).len() > 20, "too little by frame 11");
    // Cancelled: the whitewater of the frame it stopped at goes on.
    let cancel = AtomicBool::new(false);
    let mut stopped = Simulation::new(splash(lively(), END)).unwrap();
    stopped
        .advance_to(END, &cancel, |p| {
            if p.done as i32 == stop - 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
    assert_eq!(stopped.frame_status(stop), FrameStatus::Valid);
    assert_eq!(stopped.frame_status(stop + 1), FrameStatus::Missing);
    // Its file carries on from the checkpoint the cancel left at 14.
    let dir = scratch("whitewater-resume");
    let path = dir.join("white.opsim");
    stopped.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, splash(lively(), END)).unwrap();
    go(&mut loaded, END);
    assert_eq!(bytes(&loaded, 1..=END), bytes(&straight, 1..=END));
    go(&mut stopped, END);
    assert_eq!(bytes(&stopped, 1..=END), bytes(&straight, 1..=END));
    // From a file of a run that ended between two checkpoints: the
    // solver starts at frame 11 with the whitewater that frame holds and
    // catches up over frames that already hold theirs.
    let first = run(splash(lively(), END), stop);
    first.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, splash(lively(), END)).unwrap();
    assert_eq!(bytes(&loaded, 1..=stop), bytes(&straight, 1..=stop));
    go(&mut loaded, END);
    assert_eq!(bytes(&loaded, 1..=END), bytes(&straight, 1..=END));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_change_to_the_whitewater_alone_steps_no_frame() {
    let stop = END - 5;
    let mut sim = run(splash(lively(), END), stop);
    let (liquid_before, white_before) = (water(&sim, 1..=stop), bytes(&sim, 1..=stop));
    sim.update_setup(splash(calmer(), END), 1).unwrap();
    // The start frame holds none whatever the setup; the rest still show
    // what they held until they are made again.
    assert_eq!(sim.frame_status(1), FrameStatus::Valid);
    assert!(are(&sim, 2..=stop, FrameStatus::Stale));
    assert_eq!(bytes(&sim, 1..=stop), white_before);
    let stepped = STEPPED.get();
    // Part of the way: the frames past it wait.
    go(&mut sim, 6);
    assert!(are(&sim, 1..=6, FrameStatus::Valid));
    assert!(are(&sim, 7..=stop, FrameStatus::Stale));
    go(&mut sim, stop);
    assert_eq!(STEPPED.get(), stepped, "the liquid isn't stepped again");
    assert!(are(&sim, 1..=stop, FrameStatus::Valid));
    assert_eq!(water(&sim, 1..=stop), liquid_before);
    let fresh = run(splash(calmer(), END), END);
    assert_eq!(bytes(&sim, 1..=stop), bytes(&fresh, 1..=stop));
    assert_ne!(bytes(&sim, stop..=stop)[0], white_before[stop as usize - 1]);
    // The run goes on from the whitewater made again, not from the old.
    let stepped = STEPPED.get();
    go(&mut sim, END);
    assert_eq!(STEPPED.get(), stepped + (END - stop) as u32);
    assert_eq!(bytes(&sim, 1..=END), bytes(&fresh, 1..=END));
    assert_eq!(water(&sim, 1..=END), water(&fresh, 1..=END));
}

/// A frame that waits for its whitewater alone is made valid by a step
/// like any other (`begin_frame`), away from the simulation: the cache
/// reads meanwhile, nothing is stepped, the whitewater is the one
/// `advance_to` makes, and told to give up it leaves the frame waiting.
#[test]
fn whitewater_is_made_again_away_from_the_simulation() {
    let (yes, no) = (AtomicBool::new(true), AtomicBool::new(false));
    let mut held = run(splash(lively(), END), END);
    held.update_setup(splash(calmer(), END), 1).unwrap();
    go(&mut held, END);
    let mut sim = run(splash(lively(), END), END);
    sim.update_setup(splash(calmer(), END), 1).unwrap();
    let stepped = STEPPED.get();
    let step = sim.begin_frame(END).unwrap().unwrap();
    assert_eq!(step.frame(), 2);
    let given_up = step.run(&no, &yes);
    assert!(given_up.gave_up());
    assert_eq!(sim.end_frame(given_up).unwrap(), FrameEnd::GaveUp);
    assert!(are(&sim, 2..=END, FrameStatus::Stale));
    while let Some(step) = sim.begin_frame(END).unwrap() {
        let frame = step.frame();
        assert!(sim.stepping() && sim.frame(frame).is_some());
        assert!(
            sim.begin_frame(END).unwrap().is_none(),
            "one step at a time"
        );
        let made = step.run(&no, &no);
        assert!(!made.gave_up());
        assert_eq!(sim.end_frame(made).unwrap(), FrameEnd::Stepped(frame));
        assert!(are(&sim, 1..=frame, FrameStatus::Valid));
    }
    assert_eq!(STEPPED.get(), stepped, "the liquid isn't stepped again");
    assert_eq!(bytes(&sim, 1..=END), bytes(&held, 1..=END));
    assert_eq!(water(&sim, 1..=END), water(&held, 1..=END));
}

/// The whitewater changed while a frame was out: that frame was stepped
/// with the whitewater before and is thrown away. The run that goes on
/// ends where a run of the new setup does.
#[test]
fn a_whitewater_changed_under_a_step_throws_that_frame_away() {
    let no = AtomicBool::new(false);
    let fresh = run(splash(calmer(), END), END);
    let mut sim = run(splash(lively(), END), 8);
    let step = sim.begin_frame(END).unwrap().unwrap();
    assert_eq!(step.frame(), 9);
    sim.update_setup(splash(calmer(), END), 1).unwrap();
    assert!(!sim.stepping());
    let late = step.run(&no, &no);
    assert_eq!(sim.end_frame(late).unwrap(), FrameEnd::Outdated);
    assert_eq!(sim.frame_status(9), FrameStatus::Missing);
    assert!(are(&sim, 2..=8, FrameStatus::Stale));
    go(&mut sim, END);
    assert_eq!(bytes(&sim, 1..=END), bytes(&fresh, 1..=END));
    assert_eq!(water(&sim, 1..=END), water(&fresh, 1..=END));
}

/// A frame with whitewater given up at any of its looks, the one before
/// the whitewater's pass among them, is made again the same.
#[test]
fn a_frame_with_whitewater_is_made_again_the_same_wherever_it_is_given_up() {
    let no = AtomicBool::new(false);
    let (stop, end) = (9, 11);
    let whole = run(splash(lively(), end), end);
    assert!(
        white(&whole, stop).len() > 10,
        "the frame given up has whitewater"
    );
    let mut looks = 0;
    loop {
        let mut sim = run(splash(lively(), end), stop - 1);
        let step = sim.begin_frame(end).unwrap().unwrap();
        let stepped = step.run_until(&no, &crate::abort::Abort::after(looks));
        if !stepped.gave_up() {
            assert_eq!(sim.end_frame(stepped).unwrap(), FrameEnd::Stepped(stop));
            break;
        }
        assert_eq!(sim.end_frame(stepped).unwrap(), FrameEnd::GaveUp);
        assert_eq!(sim.frame_status(stop), FrameStatus::Missing);
        go(&mut sim, end);
        assert_eq!(bytes(&sim, 1..=end), bytes(&whole, 1..=end), "look {looks}");
        assert_eq!(water(&sim, 1..=end), water(&whole, 1..=end), "look {looks}");
        looks += 1;
    }
    // Before the liquid, between its substeps, before the whitewater.
    assert!(looks >= 3, "only {looks} looks in a frame");
}

#[test]
fn whitewater_comes_and_goes_without_a_step() {
    // Added to a liquid that was simulated without.
    let mut sim = run(scene(dam(), END), END);
    let stepped = STEPPED.get();
    sim.update_setup(splash(lively(), END), 1).unwrap();
    go(&mut sim, END);
    assert_eq!(STEPPED.get(), stepped);
    let fresh = run(splash(lively(), END), END);
    let stepped = STEPPED.get();
    assert_eq!(bytes(&sim, 1..=END), bytes(&fresh, 1..=END));
    assert!(white(&sim, END).len() > 100);
    // And taken away again.
    sim.update_setup(scene(dam(), END), 1).unwrap();
    go(&mut sim, END);
    assert_eq!(STEPPED.get(), stepped);
    assert!((1..=END).all(|f| sim.frame(f).unwrap().state.whitewaters.is_empty()));
    assert_eq!(water(&sim, 1..=END), water(&fresh, 1..=END));
}

#[test]
fn a_change_to_the_liquid_too_steps_every_frame_again() {
    let mut sim = run(splash(lively(), END), END);
    let mut setup = splash(calmer(), END);
    setup.flips[0].fills[0].velocity = [0.5, 0.0, 0.0];
    sim.update_setup(setup.clone(), 1).unwrap();
    let stepped = STEPPED.get();
    go(&mut sim, END);
    assert_eq!(STEPPED.get(), stepped + (END - 1) as u32);
    let fresh = run(setup, END);
    assert_eq!(bytes(&sim, 1..=END), bytes(&fresh, 1..=END));
    // Frames that are stale as a whole stay so when the whitewater
    // changes after.
    sim.update_setup(splash(lively(), END), 1).unwrap();
    sim.update_setup(splash(calmer(), END), 1).unwrap();
    let stepped = STEPPED.get();
    go(&mut sim, END);
    assert_eq!(STEPPED.get(), stepped + (END - 1) as u32);
    let fresh = run(splash(calmer(), END), END);
    assert_eq!(bytes(&sim, 1..=END), bytes(&fresh, 1..=END));
    // And frames stale in their whitewater alone turn stale as a whole
    // when the liquid changes after.
    sim.update_setup(splash(lively(), END), 1).unwrap();
    let mut setup = splash(lively(), END);
    setup.flips[0].fills[0].velocity = [0.5, 0.0, 0.0];
    sim.update_setup(setup.clone(), 1).unwrap();
    let stepped = STEPPED.get();
    go(&mut sim, END);
    assert_eq!(STEPPED.get(), stepped + (END - 1) as u32);
    let fresh = run(setup, END);
    assert_eq!(bytes(&sim, 1..=END), bytes(&fresh, 1..=END));
    assert_eq!(water(&sim, 1..=END), water(&fresh, 1..=END));
}

#[test]
fn whitewater_leaves_memory_with_its_frame_and_reads_back_the_same() {
    let roomy = run(splash(lively(), END), END);
    let one_frame = roomy.cache_memory().in_memory / (END as u64 - 1);
    let mut tight = Simulation::new(splash(lively(), END)).unwrap();
    tight.set_cache_budget(3 * one_frame);
    go(&mut tight, END);
    assert!(tight.cache_memory().on_disk > 10 * one_frame / 2);
    assert_eq!(bytes(&tight, 1..=END), bytes(&roomy, 1..=END));
    // Frames that are in the spill file get another whitewater too.
    tight.update_setup(splash(calmer(), END), 1).unwrap();
    let stepped = STEPPED.get();
    go(&mut tight, END);
    assert_eq!(STEPPED.get(), stepped);
    tight.trim_cache();
    assert!(tight.cache_memory().in_memory <= 3 * one_frame);
    let fresh = run(splash(calmer(), END), END);
    assert_eq!(bytes(&tight, 1..=END), bytes(&fresh, 1..=END));
    assert_eq!(water(&tight, 1..=END), water(&fresh, 1..=END));
}

#[test]
fn a_file_holds_the_whitewater_and_which_frames_wait_for_theirs() {
    let dir = scratch("whitewater-file");
    let path = dir.join("white.opsim");
    let mut sim = run(splash(lively(), END), END);
    sim.save(&path, 1).unwrap();
    let loaded = Simulation::load(&path, 1, splash(lively(), END)).unwrap();
    assert!(are(&loaded, 1..=END, FrameStatus::Valid));
    assert_eq!(bytes(&loaded, 1..=END), bytes(&sim, 1..=END));
    // Saved while every frame waits for the other whitewater, and read
    // under a setup with another liquid: stale as a whole, whatever the
    // file says of the whitewater.
    sim.update_setup(splash(calmer(), END), 1).unwrap();
    sim.save(&path, 1).unwrap();
    let mut faster = splash(calmer(), END);
    faster.flips[0].fills[0].velocity = [0.5, 0.0, 0.0];
    let mut other = Simulation::load(&path, 1, faster.clone()).unwrap();
    assert!(are(&other, 2..=END, FrameStatus::Stale));
    let stepped = STEPPED.get();
    go(&mut other, END);
    assert_eq!(STEPPED.get(), stepped + (END - 1) as u32);
    let fresh = run(faster, END);
    assert_eq!(bytes(&other, 1..=END), bytes(&fresh, 1..=END));
    // Saved while frames 7 on still wait.
    go(&mut sim, 6);
    sim.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, splash(calmer(), END)).unwrap();
    assert!(are(&loaded, 1..=6, FrameStatus::Valid));
    assert!(are(&loaded, 7..=END, FrameStatus::Stale));
    let stepped = STEPPED.get();
    go(&mut loaded, END);
    assert_eq!(STEPPED.get(), stepped, "the file says the liquid stands");
    let fresh = run(splash(calmer(), END), END);
    assert_eq!(bytes(&loaded, 1..=END), bytes(&fresh, 1..=END));
    let _ = std::fs::remove_dir_all(dir);
}

/// Where the block in the dam's way is (flip_tests.rs, `busy`).
const BLOCK_AT: Vec3 = [0.55, 0.05, 0.125];
const BLOCK_HALF: Vec3 = [0.05, 0.05, 0.2];

/// Whether `p` is in the block, a hair off its faces.
fn in_block(p: &Vec3) -> bool {
    (0..3).all(|a| (p[a] - BLOCK_AT[a]).abs() < BLOCK_HALF[a] - 1e-4)
}

#[test]
fn no_whitewater_is_in_a_body_of_the_setup() {
    let mut setup = splash(lively(), END);
    setup.bodies.push(body(BLOCK, BodyKind::Static, BLOCK_AT));
    setup.colliders.push(collider(
        BodyId(BLOCK),
        ColliderShape::Box {
            half_extents: BLOCK_HALF,
        },
    ));
    let sim = run(setup, END);
    let inside = |f: &WhitewaterFrame| f.positions.iter().filter(|p| in_block(p)).count();
    for frame in 2..=END {
        assert_eq!(inside(&white(&sim, frame)), 0, "frame {frame}");
    }
    assert!(white(&sim, END).len() > 100);
    // Without the body in its way, whitewater of the same liquid is.
    let world = WhitewaterWorld {
        domain: TANK,
        gravity: EARTH_GRAVITY,
        bodies: None,
        push: None,
        crosses: None,
        forces: None,
        read_depth: false,
    };
    let dt = settings(END).frame_rate.frame_seconds() as f32;
    let mut free = white(&sim, 1);
    let mut ever = 0;
    for frame in 2..=END {
        whitewater_step(
            &lively(),
            &liquid(&sim, frame),
            &world,
            dt,
            frame,
            &mut free,
        );
        ever += inside(&free);
    }
    assert!(ever > 0, "the control has none in the block either");
}

#[test]
fn a_setup_whose_whitewater_cannot_be_is_refused() {
    let refused = |change: fn(&mut SimSetup)| {
        let mut setup = splash(lively(), 4);
        change(&mut setup);
        setup.validate().unwrap_err().to_string()
    };
    assert!(splash(lively(), 4).validate().is_ok());
    let why = refused(|s| s.whitewaters[0].liquid = FlipId(1));
    assert!(why.contains("names missing liquid 1"), "{why}");
    let why = refused(|s| s.whitewaters.push(calmer()));
    assert!(why.contains("whitewater 900 appears twice"), "{why}");
    let why = refused(|s| s.whitewaters[0].id = WhitewaterId(LIQUID.0));
    assert!(why.contains("700 is a whitewater and also"), "{why}");
    let why = refused(|s| s.whitewaters[0].wave_crest_rate = -1.0);
    assert!(why.contains("the wave crest rate"), "{why}");
    let why = refused(|s| s.whitewaters[0].foam_lifetime = [4.0, 1.0]);
    assert!(why.contains("the foam lifetime"), "{why}");
    let why = refused(|s| s.whitewaters[0].max_particles = MAX_WHITEWATER_PARTICLES + 1);
    assert!(why.contains("particles"), "{why}");
    // Two whitewaters of one liquid are fine, and come in id order.
    let mut two = splash(lively(), 4);
    two.whitewaters.insert(
        0,
        WhitewaterDesc {
            id: WhitewaterId(901),
            ..calmer()
        },
    );
    assert!(two.validate().is_ok());
    let sim = run(two, 4);
    let ids: Vec<_> = (sim.frame(4).unwrap().state.whitewaters.iter())
        .map(|w| w.whitewater)
        .collect();
    assert_eq!(ids, [WHITE, WhitewaterId(901)]);
}
