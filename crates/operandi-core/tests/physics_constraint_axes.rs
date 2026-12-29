//! Custom (six-axis) constraints, core side (physics building block 2):
//! the axis settings through `operandi.physics.constraint.set` and
//! `item.channel`, their checks and undo, save and reopen at version 198,
//! and a Custom constraint simulated through the scene adapter.
//! Names and defaults are Operandi's own provisional ones (PHYS-Q57).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::physics_constraint_axes::{AxisDrive, AxisMode};
use operandi_core::physics_constraints::ConstraintType;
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

/// A dynamic box at 3 m held to the world by a Custom constraint at its
/// centre, selected.
fn held_box() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let bob = add_box(&mut e, dvec3(0., 3., 0.));
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{bob}"));
    e.scene.select_item(Some(bob));
    ok(&mut e, "operandi.physics.constraint.add type:custom");
    let joint = e.scene.physics_constraints().next().unwrap().id;
    (e, bob, joint)
}

fn axes(e: &Editor, joint: u64) -> operandi_core::physics_constraint_axes::Axes {
    *e.scene
        .item(joint)
        .unwrap()
        .physics_constraint()
        .unwrap()
        .axes
}

#[test]
fn a_new_custom_constraint_starts_with_every_axis_locked() {
    let (e, _, joint) = held_box();
    let c = e.scene.item(joint).unwrap().physics_constraint().unwrap();
    assert_eq!(c.kind, ConstraintType::Custom);
    assert!(c.axes.iter().all(|a| a.mode == AxisMode::Locked));
    assert!(c.axes.iter().all(|a| a.drive == AxisDrive::None));
}

#[test]
fn axis_settings_edit_check_and_undo() {
    let (mut e, _, joint) = held_box();
    let set = |e: &mut Editor, attr: &str, value: &str| {
        ok(
            e,
            &format!("operandi.physics.constraint.set item:{joint} attr:{attr} value:{value}"),
        );
    };
    set(&mut e, "turnY.mode", "limited");
    set(&mut e, "turnY.lower", "-0.5");
    set(&mut e, "turnY.drive", "spring");
    set(&mut e, "turnY.stiffness", "250");
    set(&mut e, "moveX.mode", "free");
    let a = axes(&e, joint);
    assert_eq!(a[4].mode, AxisMode::Limited);
    assert_eq!(a[4].lower, -0.5);
    assert_eq!(a[4].drive, AxisDrive::Spring);
    assert_eq!(a[4].stiffness, 250.0);
    assert_eq!(a[0].mode, AxisMode::Free);
    let line = |attr: &str, value: &str| {
        format!("operandi.physics.constraint.set item:{joint} attr:{attr} value:{value}")
    };
    assert!(err(&mut e, &line("turnQ.mode", "free")).contains("moveX"));
    assert!(err(&mut e, &line("turnY.bogus", "1")).contains("stiffness"));
    assert!(err(&mut e, &line("turnY.mode", "wobbly")).contains("limited"));
    assert!(err(&mut e, &line("turnY.maxForce", "-1")).contains("between 0"));
    assert!(err(&mut e, &line("turnY.velocity", "inf")).contains("finite"));
    assert_eq!(
        axes(&e, joint)[4].stiffness,
        250.0,
        "refused edits change nothing"
    );
    // Each set was one undo step.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(axes(&e, joint)[0].mode, AxisMode::Locked);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(axes(&e, joint)[4].stiffness, 1000.0);
}

#[test]
fn axis_channels_read_and_set_like_the_command() {
    let (mut e, _, joint) = held_box();
    ok(
        &mut e,
        &format!("item.channel item:{joint} name:constraintTurnXMode value:free"),
    );
    ok(
        &mut e,
        &format!("item.channel item:{joint} name:constraintTurnXDrive value:motor"),
    );
    ok(
        &mut e,
        &format!("item.channel item:{joint} name:constraintTurnXVelocity value:3"),
    );
    let a = axes(&e, joint);
    assert_eq!(
        (a[3].mode, a[3].drive, a[3].velocity),
        (AxisMode::Free, AxisDrive::Motor, 3.0)
    );
    let read = command_line::run_line(
        &mut e,
        &format!("item.channel item:{joint} name:constraintTurnXVelocity value:?"),
    )
    .expect("headless")
    .expect("answers");
    assert!(read.unwrap_or_default().contains('3'));
    let refused = command_line::run_line(
        &mut e,
        &format!("item.channel item:{joint} name:constraintMoveZStiffness value:-5"),
    )
    .expect("headless");
    assert!(refused.is_err());
}

#[test]
fn custom_constraints_save_at_version_198_and_old_ones_stay_as_they_were() {
    let (mut e, _, joint) = held_box();
    ok(
        &mut e,
        &format!("operandi.physics.constraint.set item:{joint} attr:turnZ.mode value:free"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 198);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(joint).unwrap().physics_constraint(),
        e.scene.item(joint).unwrap().physics_constraint()
    );
    doc["version"] = 189.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("198"));
    // A hinge saves without axes and needs no newer version.
    ok(
        &mut e,
        &format!("operandi.physics.constraint.set item:{joint} attr:type value:hinge"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.constraint.set item:{joint} attr:turnZ.mode value:locked"),
    );
    let text = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(!text.contains("\"axes\""), "no axes in the file");
    let doc: Value = serde_json::from_str(&text).unwrap();
    assert!(doc["version"].as_u64().unwrap() < 198);
}

#[test]
fn a_motor_on_a_free_turn_spins_the_box_in_place() {
    let (mut e, bob, joint) = held_box();
    for (attr, value) in [
        ("turnY.mode", "free"),
        ("turnY.drive", "motor"),
        ("turnY.velocity", "1"),
        ("turnY.maxForce", "100000"),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.constraint.set item:{joint} attr:{attr} value:{value}"),
        );
    }
    ok(&mut e, "operandi.physics.simulate frame:49");
    go_to(&mut e, 49);
    let m = e.scene.world_matrix(bob).unwrap();
    let p = m.w_axis.truncate();
    assert!(p.distance(dvec3(0., 3., 0.)) < 0.02, "held in place: {p}");
    // Two seconds at 1 rad/s about Y: X turned by about 2 rad.
    let x = m.x_axis.truncate().normalize();
    let angle = (-x.z).atan2(x.x);
    assert!((angle - 2.0).abs() < 0.15, "turned {angle}");
}

#[test]
fn a_custom_constraint_with_flipped_limits_is_reported() {
    let (mut e, _, joint) = held_box();
    for (attr, value) in [
        ("moveY.mode", "limited"),
        ("moveY.lower", "0.5"),
        ("moveY.upper", "-0.5"),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.constraint.set item:{joint} attr:{attr} value:{value}"),
        );
    }
    e.physics_sync();
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    let problems = e.physics_problems(solver);
    assert!(
        problems.iter().any(|p| p.contains("Move Y")),
        "{problems:?}"
    );
}
