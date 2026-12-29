//! A Dynamics Solver's Time Scale (slow motion), core side: the channel
//! and command with their range and undo, a body falling slower, a keyed
//! scale read on every frame, and save and reopen as version 203. The
//! name and range are Operandi's own provisional ones (PHYS-Q01).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::*;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn refused(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err("should be refused")
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// A dynamic 0.5 m box 5 m up with nothing below, and the scene's
/// Dynamics Solver.
fn floating() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.5))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0.0, 5.0, 0.0);
    let b = item.id;
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{b}"));
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    (e, b, solver)
}

fn time_scale(e: &Editor, solver: u64) -> f64 {
    e.scene
        .item(solver)
        .and_then(Item::dynamics_solver)
        .unwrap()
        .time_scale
}

/// How far the box has fallen at `frame` after simulating up to it.
fn fallen(e: &mut Editor, b: u64, frame: i64) -> f64 {
    go_to(e, 0);
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    go_to(e, frame);
    5.0 - e.scene.world_matrix(b).unwrap().w_axis.y
}

#[test]
fn time_scale_is_a_channel_and_a_command_with_a_range_and_one_undo_step() {
    let (mut e, _, solver) = floating();
    assert_eq!(time_scale(&e, solver), 1.0);
    let undo = e.history.undo.len();
    ok(
        &mut e,
        &format!("item.channel item:{solver} name:solverTimeScale value:0.25"),
    );
    assert_eq!(time_scale(&e, solver), 0.25);
    assert_eq!(e.history.undo.len(), undo + 1, "one undo step");
    ok(
        &mut e,
        &format!("operandi.physics.solver.set item:{solver} attr:timeScale value:0.1"),
    );
    assert_eq!(time_scale(&e, solver), 0.1);
    for bad in ["0", "-1", "1000"] {
        let why = refused(
            &mut e,
            &format!("operandi.physics.solver.set item:{solver} attr:timeScale value:{bad}"),
        );
        assert!(why.contains("Time Scale"), "{bad}: {why}");
    }
    assert_eq!(
        time_scale(&e, solver),
        0.1,
        "a refused value changes nothing"
    );
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(time_scale(&e, solver), 1.0);
}

#[test]
fn a_body_falls_a_sixteenth_as_far_at_a_quarter_speed() {
    let (mut e, b, solver) = floating();
    let real = fallen(&mut e, b, 12);
    ok(
        &mut e,
        &format!("operandi.physics.solver.set item:{solver} attr:timeScale value:0.25"),
    );
    let slow = fallen(&mut e, b, 12);
    // A fall goes with the square of the time: a quarter of the time,
    // a sixteenth of the way.
    let ratio = slow / real;
    assert!(
        (ratio - 1.0 / 16.0).abs() < 0.01,
        "fell {slow} m in slow motion against {real} m: ratio {ratio}"
    );
}

#[test]
fn a_keyed_time_scale_is_read_on_every_frame() {
    let (mut e, b, solver) = floating();
    let key = |e: &mut Editor, frame: i64, value: f64| {
        go_to(e, frame);
        ok(
            e,
            &format!("item.channel item:{solver} name:solverTimeScale value:{value}"),
        );
        ok(
            e,
            &format!("operandi.key.set channels:{solver}:solverTimeScale"),
        );
    };
    key(&mut e, 0, 1.0);
    key(&mut e, 6, 1.0);
    key(&mut e, 7, 0.1);
    // The first 6 frames are real time: the box falls as far as without
    // a scale.
    let early = fallen(&mut e, b, 6);
    // Real time for 6 frames, then slow: less than real time throughout,
    // more than slow motion throughout.
    let eased = fallen(&mut e, b, 18);
    ok(
        &mut e,
        &format!("item.channel item:{solver} name:solverTimeScale value:1"),
    );
    e.scene.animation.channels.clear();
    let real = fallen(&mut e, b, 18);
    assert!(
        (early - fallen(&mut e, b, 6)).abs() < 1e-9,
        "real time up to the keys"
    );
    assert!(eased < 0.5 * real, "fell {eased} m eased against {real} m");
    assert!(eased > fallen_at_a_tenth(), "fell {eased} m");
}

/// How far a body falls in 18 frames at a tenth of real time.
fn fallen_at_a_tenth() -> f64 {
    let (mut e, b, solver) = floating();
    ok(
        &mut e,
        &format!("operandi.physics.solver.set item:{solver} attr:timeScale value:0.1"),
    );
    fallen(&mut e, b, 18)
}

#[test]
fn time_scale_saves_as_version_203_and_older_files_refuse_it() {
    let version = |e: &Editor| {
        let bytes = persistence::encode(&e.scene).unwrap();
        let doc: Value = serde_json::from_slice(&bytes).unwrap();
        (doc["version"].as_u64().unwrap(), doc, bytes)
    };
    let (mut e, _, solver) = floating();
    assert!(version(&e).0 < 203, "real time needs no new version");
    ok(
        &mut e,
        &format!("operandi.physics.solver.set item:{solver} attr:timeScale value:0.05"),
    );
    let (v, mut doc, bytes) = version(&e);
    assert_eq!(v, 203);
    let back = persistence::decode(&bytes).unwrap();
    let back = back.item(solver).and_then(Item::dynamics_solver).unwrap();
    assert_eq!(back.time_scale, 0.05);
    doc["version"] = 178.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("203"));
}
