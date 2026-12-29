//! A Particles item's Display Size, core side: the command and its undo,
//! the range, the simulation's cache staying valid when only the drawing
//! changes, and save and reopen as version 171. The name and default are
//! Operandi's own provisional ones (PHYS-Q34).
#![cfg(feature = "physics")]
use operandi_core::*;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn display_size(e: &Editor, s: u64) -> f64 {
    e.scene.item(s).unwrap().particles().unwrap().display_size
}

fn version(e: &Editor) -> (u64, Value, Vec<u8>) {
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    (doc["version"].as_u64().unwrap(), doc, bytes)
}

#[test]
fn display_size_is_one_undo_step_and_keeps_the_cache() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.particles.add position:[0,1,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    assert_eq!(display_size(&e, s), 1.0);
    ok(&mut e, "operandi.physics.simulate frame:5");
    e.physics_sync();
    assert!(e.physics_ready_at(5));
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:displaySize value:3"),
    );
    assert_eq!(display_size(&e, s), 3.0);
    e.physics_sync();
    assert!(e.physics_ready_at(5), "only the drawing changed");
    let refused = command_line::run_line(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:displaySize value:0"),
    )
    .expect("headless")
    .expect_err("out of range");
    assert!(refused.contains("Display Size"), "{refused}");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(display_size(&e, s), 1.0);
}

#[test]
fn display_size_saves_as_version_171_and_older_files_refuse_it() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.particles.add position:[0,1,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    assert!(version(&e).0 < 171);
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:displaySize value:0.5"),
    );
    let (v, mut doc, bytes) = version(&e);
    assert_eq!(v, 171);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.item(s).unwrap().particles().unwrap().display_size, 0.5);
    doc["version"] = 170.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("171"));
}
