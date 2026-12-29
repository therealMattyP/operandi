//! A liquid whose mesh stays full (Keep Full, PHYS-Q61): one undo step per
//! row, frames refused when not whole, a tap that pours far more than the
//! same mesh filled once, a tap that opens later starting empty, a tap
//! with Fill Mesh off filling as it pours, and saved
//! as its own scene file version (`scene-features/keep_full.feature`) only
//! when set.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn err(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err("should be refused")
}

fn set(e: &mut Editor, id: u64, what: &str) {
    ok(
        e,
        &format!("operandi.physics.continuum.set item:{id} attr:{what}"),
    );
}

/// A 0.1 m liquid cube high in a 1 m wide domain, moving down at 1 m/s;
/// returns its id.
fn nozzle(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.1))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0., 0.6, 0.);
    let id = item.id;
    ok(
        e,
        &format!("operandi.physics.continuum.make item:{id} type:liquid"),
    );
    for what in [
        "domain value:[-0.5,0,-0.5,0.5,0.8,0.5]",
        "resolution value:0.025",
        "velocity value:[0,-1,0]",
    ] {
        set(e, id, what);
    }
    id
}

fn source(e: &Editor, id: u64) -> (bool, Option<i32>, Option<i32>) {
    let c = e.scene.item(id).unwrap().continuum().unwrap();
    (c.keep_full, c.keep_full_start, c.keep_full_end)
}

#[test]
fn keep_full_rows_are_one_undo_step_each_and_take_whole_frames() {
    let mut e = Editor::default();
    let id = nozzle(&mut e);
    assert_eq!(
        source(&e, id),
        (false, None, None),
        "a new liquid fills once"
    );
    set(&mut e, id, "keepFull value:on");
    set(&mut e, id, "keepFullStart value:5");
    set(&mut e, id, "keepFullEnd value:20");
    assert_eq!(source(&e, id), (true, Some(5), Some(20)));
    set(&mut e, id, "keepFullEnd value:auto");
    assert_eq!(source(&e, id), (true, Some(5), None));
    for _ in 0..3 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(source(&e, id), (true, None, None));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(source(&e, id), (false, None, None));
    for bad in ["keepFullStart value:1.5", "keepFullEnd value:soon"] {
        let msg = err(
            &mut e,
            &format!("operandi.physics.continuum.set item:{id} attr:{bad}"),
        );
        assert!(msg.contains("frame"), "{bad}: {msg}");
    }
    assert_eq!(source(&e, id), (false, None, None));
}

/// The liquid's points at `frame` after simulating to `last`.
fn points(e: &mut Editor, id: u64, frames: &[i32]) -> Vec<usize> {
    let last = frames.iter().max().unwrap();
    ok(e, &format!("operandi.physics.simulate frame:{last}"));
    frames
        .iter()
        .map(|&f| {
            let t = e.scene.time.rate.tick_of(i64::from(f));
            e.set_current_time(t, false).unwrap();
            let scene = e.evaluated(Purpose::Final);
            scene.item(id).unwrap().mesh.vertices.len()
        })
        .collect()
}

#[test]
fn a_tap_pours_on_and_a_filled_mesh_only_falls() {
    let mut once = Editor::default();
    let id = nozzle(&mut once);
    let filled = points(&mut once, id, &[12]);
    let mut tap = Editor::default();
    let id = nozzle(&mut tap);
    set(&mut tap, id, "keepFull value:on");
    let poured = points(&mut tap, id, &[2, 12]);
    println!("filled once {filled:?}, tap {poured:?}");
    assert!(filled[0] > 100, "the mesh was filled");
    assert!(poured[0] > 100, "an Auto start starts full");
    // 11 frames at 1 m/s through 0.1 m × 0.1 m pour about 4.6 times the
    // cube's volume on top of it.
    assert!(
        poured[1] > 3 * filled[0],
        "tap {} vs filled once {}",
        poured[1],
        filled[0]
    );
}

#[test]
fn a_tap_that_opens_later_starts_empty() {
    let mut e = Editor::default();
    let id = nozzle(&mut e);
    set(&mut e, id, "keepFull value:on");
    set(&mut e, id, "keepFullStart value:6");
    let got = points(&mut e, id, &[4, 12]);
    println!("tap opening on frame 6: {got:?}");
    assert!(got[0] < 10, "nothing before it opens: {got:?}");
    assert!(got[1] > 100, "it pours once open: {got:?}");
}

#[test]
fn a_tap_without_fill_mesh_fills_as_it_pours() {
    let mut e = Editor::default();
    let id = nozzle(&mut e);
    set(&mut e, id, "fillMesh value:off");
    set(&mut e, id, "keepFull value:on");
    let got = points(&mut e, id, &[12]);
    assert!(got[0] > 100, "Keep Full pours into the empty mesh: {got:?}");
}

#[test]
fn keep_full_saves_as_its_version_and_older_files_refuse_it() {
    let version = scene_features::version_of("keep_full").expect("a feature");
    let mut e = Editor::default();
    let id = nozzle(&mut e);
    let plain: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(plain["version"].as_u64().unwrap() < u64::from(version));
    let text = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(!text.contains("keepFull"));
    for what in [
        "keepFull value:on",
        "keepFullStart value:3",
        "keepFullEnd value:9",
    ] {
        set(&mut e, id, what);
        let bytes = persistence::encode(&e.scene).unwrap();
        let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(doc["version"], version, "{what}");
        let back = persistence::decode(&bytes).unwrap();
        assert_eq!(
            back.item(id).unwrap().continuum(),
            e.scene.item(id).unwrap().continuum()
        );
        doc["version"] = (version - 1).into();
        let older = serde_json::to_vec(&doc).unwrap();
        let refused = persistence::decode(&older).unwrap_err();
        assert!(refused.contains("keeps its mesh full"), "{refused}");
        assert!(refused.contains(&version.to_string()), "{refused}");
        // Each one alone needs the newer file.
        e.dispatch(Command::Undo).unwrap();
    }
}
