//! Constraints that change while they simulate, core side (physics
//! building block 3): keyed constraint channels and Enabled become the
//! setup's constraint tracks, a rule on a constraint reaches the solver,
//! a changed key re-simulates from the frame before it, and an off
//! constraint saves at version 199. Names are Operandi's own provisional
//! ones (PHYS-Q58).
use crate::*;
use glam::{DVec3, dvec3};
use operandi_physics as op;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, at: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap().into();
    item.transform.translation = at;
    item.id
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

fn set(e: &mut Editor, joint: u64, attr: &str, value: &str) {
    ok(
        e,
        &format!("operandi.physics.constraint.set item:{joint} attr:{attr} value:{value}"),
    );
}

/// A dynamic box at 3 m on a hinge to the world at its centre with a
/// strong motor at `speed`, selected.
fn motor_box(speed: f64) -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let bob = add_box(&mut e, dvec3(0., 3., 0.));
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{bob}"));
    e.scene.select_item(Some(bob));
    ok(&mut e, "operandi.physics.constraint.add type:hinge");
    let joint = e.scene.physics_constraints().next().unwrap().id;
    set(&mut e, joint, "motor", "true");
    set(&mut e, joint, "motorSpeed", &speed.to_string());
    set(&mut e, joint, "motorStrength", "100000");
    (e, bob, joint)
}

fn setup(e: &Editor) -> op::SimSetup {
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    physics_adapter::build_setup(&e.scene, solver)
        .unwrap()
        .unwrap()
        .setup
}

/// Keys the motor speed: `slow` at frame 1, `fast` from frame 20.
fn key_speed(e: &mut Editor, joint: u64, slow: &str, fast: &str) {
    go_to(e, 1);
    set(e, joint, "motorSpeed", slow);
    ok(
        e,
        &format!("operandi.key.set channels:{joint}:constraintMotorSpeed"),
    );
    go_to(e, 20);
    set(e, joint, "motorSpeed", fast);
    ok(
        e,
        &format!("operandi.key.set channels:{joint}:constraintMotorSpeed"),
    );
    go_to(e, 1);
}

fn speed_at(track: &op::ConstraintTrack, frame: i32) -> f32 {
    match track.at(frame).0 {
        op::ConstraintKind::Hinge { motor: Some(m), .. } => m.velocity,
        other => panic!("a hinge with a motor: {other:?}"),
    }
}

#[test]
fn a_keyed_motor_speed_becomes_a_constraint_track() {
    let (mut e, _, joint) = motor_box(0.0);
    assert!(setup(&e).constraint_tracks.is_empty(), "nothing keyed yet");
    key_speed(&mut e, joint, "0", "5");
    let s = setup(&e);
    let [track] = &s.constraint_tracks[..] else {
        panic!("one track: {:?}", s.constraint_tracks);
    };
    assert_eq!(track.constraint, op::ConstraintId(joint));
    assert_eq!(speed_at(track, 1), 0.0);
    assert_eq!(speed_at(track, 20), 5.0);
    assert!(track.enabled.is_empty(), "always on");
}

#[test]
fn a_keyed_motor_spins_the_box_up_during_the_run() {
    let (mut e, bob, joint) = motor_box(0.0);
    key_speed(&mut e, joint, "0", "3");
    ok(&mut e, "operandi.physics.simulate frame:40");
    let turned = |e: &mut Editor, frame| {
        go_to(e, frame);
        // The hinge turns about world X: how far Y has turned.
        let y = e
            .scene
            .world_matrix(bob)
            .unwrap()
            .y_axis
            .truncate()
            .normalize();
        y.z.atan2(y.y).abs()
    };
    assert!(turned(&mut e, 5) < 0.2, "barely turned while slow");
    assert!(turned(&mut e, 40) > 0.5, "turning by frame 40");
}

#[test]
fn an_off_constraint_lets_go_and_saves_at_version_199() {
    let (mut e, bob, joint) = motor_box(0.0);
    set(&mut e, joint, "enabled", "false");
    let s = setup(&e);
    assert_eq!(s.constraint_tracks.len(), 1);
    assert!(!s.constraint_tracks[0].at(1).1, "off from the start");
    ok(&mut e, "operandi.physics.simulate frame:24");
    go_to(&mut e, 24);
    let y = e.scene.world_matrix(bob).unwrap().w_axis.y;
    assert!(y < 2.5, "falls while off: {y}");
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 199);
    doc["version"] = 198.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("199"));
    set(&mut e, joint, "enabled", "true");
    let text = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(!text.contains("\"enabled\":true"), "on is left out");
}

#[test]
fn a_rule_on_a_constraint_reaches_the_solver() {
    let (mut e, _, joint) = motor_box(2.0);
    ok(
        &mut e,
        &format!(
            "operandi.physics.rule.add target:{joint} when:\"frame >= 10\" set:motorSpeed to:0"
        ),
    );
    let s = setup(&e);
    assert_eq!(
        s.rules.iter().map(|r| r.target).collect::<Vec<_>>(),
        [op::rules::RuleTarget::Constraint(op::ConstraintId(joint))]
    );
}

#[test]
fn a_changed_key_resimulates_from_the_frame_before_it() {
    let (mut e, _, joint) = motor_box(0.0);
    key_speed(&mut e, joint, "0", "3");
    let old = setup(&e);
    key_speed(&mut e, joint, "0", "4");
    let new = setup(&e);
    assert_eq!(old.static_hash(), new.static_hash());
    let from = physics_adapter::first_track_change(&old, &new).unwrap();
    let first = (1..=old.settings.frame_end)
        .find(|&f| old.constraint_tracks[0].at(f) != new.constraint_tracks[0].at(f))
        .unwrap();
    assert_eq!(from, first - 1);
}
