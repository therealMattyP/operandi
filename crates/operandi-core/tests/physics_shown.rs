//! The shown simulation is built again only when what it is made from
//! changed (physics_shown.rs): the frame on screen keeps its points
//! while a Simulate steps other frames, and gets new ones when it is
//! simulated again, its setup changes, its item moves, the cache is
//! cleared or someone replaced what is shown.
#![cfg(feature = "physics")]
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use glam::dvec3;
use operandi_core::physics_particles::PointData;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// A point emitter two metres up, simulated to frame 6 and shown at
/// frame 4: the editor, the Particles item and its emitter.
fn emitting() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.particles.add position:[0,2,0]");
    let system = e.scene.particle_systems().next().unwrap().id;
    let emitter = e.scene.particle_emitters().next().unwrap().id;
    ok(&mut e, "operandi.physics.simulate frame:6");
    go_to(&mut e, 4);
    (e, system, emitter)
}

/// The shown points of `system`.
fn shown(e: &Editor, system: u64) -> Arc<PointData> {
    let points = e.scene.particle_points.get(system).expect("shown points");
    points.data.clone()
}

#[test]
fn an_unchanged_frame_is_not_built_again() {
    let (mut e, system, _) = emitting();
    let before = shown(&e, system);
    assert!(!before.is_empty(), "frame 4 has particles");
    let revision = e.revision;
    e.physics_show_current(false);
    assert!(Arc::ptr_eq(&before, &shown(&e, system)));
    assert_eq!(e.revision, revision, "nothing to draw again");
}

/// What a Simulate does while the window shows frame 4: other frames
/// change in the cache, the shown one doesn't.
#[test]
fn stepping_other_frames_keeps_the_shown_one() {
    let (mut e, system, _) = emitting();
    let before = shown(&e, system);
    let caches = e.physics_revision();
    let job = e.physics_job(Some(12)).unwrap();
    job.run(&AtomicBool::new(false), |_| {}).unwrap();
    assert_ne!(e.physics_revision(), caches, "frames 7 to 12 are new");
    let revision = e.revision;
    e.physics_show_current(false);
    assert!(Arc::ptr_eq(&before, &shown(&e, system)));
    assert_eq!(e.revision, revision);
}

#[test]
fn a_frame_simulated_again_shows_its_new_result() {
    let (mut e, system, emitter) = emitting();
    let before = shown(&e, system);
    ok(
        &mut e,
        &format!("operandi.physics.emitter.set item:{emitter} attr:speed value:9"),
    );
    e.physics_show_current(false);
    let stale = shown(&e, system);
    assert_eq!(*stale, *before, "the old result shows until simulated");
    ok(&mut e, "operandi.physics.simulate frame:6");
    let after = shown(&e, system);
    assert!(!Arc::ptr_eq(&stale, &after));
    assert_ne!(after.positions, before.positions, "faster particles");
}

#[test]
fn a_cleared_cache_shows_no_points() {
    let (mut e, system, _) = emitting();
    ok(&mut e, "operandi.physics.clearCache");
    assert!(shown(&e, system).is_empty());
    // The same setup simulated again: the same state, shown anew.
    ok(&mut e, "operandi.physics.simulate frame:6");
    assert!(!shown(&e, system).is_empty());
}

/// The points are stored against their item's world matrix: a move of
/// the item shows them against the new one, even without an undo step.
#[test]
fn a_moved_item_shows_its_points_against_its_new_place() {
    let (mut e, system, _) = emitting();
    let at = dvec3(1., 0., 0.);
    e.scene.item_mut(system).unwrap().transform.translation = at;
    e.physics_show_current(false);
    let points = e.scene.particle_points.get(system).unwrap();
    assert_eq!(points.world.w_axis.truncate(), at);
}

/// Whoever replaces something shown (Freeze Simulation, Bake to Keys)
/// gets it built again at the next look.
#[test]
fn a_replaced_snapshot_is_built_again() {
    let (mut e, system, _) = emitting();
    let before = shown(&e, system);
    e.scene.particle_points = Default::default();
    e.physics_show_current(false);
    assert_eq!(*shown(&e, system), *before);
}

/// Live play steps a missing frame and shows it; playing over frames
/// already simulated changes no cache.
#[test]
fn live_play_shows_each_frame_it_steps() {
    let (mut e, system, _) = emitting();
    e.anim.playing = Some(false);
    go_to(&mut e, 5);
    let caches = e.physics_revision();
    go_to(&mut e, 6);
    assert_eq!(e.physics_revision(), caches, "frame 6 was simulated");
    let six = shown(&e, system);
    go_to(&mut e, 7);
    assert_ne!(e.physics_revision(), caches, "frame 7 is stepped now");
    let seven = shown(&e, system);
    assert!(seven.len() > six.len(), "the emitter kept emitting");
    e.anim.playing = None;
}
