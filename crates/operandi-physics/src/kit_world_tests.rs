//! Kit worlds (`WorldDesc::kit`) and what a kit must not break: with the
//! kit missing the rest validates, simulates and keeps its cached frames;
//! a kit world is one-way and steps last; adding one, or a new kit
//! version, makes only its own frames again; a kit world's frames survive
//! Save and Save As with the kit missing and an interrupted save; and a
//! world's frame that doesn't read is dropped alone.

use std::ops::RangeInclusive;
use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::setup::SimSetup;
use crate::simulation::STEPPED;
use crate::solver_registry::hidden;
use crate::solver_world::*;
use crate::test_scenes::*;
use crate::test_worlds::*;
use crate::*;

const END: i32 = 16;

/// Rain from kit "rain_kit" at `version`, that would lift and float the
/// bodies if it weren't one-way.
fn kit_rain(id: u64, version: &str) -> WorldDesc {
    let rain = Rain {
        count: 3,
        height: 2.0,
        lift: 5.0,
        float: 3.0,
    };
    let mut desc = WorldDesc::new(KIT_KIND, id, &rain).unwrap();
    desc.kit = Some(KitSource {
        kit: "rain_kit".into(),
        version: version.into(),
    });
    desc
}

fn built_in_rain() -> WorldDesc {
    let rain = Rain {
        count: 2,
        height: 1.0,
        lift: 0.0,
        float: 0.0,
    };
    WorldDesc::new(TEST_KIND, 1, &rain).unwrap()
}

fn scene(worlds: Vec<WorldDesc>) -> SimSetup {
    let mut setup = falling_cubes(2, END);
    setup.worlds = worlds;
    setup
}

fn go(sim: &mut Simulation, to: i32) {
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
}

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    go(&mut sim, to);
    sim
}

fn first(sim: &Simulation) -> i32 {
    sim.setup.settings.frame_start + 1
}

fn bodies(sim: &Simulation, frames: RangeInclusive<i32>) -> Vec<Vec<u8>> {
    let each = |f| postcard::to_stdvec(&sim.frame(f).unwrap().state.bodies).unwrap();
    frames.map(each).collect()
}

fn worlds(sim: &Simulation, frames: RangeInclusive<i32>) -> Vec<Vec<WorldFrame>> {
    frames
        .map(|f| sim.frame(f).unwrap().state.worlds.clone())
        .collect()
}

fn all_valid(sim: &Simulation, frames: RangeInclusive<i32>) -> bool {
    frames
        .into_iter()
        .all(|f| sim.frame_status(f) == FrameStatus::Valid)
}

#[test]
fn a_kit_world_is_one_way_and_steps_last() {
    let plain = run(scene(Vec::new()), END);
    let with_kit = run(scene(vec![kit_rain(7, "1"), built_in_rain()]), END);
    let frames = first(&plain)..=END;
    assert_eq!(bodies(&with_kit, frames.clone()), bodies(&plain, frames));
    let last = with_kit.frame(END).unwrap().state.worlds.clone();
    let ids: Vec<u64> = last.iter().map(|w| w.id).collect();
    assert_eq!(ids, [1, 7], "the kit world steps after the built-in one");
    assert!(last.iter().all(|w| w.key != 0));
}

#[test]
fn with_its_kit_missing_a_kit_world_leaves_the_rest_simulating() {
    hidden::set(&[KIT_KIND, TEST_KIND]);
    let plain = run(scene(Vec::new()), END);
    let missing = run(scene(vec![kit_rain(7, "1")]), END);
    let frames = first(&plain)..=END;
    assert_eq!(bodies(&missing, frames.clone()), bodies(&plain, frames));
    assert!(missing.frame(END).unwrap().state.worlds.is_empty());
    // A built-in kind this build lacks is still refused.
    assert!(Simulation::new(scene(vec![built_in_rain()])).is_err());
    hidden::set(&[]);
}

#[test]
fn adding_a_kit_world_or_a_new_version_steps_no_frame() {
    let mut sim = run(scene(Vec::new()), END);
    let frames = first(&sim)..=END;
    let before = bodies(&sim, frames.clone());
    sim.update_setup(scene(vec![kit_rain(7, "1")]), 1).unwrap();
    assert!(
        frames
            .clone()
            .all(|f| sim.frame_status(f) == FrameStatus::Stale)
    );
    let stepped = STEPPED.get();
    go(&mut sim, END);
    assert_eq!(STEPPED.get(), stepped, "the bodies aren't stepped again");
    assert!(all_valid(&sim, frames.clone()));
    assert_eq!(bodies(&sim, frames.clone()), before);
    let fresh = run(scene(vec![kit_rain(7, "1")]), END);
    assert_eq!(worlds(&sim, frames.clone()), worlds(&fresh, frames.clone()));
    // A new version of the kit: only its frames are made again.
    sim.update_setup(scene(vec![kit_rain(7, "2")]), 1).unwrap();
    let stepped = STEPPED.get();
    go(&mut sim, END);
    assert_eq!(STEPPED.get(), stepped);
    assert_eq!(bodies(&sim, frames.clone()), before);
    let (v1, v2) = (worlds(&fresh, END..=END), worlds(&sim, END..=END));
    assert_ne!(v1[0][0].key, v2[0][0].key, "a new key");
    assert_eq!(v1[0][0].points, v2[0][0].points, "the same rain");
}

#[test]
fn a_file_of_another_kit_version_keeps_its_bodies() {
    let sim = run(scene(vec![kit_rain(7, "1")]), END);
    let path = scratch("kit-version").join("k.opsim");
    sim.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, scene(vec![kit_rain(7, "2")])).unwrap();
    let frames = first(&sim)..=END;
    let stepped = STEPPED.get();
    go(&mut loaded, END);
    assert_eq!(STEPPED.get(), stepped, "only the kit world is made again");
    assert!(all_valid(&loaded, frames.clone()));
    assert_eq!(bodies(&loaded, frames.clone()), bodies(&sim, frames));
}

#[test]
fn save_as_with_the_kit_missing_keeps_the_kit_frames() {
    let setup = scene(vec![built_in_rain(), kit_rain(7, "1")]);
    let made = run(setup.clone(), END);
    let frames = first(&made)..=END;
    let dir = scratch("kit-missing");
    made.save(&dir.join("a.opsim"), 1).unwrap();
    // On a machine without the kit: everything stands as it is, and Save
    // As writes the kit's frames untouched.
    hidden::set(&[KIT_KIND]);
    let mut away = Simulation::load(&dir.join("a.opsim"), 1, setup.clone()).unwrap();
    let stepped = STEPPED.get();
    go(&mut away, END);
    assert_eq!(STEPPED.get(), stepped);
    assert!(all_valid(&away, frames.clone()));
    assert_eq!(worlds(&away, frames.clone()), worlds(&made, frames.clone()));
    away.save(&dir.join("b.opsim"), 1).unwrap();
    hidden::set(&[]);
    // Back with the kit: the same frames, nothing to simulate.
    let mut back = Simulation::load(&dir.join("b.opsim"), 1, setup).unwrap();
    assert!(all_valid(&back, frames.clone()));
    let stepped = STEPPED.get();
    go(&mut back, END);
    assert_eq!(STEPPED.get(), stepped);
    assert_eq!(worlds(&back, frames.clone()), worlds(&made, frames.clone()));
    assert_eq!(bodies(&back, frames.clone()), bodies(&made, frames));
}

#[test]
fn an_interrupted_save_with_mixed_solvers_leaves_the_file_as_it_was() {
    let setup = scene(vec![built_in_rain(), kit_rain(7, "1")]);
    let made = run(setup.clone(), END);
    let frames = first(&made)..=END;
    let path = scratch("kit-interrupted").join("m.opsim");
    made.save(&path, 1).unwrap();
    let before = std::fs::read(&path).unwrap();
    // Another run, saved over it and stopped part-way.
    let other = run(scene(vec![built_in_rain(), kit_rain(7, "2")]), END);
    let mut pieces = 0;
    let saved = crate::opsim::write_blocks(&path, vec![other.block(1)], &mut |_| {
        pieces += 1;
        pieces < 3
    })
    .unwrap();
    assert!(saved.is_none(), "stopped");
    assert_eq!(std::fs::read(&path).unwrap(), before, "the file as it was");
    let loaded = Simulation::load(&path, 1, setup).unwrap();
    assert!(all_valid(&loaded, frames.clone()));
    assert_eq!(worlds(&loaded, frames.clone()), worlds(&made, frames));
}

#[test]
fn a_world_frame_that_doesnt_read_is_dropped_alone() {
    let good = WorldFrame {
        kind: KIT_KIND.into(),
        id: 7,
        ..WorldFrame::default()
    };
    let mut bad_grid = good.clone();
    bad_grid.grids = vec![Grid {
        origin: [0.0; 3],
        cell: 1.0,
        dims: [2, 1, 2],
        values: Default::default(),
    }];
    bad_grid.grids[0]
        .values
        .channel_mut("water_height", 3)
        .fill(0.0);
    let packed = FrameBytes::pack(&[good.clone(), bad_grid]).unwrap();
    let garbage = FrameBytes(vec![0xff; 7]);
    let too_big = FrameBytes(vec![0; MAX_WORLD_FRAME_BYTES + 1]);
    assert_eq!(packed[0].unpack(), Some(good));
    assert_eq!(packed[1].unpack(), None, "its grid doesn't add up");
    assert_eq!(garbage.unpack(), None);
    assert_eq!(too_big.unpack(), None);
}
