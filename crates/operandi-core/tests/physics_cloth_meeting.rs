//! A cloth's Meet Cloths (`physics_cloth.rs`): its own switch for meeting
//! other cloths, which used to come with Push Bodies. One undo step, saved
//! as its own scene file version only when it differs from Push Bodies
//! (`scene-features/own_cloth_meeting.feature`), and a cloth from an
//! older file meets other cloths only if it pushes bodies, as it did.
#![cfg(feature = "physics")]
use glam::DVec3;
use operandi_core::*;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

/// Two 0.2 m cloth boxes: the editor and the first (a lone cloth meets
/// nothing, so it needs no newer file whatever its switches say).
fn cloth_box() -> (Editor, u64) {
    let mut e = Editor::default();
    let id = add_cloth(&mut e);
    add_cloth(&mut e);
    (e, id)
}

fn add_cloth(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.2))
        .unwrap()
        .into();
    let id = item.id;
    ok(e, &format!("operandi.physics.cloth.make item:{id}"));
    id
}

fn meets(scene: &Scene, id: u64) -> (bool, bool) {
    let c = scene.item(id).unwrap().cloth().unwrap();
    (c.meet_cloths, c.push_bodies)
}

#[test]
fn a_new_cloth_meets_cloths_without_a_newer_file() {
    let version = scene_features::version_of("own_cloth_meeting").expect("a feature");
    let (e, id) = cloth_box();
    assert_eq!(meets(&e.scene, id), (true, true));
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(doc["version"].as_u64().unwrap() < u64::from(version));
    assert_eq!(
        meets(&persistence::decode(&bytes).unwrap(), id),
        (true, true)
    );
}

#[test]
fn meet_cloths_on_its_own_saves_as_its_version_and_undoes() {
    let version = scene_features::version_of("own_cloth_meeting").expect("a feature");
    let (mut e, id) = cloth_box();
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{id} attr:pushBodies value:off"),
    );
    assert_eq!(meets(&e.scene, id), (true, false));
    let mut alone = Editor::default();
    let lone = add_cloth(&mut alone);
    ok(
        &mut alone,
        &format!("operandi.physics.cloth.set item:{lone} attr:pushBodies value:off"),
    );
    let lone: Value = serde_json::from_slice(&persistence::encode(&alone.scene).unwrap()).unwrap();
    assert!(
        lone["version"].as_u64().unwrap() < u64::from(version),
        "a lone cloth"
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], version);
    assert_eq!(
        meets(&persistence::decode(&bytes).unwrap(), id),
        (true, false)
    );
    doc["version"] = (version - 1).into();
    // A file that says it is older is read as an older build wrote it:
    // the cloth meets other cloths as it pushes bodies.
    let older = persistence::decode(&serde_json::to_vec(&doc).unwrap()).unwrap();
    assert_eq!(meets(&older, id), (false, false));
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{id} attr:meetCloths value:off"),
    );
    assert_eq!(meets(&e.scene, id), (false, false));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(meets(&e.scene, id), (true, false), "one undo step");
}

#[test]
fn a_cloth_from_an_older_file_meets_cloths_as_it_pushes_bodies() {
    let version = scene_features::version_of("own_cloth_meeting").expect("a feature");
    for push in [true, false] {
        let (mut e, id) = cloth_box();
        let set = if push { "on" } else { "off" };
        ok(
            &mut e,
            &format!("operandi.physics.cloth.set item:{id} attr:pushBodies value:{set}"),
        );
        ok(
            &mut e,
            &format!("operandi.physics.cloth.set item:{id} attr:meetCloths value:{set}"),
        );
        let bytes = persistence::encode(&e.scene).unwrap();
        let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(doc["version"].as_u64().unwrap() < u64::from(version));
        // A build from before Meet Cloths had no such field.
        for item in doc["scene"]["items"].as_array_mut().unwrap() {
            strip(item);
        }
        let back = persistence::decode(&serde_json::to_vec(&doc).unwrap()).unwrap();
        assert_eq!(meets(&back, id), (push, push));
    }
}

/// Takes every `meetCloths` out of `v`.
fn strip(v: &mut Value) {
    match v {
        Value::Object(map) => {
            map.remove("meetCloths");
            map.values_mut().for_each(strip);
        }
        Value::Array(list) => list.iter_mut().for_each(strip),
        _ => {}
    }
}
