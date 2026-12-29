//! A scene's cache file written in the background (`PhysicsRuntime::
//! save_in_background`, physics_save.rs): the same file as a save in
//! place writes, with the frames of when it was asked for; whoever opens
//! the scene waits for it, and a newer save of the same scene is the one
//! that stays.
#![cfg(feature = "physics")]
use std::path::{Path, PathBuf};
use std::sync::Arc;

use operandi_core::physics_particles::PointData;
use operandi_core::physics_runtime::{
    FrameStatus, cache_path, finish_cache_saves, take_cache_saves_ended,
};
use operandi_core::*;

const LAST: i64 = 12;
/// The range starts at frame 0.
const FRAMES: usize = LAST as usize + 1;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// An emitter of a thousand particles a frame, simulated to frame 12:
/// the editor and the Particles item.
fn emitting() -> (Editor, u64) {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.particles.add position:[0,2,0]");
    let system = e.scene.particle_systems().next().unwrap().id;
    let emitter = e.scene.particle_emitters().next().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.physics.emitter.set item:{emitter} attr:rate value:24000"),
    );
    ok(&mut e, &format!("operandi.physics.simulate frame:{LAST}"));
    (e, system)
}

fn shown(e: &Editor, system: u64) -> Arc<PointData> {
    let points = e.scene.particle_points.get(system).expect("shown points");
    points.data.clone()
}

/// A fresh folder for one test, and a scene file in it.
fn scene_in(name: &str) -> (PathBuf, PathBuf) {
    let folder = std::env::temp_dir().join(format!("operandi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let scene = folder.join("scene.opscene");
    (folder, scene)
}

/// The scene opened from its file, with the cache beside it.
fn opened(scene: &Path) -> Editor {
    let mut e = Editor {
        scene: persistence::load(scene).unwrap(),
        ..Editor::default()
    };
    e.physics_load_cache(scene);
    e
}

fn valid_frames(e: &Editor) -> usize {
    let bars = e.physics_cache_bars();
    let frames = bars[0].frames.iter();
    frames.filter(|&&f| f == FrameStatus::Valid).count()
}

/// The only test that takes the ended saves: they are the program's,
/// and another test taking them would leave this one without.
#[test]
fn a_save_in_the_background_writes_the_file_a_save_in_place_writes() {
    let (e, _) = emitting();
    let (folder, here) = scene_in("save-same");
    let there = folder.join("there.opscene");
    assert_eq!(e.physics_save_cache(&here), Ok(None));
    e.physics.save_in_background(true);
    assert_eq!(e.physics_save_cache(&there), Ok(None));
    finish_cache_saves();
    let written = std::fs::read(cache_path(&there)).unwrap();
    assert!(written.len() > 100_000, "{} bytes", written.len());
    assert!(written == std::fs::read(cache_path(&here)).unwrap());
    assert!(!cache_path(&there).with_extension("opsim.tmp").exists());
    let ended = take_cache_saves_ended();
    let mine: Vec<_> = (ended.iter())
        .filter(|s| s.path == cache_path(&there))
        .collect();
    assert_eq!(mine.len(), 1, "{ended:?}");
    assert_eq!(mine[0].result, Ok(None));
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_scene_opened_right_after_its_save_waits_for_the_cache() {
    let (mut e, system) = emitting();
    let (folder, scene) = scene_in("save-open");
    e.physics.save_in_background(true);
    persistence::save(&scene, &e.scene).unwrap();
    e.physics_save_cache(&scene).unwrap();
    // No waiting here: the cache file may not even be there yet.
    let mut again = opened(&scene);
    assert_eq!(valid_frames(&again), FRAMES);
    go_to(&mut e, 8);
    go_to(&mut again, 8);
    assert_eq!(*shown(&again, system), *shown(&e, system));
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn the_file_holds_the_frames_of_when_the_save_was_asked_for() {
    let (mut e, system) = emitting();
    let (folder, scene) = scene_in("save-then-clear");
    e.physics.save_in_background(true);
    persistence::save(&scene, &e.scene).unwrap();
    go_to(&mut e, 8);
    let simulated = shown(&e, system);
    e.physics_save_cache(&scene).unwrap();
    // Straight away every frame is thrown away.
    ok(&mut e, "operandi.physics.clearCache");
    assert_eq!(valid_frames(&e), 1, "only the start is left");
    let mut again = opened(&scene);
    assert_eq!(valid_frames(&again), FRAMES);
    go_to(&mut again, 8);
    assert_eq!(*shown(&again, system), *simulated);
    let _ = std::fs::remove_dir_all(folder);
}

/// With nothing simulated a save removes the file; with frames it
/// writes one. Whichever was asked for last is what is there, in the
/// background and in place.
#[test]
fn the_newest_save_of_a_scene_is_the_one_that_stays() {
    let (mut e, _) = emitting();
    let (folder, scene) = scene_in("save-newest");
    e.physics.save_in_background(true);
    e.physics_save_cache(&scene).unwrap();
    ok(&mut e, "operandi.physics.clearCache");
    e.physics_save_cache(&scene).unwrap();
    finish_cache_saves();
    assert!(!cache_path(&scene).exists(), "the save without frames");

    ok(&mut e, &format!("operandi.physics.simulate frame:{LAST}"));
    e.physics_save_cache(&scene).unwrap();
    finish_cache_saves();
    assert!(cache_path(&scene).exists(), "the save with frames");

    // A save in place right after one in the background: the one in the
    // background is called off or through before, never after.
    e.physics_save_cache(&scene).unwrap();
    ok(&mut e, "operandi.physics.clearCache");
    e.physics.save_in_background(false);
    e.physics_save_cache(&scene).unwrap();
    assert!(!cache_path(&scene).exists());
    finish_cache_saves();
    assert!(!cache_path(&scene).exists());
    assert!(!cache_path(&scene).with_extension("opsim.tmp").exists());
    let _ = std::fs::remove_dir_all(folder);
}
