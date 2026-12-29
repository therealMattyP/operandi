//! A Smoke Domain's Expansion (PHYS-Q53): burning gas swells. The
//! setting is one undo step and refused out of range, it reaches the
//! solver, and it saves as native version 201.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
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

/// A fire source box at y = 0.4 in a 1.2 × 1.2 × 1.2 m domain with 0.06 m
/// voxels; returns the domain.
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
    for set in ["voxelSize value:0.06", "size value:[1.2,1.2,1.2]"] {
        ok(
            e,
            &format!("operandi.physics.smoke.set item:{d} attr:{set}"),
        );
    }
    d
}

fn expansion(e: &Editor, d: u64) -> f64 {
    e.scene.item(d).unwrap().smoke_domain().unwrap().expansion
}

#[test]
fn expansion_is_one_undo_step_and_refused_out_of_range() {
    let mut e = Editor::default();
    let d = fire(&mut e);
    assert_eq!(expansion(&e, d), 0.0, "a new fire doesn't swell");
    ok(
        &mut e,
        &format!("operandi.physics.smoke.set item:{d} attr:expansion value:3"),
    );
    assert_eq!(expansion(&e, d), 3.0);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(expansion(&e, d), 0.0);
    for bad in ["-1", "51", "nan"] {
        err(
            &mut e,
            &format!("operandi.physics.smoke.set item:{d} attr:expansion value:{bad}"),
        );
    }
    assert_eq!(expansion(&e, d), 0.0);
}

/// The bytes of frame `to`'s VDB file, simulated with `expansion`.
fn frame_bytes(expansion: &str, to: i64) -> Vec<u8> {
    let mut e = Editor::default();
    let d = fire(&mut e);
    if expansion != "0" {
        let set = format!("operandi.physics.smoke.set item:{d} attr:expansion value:{expansion}");
        ok(&mut e, &set);
    }
    ok(&mut e, &format!("operandi.physics.simulate frame:{to}"));
    let t = e.scene.time.rate.tick_of(to);
    e.set_current_time(t, false).unwrap();
    let file = e.scene.smoke_files.get(d).expect("simulated").clone();
    let grids = volume_bricks::grid_names(&file).unwrap();
    assert!(grids.contains_key("flame"), "it burns: {grids:?}");
    std::fs::read(file).unwrap()
}

/// The setting reaches the solver: a swelling fire's smoke differs from a
/// calm one's, which comes out the same every time. (How it swells is
/// tested in the physics crate, `fire_expansion_tests.rs`.)
#[test]
fn a_swelling_fire_simulates_differently_and_zero_as_before() {
    let calm = frame_bytes("0", 6);
    assert_eq!(frame_bytes("0", 6), calm, "the same every time");
    assert_ne!(frame_bytes("4", 6), calm);
}

#[test]
fn expansion_saves_as_version_201_and_older_files_refuse_it() {
    let mut e = Editor::default();
    let d = fire(&mut e);
    // A share-of-fuel burn needs 201 too (physics_fire_burn.rs).
    ok(
        &mut e,
        &format!("operandi.physics.smoke.set item:{d} attr:burnMode value:fixed"),
    );
    let plain: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(plain["version"].as_u64().unwrap() < 201);
    ok(
        &mut e,
        &format!("operandi.physics.smoke.set item:{d} attr:expansion value:2.5"),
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
