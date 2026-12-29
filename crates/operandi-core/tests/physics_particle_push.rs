//! Particles that push bodies, core side: the setting's command, channel,
//! query and undo, a burst shot up at a Dynamic box lifting it only with
//! Push Bodies on, and save and reopen as version 196.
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

fn answer(e: &mut Editor, text: &str) -> Value {
    let answer = command_line::run_line(e, text)
        .expect("headless")
        .expect("answers")
        .expect("some JSON");
    serde_json::from_str(&answer).unwrap()
}

fn version(e: &Editor) -> (u64, Value, Vec<u8>) {
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    (doc["version"].as_u64().unwrap(), doc, bytes)
}

/// No gravity, a Dynamic 0.4 m box 1 m up, and a point emitter at the
/// origin shooting particles straight up at it on frames 1 to 3. Gives
/// the box and the Particles item.
fn shot_at_a_box(e: &mut Editor) -> (u64, u64) {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Box".into();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0.0, 1.0, 0.0);
    let b = item.id;
    ok(e, &format!("operandi.physics.makeDynamic item:{b}"));
    e.scene.select_item(None);
    ok(e, "operandi.physics.particles.add position:[0,0,0]");
    ok(e, "operandi.physics.solver.set attr:gravity value:[0,0,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    let m = e.scene.particle_emitters().next().unwrap().id;
    for set in [
        "lifetime value:0",
        "end value:3",
        "speed value:4",
        "rate value:600",
    ] {
        ok(
            e,
            &format!("operandi.physics.emitter.set item:{m} attr:{set}"),
        );
    }
    (b, s)
}

/// Where the box is at `frame`, simulating to it.
fn box_at(e: &mut Editor, b: u64, frame: i64) -> DVec3 {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let scene = e.evaluated(Purpose::Final);
    scene.world_matrix(b).unwrap().transform_point3(DVec3::ZERO)
}

#[test]
fn particles_lift_a_box_only_with_push_bodies_on() {
    let mut e = Editor::default();
    let (b, s) = shot_at_a_box(&mut e);
    let pushes = |e: &Editor| e.scene.item(s).unwrap().particles().unwrap().push_bodies;
    assert!(!pushes(&e), "off for a new system");
    let still = box_at(&mut e, b, 20);
    assert!((still.y - 1.0).abs() < 1e-6, "the box stays: {still}");

    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:pushBodies value:on"),
    );
    assert!(pushes(&e));
    let q = answer(&mut e, "operandi.physics.query");
    assert_eq!(q["particles"][0]["pushBodies"], true, "{q}");
    let lifted = box_at(&mut e, b, 20);
    assert!(lifted.y > 1.02, "the particles lift the box: {lifted}");

    e.dispatch(Command::Undo).unwrap();
    assert!(!pushes(&e));
    ok(
        &mut e,
        &format!("item.channel name:particlesPushBodies value:true item:{s}"),
    );
    assert!(pushes(&e), "the channel sets it too");
}

#[test]
fn push_bodies_saves_as_version_196_and_older_files_refuse_it() {
    let mut e = Editor::default();
    let (_, s) = shot_at_a_box(&mut e);
    assert!(version(&e).0 < 196);
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:pushBodies value:on"),
    );
    let (v, mut doc, bytes) = version(&e);
    assert_eq!(v, 196);
    let back = persistence::decode(&bytes).unwrap();
    assert!(back.item(s).unwrap().particles().unwrap().push_bodies);
    doc["version"] = 195.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("196"));
}
