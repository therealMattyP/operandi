//! A Smoke Domain's Burn Mode (PHYS-Q55): new fires burn a share of their
//! fuel a second, files from before burn a fixed amount. The setting is
//! one undo step, a channel and a command attr, it reaches the solver, and
//! a burning share saves as native version 201 (smoke alone doesn't need
//! it).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::physics_smoke::BurnMode;
use operandi_core::*;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

/// A `kind` (fire or smoke) source box at y = 0.4 in a 1.2 m domain with
/// 0.07 m voxels (not physics_fire_expansion.rs's 0.06: the same setup in
/// a test running beside it would share its folder of shown frames);
/// returns the domain.
fn source(e: &mut Editor, kind: &str) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.2))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0., 0.4, 0.);
    let id = item.id;
    ok(
        e,
        &format!("operandi.physics.smoke.source item:{id} type:{kind}"),
    );
    let d = e.scene.smoke_domains().next().unwrap().id;
    for set in ["voxelSize value:0.07", "size value:[1.2,1.2,1.2]"] {
        ok(
            e,
            &format!("operandi.physics.smoke.set item:{d} attr:{set}"),
        );
    }
    d
}

fn mode(e: &Editor, d: u64) -> BurnMode {
    e.scene.item(d).unwrap().smoke_domain().unwrap().burn_mode
}

#[test]
fn a_new_fire_burns_a_share_and_the_mode_is_one_undo_step() {
    let mut e = Editor::default();
    let d = source(&mut e, "fire");
    assert_eq!(mode(&e, d), BurnMode::Proportional);
    ok(
        &mut e,
        &format!("operandi.physics.smoke.set item:{d} attr:burnMode value:fixed"),
    );
    assert_eq!(mode(&e, d), BurnMode::Fixed);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mode(&e, d), BurnMode::Proportional);
    let bad = format!("operandi.physics.smoke.set item:{d} attr:burnMode value:fast");
    let refused = command_line::run_line(&mut e, &bad).expect("headless");
    assert!(refused.unwrap_err().contains("fixed or proportional"));
    // The channel takes the same words (and its own labels).
    ok(
        &mut e,
        &format!("item.channel item:{d} name:smokeBurnMode value:fixed"),
    );
    assert_eq!(mode(&e, d), BurnMode::Fixed);
    ok(
        &mut e,
        &format!("item.channel item:{d} name:smokeBurnMode value:proportional"),
    );
    assert_eq!(mode(&e, d), BurnMode::Proportional);
}

/// Drops every `burnMode` key, as a file from before the setting has none.
fn forget_burn_mode(v: &mut Value) {
    match v {
        Value::Object(map) => {
            map.remove("burnMode");
            map.values_mut().for_each(forget_burn_mode);
        }
        Value::Array(list) => list.iter_mut().for_each(forget_burn_mode),
        _ => {}
    }
}

#[test]
fn a_share_saves_as_version_201_and_older_files_burn_fixed() {
    let mut e = Editor::default();
    let d = source(&mut e, "fire");
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 201);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(d).unwrap().smoke_domain().unwrap().burn_mode,
        BurnMode::Proportional
    );
    let mut older = doc.clone();
    older["version"] = 195.into();
    let refused = persistence::decode(&serde_json::to_vec(&older).unwrap()).unwrap_err();
    assert!(refused.contains("201"), "{refused}");
    // A file from before the setting: no key, a fixed burn.
    forget_burn_mode(&mut doc);
    doc["version"] = 189.into();
    let old = persistence::decode(&serde_json::to_vec(&doc).unwrap()).unwrap();
    assert_eq!(
        old.item(d).unwrap().smoke_domain().unwrap().burn_mode,
        BurnMode::Fixed
    );
    // ...which saves as it was: no key, no newer version.
    let again: Value = serde_json::from_slice(&persistence::encode(&old).unwrap()).unwrap();
    assert!(again["version"].as_u64().unwrap() < 201);
    assert!(!again.to_string().contains("burnMode"));
}

#[test]
fn smoke_without_fuel_needs_no_newer_version() {
    let mut e = Editor::default();
    let d = source(&mut e, "smoke");
    assert_eq!(mode(&e, d), BurnMode::Proportional);
    let doc: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(doc["version"].as_u64().unwrap() < 201, "nothing burns");
}

/// The bytes of frame `to`'s VDB file, simulated with `mode`.
fn frame_bytes(mode: &str, to: i64) -> Vec<u8> {
    let mut e = Editor::default();
    let d = source(&mut e, "fire");
    ok(
        &mut e,
        &format!("operandi.physics.smoke.set item:{d} attr:burnMode value:{mode}"),
    );
    ok(&mut e, &format!("operandi.physics.simulate frame:{to}"));
    let t = e.scene.time.rate.tick_of(to);
    e.set_current_time(t, false).unwrap();
    let file = e.scene.smoke_files.get(d).expect("simulated").clone();
    std::fs::read(file).unwrap()
}

/// The mode reaches the solver. (How each burns is tested in the physics
/// crate, `fire_burn_tests.rs`.)
#[test]
fn the_burn_mode_reaches_the_solver() {
    assert_ne!(frame_bytes("fixed", 6), frame_bytes("proportional", 6));
}
