//! A Smoke Domain's Rich Limit (PHYS-Q56): fuel that thick has no air
//! left to burn with. The setting is one undo step, a channel and a
//! command attr, refused out of range, it reaches the solver, and it saves
//! as native version 201.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::physics_smoke::MAX_RICH_LIMIT;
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

/// A fire source box at y = 0.4 in a 1.2 m domain with 0.08 m voxels (not
/// the 0.06 and 0.07 of the other fire tests: the same setup in a test
/// running beside them would share their folder of shown frames); returns
/// the domain.
fn fire(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.2))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0., 0.4, 0.);
    let source = item.id;
    ok(
        e,
        &format!("operandi.physics.smoke.source item:{source} type:fire"),
    );
    let d = e.scene.smoke_domains().next().unwrap().id;
    for set in ["voxelSize value:0.08", "size value:[1.2,1.2,1.2]"] {
        ok(
            e,
            &format!("operandi.physics.smoke.set item:{d} attr:{set}"),
        );
    }
    d
}

fn limit(e: &Editor, d: u64) -> f64 {
    e.scene.item(d).unwrap().smoke_domain().unwrap().rich_limit
}

#[test]
fn rich_limit_is_one_undo_step_a_channel_and_refused_out_of_range() {
    let mut e = Editor::default();
    let d = fire(&mut e);
    assert_eq!(limit(&e, d), 0.0, "a new fire burns wherever it is hot");
    ok(
        &mut e,
        &format!("operandi.physics.smoke.set item:{d} attr:richLimit value:0.5"),
    );
    assert_eq!(limit(&e, d), 0.5);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(limit(&e, d), 0.0);
    let too_much = MAX_RICH_LIMIT * 2.0;
    for bad in ["-1".to_string(), too_much.to_string(), "nan".to_string()] {
        err(
            &mut e,
            &format!("operandi.physics.smoke.set item:{d} attr:richLimit value:{bad}"),
        );
    }
    assert_eq!(limit(&e, d), 0.0);
    ok(
        &mut e,
        &format!("item.channel item:{d} name:smokeRichLimit value:2"),
    );
    assert_eq!(limit(&e, d), 2.0);
}

/// The bytes of frame `to`'s VDB file, simulated with `rich_limit`.
fn frame_bytes(rich_limit: &str, to: i64) -> Vec<u8> {
    let mut e = Editor::default();
    let d = fire(&mut e);
    if rich_limit != "0" {
        let set = format!("operandi.physics.smoke.set item:{d} attr:richLimit value:{rich_limit}");
        ok(&mut e, &set);
    }
    ok(&mut e, &format!("operandi.physics.simulate frame:{to}"));
    let t = e.scene.time.rate.tick_of(to);
    e.set_current_time(t, false).unwrap();
    let file = e.scene.smoke_files.get(d).expect("simulated").clone();
    std::fs::read(file).unwrap()
}

/// The setting reaches the solver. (How a rich fire burns is tested in
/// the physics crate, `fire_air_tests.rs`.)
#[test]
fn a_rich_limit_reaches_the_solver() {
    assert_ne!(frame_bytes("0", 6), frame_bytes("0.1", 6));
}

#[test]
fn rich_limit_saves_as_version_201_and_older_files_refuse_it() {
    let mut e = Editor::default();
    let d = fire(&mut e);
    // A share-of-fuel burn needs 201 too (physics_fire_burn.rs).
    ok(
        &mut e,
        &format!("operandi.physics.smoke.set item:{d} attr:burnMode value:fixed"),
    );
    let plain: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(plain["version"].as_u64().unwrap() < 201);
    assert!(!plain.to_string().contains("richLimit"), "0 isn't written");
    ok(
        &mut e,
        &format!("operandi.physics.smoke.set item:{d} attr:richLimit value:1.5"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 201);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(d).unwrap().smoke_domain(),
        e.scene.item(d).unwrap().smoke_domain()
    );
    doc["version"] = 195.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("201"));
}
