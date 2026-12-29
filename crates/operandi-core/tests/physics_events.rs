//! The events of the simulated frames (`Editor::physics_events`) are kept
//! by frame (physics_event_scan.rs): read after each newly simulated
//! frame, or after frames were simulated again, they are the events one
//! look at the whole cache gives.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::physics_forces::EventKind;
use operandi_core::*;

const LAST: i64 = 36;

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

/// A floor and three boxes that land on it at different frames; the
/// boxes' ids.
fn dropped() -> (Editor, Vec<u64>) {
    let mut e = Editor::default();
    let floor = add_box(&mut e, "Floor", dvec3(0., -0.5, 0.), dvec3(10., 1., 10.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let boxes = [1.25, 2.0, 3.0]
        .iter()
        .enumerate()
        .map(|(i, &height)| {
            let at = dvec3(i as f64 * 2.0 - 2.0, height, 0.);
            let b = add_box(&mut e, &format!("Box {i}"), at, DVec3::splat(0.5));
            ok(&mut e, &format!("operandi.physics.makeDynamic item:{b}"));
            b
        })
        .collect();
    (e, boxes)
}

fn landings(events: &[physics_forces::PhysicsEvent]) -> Vec<i64> {
    let impact = |e: &&physics_forces::PhysicsEvent| matches!(e.kind, EventKind::Impact { .. });
    events.iter().filter(impact).map(|e| e.frame).collect()
}

#[test]
fn events_read_after_every_frame_are_those_of_one_look_at_the_end() {
    let (mut stepped, _) = dropped();
    let mut seen = 0;
    for frame in 1..=LAST {
        ok(
            &mut stepped,
            &format!("operandi.physics.simulate frame:{frame}"),
        );
        let now = stepped.physics_events(0.0).len();
        assert!(now >= seen, "frame {frame}: {now} after {seen}");
        seen = now;
    }
    let (mut whole, _) = dropped();
    ok(
        &mut whole,
        &format!("operandi.physics.simulate frame:{LAST}"),
    );
    let events = whole.physics_events(0.0);
    assert_eq!(stepped.physics_events(0.0), events);
    // Each box lands once, the higher ones later.
    let frames = landings(&events);
    assert_eq!(frames.len(), 3, "{events:?}");
    assert!(frames[0] < frames[1] && frames[1] < frames[2], "{frames:?}");
    // Another floor is read anew, and the first one again after it.
    let hard = stepped.physics_events(1e9);
    assert_eq!(hard, whole.physics_events(1e9));
    assert!(landings(&hard).is_empty());
    assert_eq!(stepped.physics_events(0.0), events);
}

/// A heavier box hits harder. Until its frames are simulated again the
/// cache shows the ones of before, stale, with their events; each frame
/// simulated again then brings its own.
#[test]
fn events_follow_the_frames_simulated_again() {
    let (mut e, boxes) = dropped();
    ok(&mut e, &format!("operandi.physics.simulate frame:{LAST}"));
    let before = e.physics_events(0.0);
    let heavier = format!(
        "operandi.physics.set item:{} attr:density value:8000",
        boxes[1]
    );
    ok(&mut e, &heavier);
    e.physics_sync_now();
    assert_eq!(e.physics_events(0.0), before, "the stale frames' events");
    ok(&mut e, &format!("operandi.physics.simulate frame:{LAST}"));
    let after = e.physics_events(0.0);
    assert_ne!(after, before, "the impulse of box 1 is another");
    let (mut fresh, _) = dropped();
    ok(&mut fresh, &heavier);
    ok(
        &mut fresh,
        &format!("operandi.physics.simulate frame:{LAST}"),
    );
    assert_eq!(after, fresh.physics_events(0.0));
    // Undone, the same the other way round.
    e.dispatch(Command::Undo).unwrap();
    e.physics_sync_now();
    assert_eq!(e.physics_events(0.0), after, "stale again");
    ok(&mut e, &format!("operandi.physics.simulate frame:{LAST}"));
    assert_eq!(e.physics_events(0.0), before);
}
