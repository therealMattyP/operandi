//! The simulation caches' memory budget (`PhysicsRuntime::
//! set_cache_budget`): frames past it keep their points in a file and
//! show the same; looking through the frames for events, playing and
//! saving leave the memory within the budget.
#![cfg(feature = "physics")]
use std::sync::Arc;

use operandi_core::physics_particles::PointData;
use operandi_core::*;

const LAST: i64 = 12;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// An emitter of 24000 particles a second (a thousand a frame, about
/// 76 KB), simulated to frame 12 under `budget` bytes when given: the
/// editor and the Particles item.
fn emitting(budget: Option<u64>) -> (Editor, u64) {
    let mut e = Editor::default();
    if let Some(bytes) = budget {
        e.physics.set_cache_budget(bytes);
    }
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

#[test]
fn frames_past_the_budget_show_the_same_points() {
    let (mut roomy, system) = emitting(None);
    let (mut tight, _) = emitting(Some(1));
    assert_eq!(roomy.physics.cache_memory().on_disk, 0);
    let all = roomy.physics.cache_memory().in_memory;
    assert!(all > 500_000, "about 76 KB a thousand points: {all}");
    let memory = tight.physics.cache_memory();
    assert!(memory.on_disk > all / 2, "{memory:?}");
    assert!(memory.in_memory < all / 3, "{memory:?}");
    for frame in [3, 7, LAST, 5] {
        go_to(&mut roomy, frame);
        go_to(&mut tight, frame);
        let points = shown(&tight, system);
        assert!(points.len() > 1000, "frame {frame}: {}", points.len());
        assert_eq!(*points, *shown(&roomy, system), "frame {frame}");
        let memory = tight.physics.cache_memory();
        assert!(
            memory.in_memory < all / 3,
            "after frame {frame}: {memory:?}"
        );
    }
}

/// The events and a save look at every frame.
#[test]
fn events_and_a_save_leave_the_memory_within_the_budget() {
    let (mut e, system) = emitting(Some(1));
    let before = e.physics.cache_memory().in_memory;
    let _ = e.physics_events(0.0);
    assert_eq!(e.physics.cache_memory().in_memory, before, "bodies only");
    let folder = std::env::temp_dir().join(format!("operandi-cache-budget-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let scene = folder.join("scene.opscene");
    persistence::save(&scene, &e.scene).unwrap();
    e.physics_save_cache(&scene).unwrap();
    assert!(e.physics.cache_memory().in_memory <= before);
    // The file holds every frame's points, the ones in the file too.
    go_to(&mut e, 8);
    let simulated = shown(&e, system);
    let mut opened = Editor {
        scene: persistence::load(&scene).unwrap(),
        ..Editor::default()
    };
    opened.physics_load_cache(&scene);
    go_to(&mut opened, 8);
    assert_eq!(*shown(&opened, system), *simulated);
    let _ = std::fs::remove_dir_all(folder);
}

/// A scene opened with a cache bigger than the budget: the frames come
/// in a frame at a time and keep to it, and show the same.
#[test]
fn an_opened_scenes_cache_comes_in_within_the_budget() {
    let (mut e, system) = emitting(None);
    let all = e.physics.cache_memory().in_memory;
    let folder = std::env::temp_dir().join(format!("operandi-cache-open-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let scene = folder.join("scene.opscene");
    persistence::save(&scene, &e.scene).unwrap();
    e.physics_save_cache(&scene).unwrap();
    assert_eq!(e.physics.cache_memory().on_disk, 0, "a save spills nothing");
    go_to(&mut e, 8);
    let simulated = shown(&e, system);

    let mut opened = Editor {
        scene: persistence::load(&scene).unwrap(),
        ..Editor::default()
    };
    opened.physics.set_cache_budget(1);
    opened.physics_load_cache(&scene);
    let memory = opened.physics.cache_memory();
    assert!(memory.on_disk > all / 2, "{memory:?}");
    assert!(memory.in_memory < all / 3, "{memory:?}");
    go_to(&mut opened, 8);
    assert_eq!(*shown(&opened, system), *simulated);
    let _ = std::fs::remove_dir_all(folder);
}

/// A budget set later takes the frames out of memory then.
#[test]
fn a_smaller_budget_applies_to_what_is_cached() {
    let (e, _) = emitting(None);
    let all = e.physics.cache_memory().in_memory;
    e.physics.set_cache_budget(1);
    let memory = e.physics.cache_memory();
    assert!(memory.in_memory < all / 3, "{memory:?}");
    assert!(memory.on_disk > all / 2, "{memory:?}");
}

/// The Dynamics Solver's Cache Size row: nothing before a frame is
/// simulated, then what is in memory and, once frames spill, on disk.
#[test]
fn the_cache_size_reads_as_memory_and_disk() {
    assert_eq!(Editor::default().physics.cache_size_text(), None);
    let (roomy, _) = emitting(None);
    let text = roomy.physics.cache_size_text().expect("frames in memory");
    assert!(text.ends_with(" in memory"), "{text}");
    let (tight, _) = emitting(Some(1));
    let text = tight.physics.cache_size_text().expect("frames on disk");
    let parts: Vec<&str> = text.split(", ").collect();
    assert_eq!(parts.len(), 2, "{text}");
    assert!(parts[0].ends_with(" in memory"), "{text}");
    assert!(parts[1].ends_with(" on disk"), "{text}");
}
