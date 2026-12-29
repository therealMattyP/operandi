//! Building the solvers' setups on their own thread
//! (`PhysicsRuntime::build_in_background`): a sync returns at once and
//! the caches follow, the last of several changes wins, whatever needs
//! the setups now waits for them, a closed scene's setups never arrive,
//! and an opened scene's cache file is read there.
#![cfg(feature = "physics")]
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use glam::{DVec3, dvec3};
use operandi_core::physics_runtime::FrameStatus;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// A box above a ground collider, frames 0 to 20, simulated to the end;
/// every sync from here on goes to the build thread.
fn drop_scene() -> (Editor, u64) {
    let mut e = Editor::default();
    let ground = add_box(&mut e, "Ground", dvec3(0., -0.5, 0.), dvec3(20., 1., 20.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{ground}"),
    );
    let body = add_box(&mut e, "Box", dvec3(0., 3., 0.), DVec3::ONE);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{body}"));
    ok(&mut e, "operandi.physics.solver.set attr:end value:20");
    ok(&mut e, "operandi.physics.simulate");
    e.physics.build_in_background(Some(Duration::ZERO));
    (e, body)
}

fn statuses(e: &Editor) -> Vec<FrameStatus> {
    let bars = e.physics_cache_bars();
    bars.into_iter().next().map_or_else(Vec::new, |b| b.frames)
}

/// Waits until the build thread is through.
fn built(e: &Editor) {
    let start = Instant::now();
    while e.physics.building() {
        assert!(start.elapsed() < Duration::from_secs(60), "still building");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn height(e: &Editor, body: u64) -> f64 {
    let world = e.scene.world_matrix(body).unwrap();
    world.transform_point3(DVec3::ZERO).y
}

#[test]
fn a_change_is_built_on_the_thread_and_the_cache_follows() {
    let (mut e, _) = drop_scene();
    assert!(statuses(&e).iter().all(|&f| f == FrameStatus::Valid));
    let revision = e.physics_revision();
    ok(
        &mut e,
        "operandi.physics.solver.set attr:gravity value:[0,-2,0]",
    );
    e.physics_sync();
    built(&e);
    assert!(e.physics_revision() > revision, "the window hears of it");
    let after = statuses(&e);
    assert_eq!(after[0], FrameStatus::Valid, "the start frame is new");
    assert!(after[1..].iter().all(|&f| f == FrameStatus::Stale));
    // Asking again for the same document builds nothing.
    let revision = e.physics_revision();
    e.physics_sync();
    assert!(!e.physics.building());
    assert_eq!(e.physics_revision(), revision);
}

/// Changes in a row: the caches end up with the last one's setups. The
/// last here turns the solver off, which leaves no cache at all; turned
/// on again, its cache starts anew.
#[test]
fn the_last_of_several_changes_wins() {
    let (mut e, _) = drop_scene();
    for _ in 0..10 {
        for change in [
            "attr:gravity value:[0,-1,0]",
            "attr:gravity value:[0,-3,0]",
            "attr:enable value:false",
        ] {
            ok(&mut e, &format!("operandi.physics.solver.set {change}"));
            e.physics_sync();
        }
        built(&e);
        assert!(statuses(&e).is_empty(), "the solver is off");
        ok(&mut e, "operandi.physics.solver.set attr:enable value:true");
        e.physics_sync();
        built(&e);
        let on = statuses(&e);
        assert_eq!(on.len(), 21);
        assert_eq!(on[0], FrameStatus::Valid);
        assert!(on[1..].iter().all(|&f| f == FrameStatus::Missing));
    }
}

/// The setups the thread built simulate like those built in place.
#[test]
fn frames_of_setups_built_on_the_thread_are_the_same() {
    let (mut e, body) = drop_scene();
    ok(
        &mut e,
        "operandi.physics.solver.set attr:gravity value:[0,-20,0]",
    );
    e.physics_sync();
    built(&e);
    let job = e.physics_job(Some(10)).unwrap();
    job.run(&AtomicBool::new(false), |_| {}).unwrap();
    ok(&mut e, "operandi.time.set frame:10");
    let (mut plain, plain_body) = drop_scene();
    plain.physics.build_in_background(None);
    ok(
        &mut plain,
        "operandi.physics.solver.set attr:gravity value:[0,-20,0]",
    );
    ok(&mut plain, "operandi.physics.simulate frame:10");
    ok(&mut plain, "operandi.time.set frame:10");
    assert_eq!(height(&e, body), height(&plain, plain_body));
    assert!(height(&e, body) < 2.0, "it fell: {}", height(&e, body));
}

/// A Simulate asked for while the thread still builds waits for it: its
/// frames are of the document as it is now.
#[test]
fn what_needs_the_setups_now_waits_for_the_thread() {
    let (mut e, _) = drop_scene();
    ok(
        &mut e,
        "operandi.physics.solver.set attr:gravity value:[0,-2,0]",
    );
    e.physics_sync();
    let job = e.physics_job(None).unwrap();
    assert!(!e.physics.building(), "the job waited for the build");
    let before = job.progress();
    assert_eq!((before.done, before.total), (0, 20), "all frames are stale");
    job.run(&AtomicBool::new(false), |_| {}).unwrap();
    assert!(statuses(&e).iter().all(|&f| f == FrameStatus::Valid));
    assert!(e.physics_ready_at(20));
}

/// While the thread builds, no frame counts as ready: the caches are of
/// the document before the change.
#[test]
fn nothing_is_ready_while_the_thread_builds() {
    let (mut e, _) = drop_scene();
    assert!(e.physics_ready_at(20));
    ok(
        &mut e,
        "operandi.physics.solver.set attr:gravity value:[0,-2,0]",
    );
    e.physics_sync();
    // Either it still builds, or the frames are stale already.
    assert!(!e.physics_ready_at(20));
    built(&e);
    assert!(!e.physics_ready_at(20), "stale now");
}

/// A scene closed while its setups are built: they never arrive in the
/// next scene's caches.
#[test]
fn a_closed_scenes_setups_never_arrive() {
    let (mut e, _) = drop_scene();
    // Closed a little later each time: before the thread began, while it
    // builds, and after it is through.
    for wait in 0..40 {
        ok(
            &mut e,
            "operandi.physics.solver.set attr:gravity value:[0,-2,0]",
        );
        e.physics_sync();
        std::thread::sleep(Duration::from_micros(50 * wait));
        e.physics.reset();
        built(&e);
        assert!(statuses(&e).is_empty(), "nothing of the closed scene");
        ok(
            &mut e,
            "operandi.physics.solver.set attr:gravity value:[0,-9,0]",
        );
        e.physics_sync_now();
        assert_eq!(statuses(&e).len(), 21);
    }
}

/// An opened scene's cache file is read on the thread: the frames are
/// there once it is through, valid as they were saved.
#[test]
fn an_opened_scenes_cache_file_is_read_on_the_thread() {
    let (mut e, body) = drop_scene();
    let folder =
        std::env::temp_dir().join(format!("operandi-physics-build-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let scene = folder.join("scene.opscene");
    persistence::save(&scene, &e.scene).unwrap();
    e.physics_save_cache(&scene).unwrap();

    let mut opened = Editor {
        scene: persistence::load(&scene).unwrap(),
        ..Editor::default()
    };
    opened
        .physics
        .build_in_background(Some(Duration::from_secs(3600)));
    opened.physics_load_cache(&scene);
    built(&opened);
    assert!(statuses(&opened).iter().all(|&f| f == FrameStatus::Valid));
    ok(&mut opened, "operandi.time.set frame:20");
    ok(&mut e, "operandi.time.set frame:20");
    assert_eq!(height(&opened, body), height(&e, body));
    let _ = std::fs::remove_dir_all(folder);
}
