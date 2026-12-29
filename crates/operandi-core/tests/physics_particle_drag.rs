//! Drag by Size, core side: off for a new Particles item, its command,
//! query, channel and undo, and save and reopen (scene feature
//! `particle_drag_by_size`; a file without it stays at an older version).
#![cfg(feature = "physics")]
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

/// A scene with one Particles item; its id.
fn particles(e: &mut Editor) -> u64 {
    ok(e, "operandi.physics.particles.add position:[0,0,0]");
    e.scene.particle_systems().next().unwrap().id
}

fn by_size(e: &Editor, s: u64) -> bool {
    e.scene.item(s).unwrap().particles().unwrap().drag_by_size
}

#[test]
fn drag_by_size_is_off_and_set_by_command_channel_and_undo() {
    let mut e = Editor::default();
    let s = particles(&mut e);
    assert!(!by_size(&e, s), "off for a new system");
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:dragBySize value:on"),
    );
    assert!(by_size(&e, s));
    let q = answer(&mut e, "operandi.physics.query");
    assert_eq!(q["particles"][0]["dragBySize"], true, "{q}");
    e.dispatch(Command::Undo).unwrap();
    assert!(!by_size(&e, s), "undo turns it off again");
    ok(
        &mut e,
        &format!("item.channel name:particlesDragBySize value:true item:{s}"),
    );
    assert!(by_size(&e, s), "the channel sets it too");
}

#[test]
fn drag_by_size_survives_save_and_reopen_as_its_feature() {
    let feature = u64::from(scene_features::version_of("particle_drag_by_size").unwrap());
    let version = |e: &Editor| {
        let bytes = persistence::encode(&e.scene).unwrap();
        let doc: Value = serde_json::from_slice(&bytes).unwrap();
        (doc["version"].as_u64().unwrap(), bytes)
    };
    let mut e = Editor::default();
    let s = particles(&mut e);
    assert!(version(&e).0 < feature, "off: an older file");
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:dragBySize value:on"),
    );
    let (v, bytes) = version(&e);
    assert!(v >= feature, "{v}");
    let back = persistence::decode(&bytes).unwrap();
    assert!(back.item(s).unwrap().particles().unwrap().drag_by_size);
}
