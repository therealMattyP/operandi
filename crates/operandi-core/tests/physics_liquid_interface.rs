//! A liquid's Interface Tension and Separation between parts of
//! different density (PHYS-Q73): one undo step each, refused out of
//! range, and saved as the `liquid_interface` scene feature only when
//! set.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::*;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

/// A liquid cube; returns its id.
fn liquid(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0., 0.2, 0.);
    let id = item.id;
    ok(
        e,
        &format!("operandi.physics.continuum.make item:{id} type:liquid"),
    );
    id
}

fn interface(e: &Editor, id: u64) -> (f64, f64) {
    let c = e.scene.item(id).unwrap().continuum().unwrap();
    (c.interface_tension, c.separation)
}

#[test]
fn interface_tension_and_separation_are_one_undo_step_each_and_refused_out_of_range() {
    let mut e = Editor::default();
    let id = liquid(&mut e);
    assert_eq!(interface(&e, id), (0.0, 0.0), "none on a new liquid");
    for set in ["interfaceTension value:0.03", "separation value:0.1"] {
        ok(
            &mut e,
            &format!("operandi.physics.continuum.set item:{id} attr:{set}"),
        );
    }
    assert_eq!(interface(&e, id), (0.03, 0.1));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(interface(&e, id), (0.03, 0.0));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(interface(&e, id), (0.0, 0.0));
    for (bad, name) in [
        ("interfaceTension value:-1", "Interface Tension"),
        ("interfaceTension value:20", "Interface Tension"),
        ("separation value:-1", "Separation"),
        ("separation value:20", "Separation"),
    ] {
        let line = format!("operandi.physics.continuum.set item:{id} attr:{bad}");
        let msg = command_line::run_line(&mut e, &line)
            .expect("headless")
            .expect_err("should be refused");
        assert!(msg.contains(name), "{msg}");
    }
    assert_eq!(interface(&e, id), (0.0, 0.0));
}

#[test]
fn interface_settings_save_as_their_feature_and_older_files_refuse_them() {
    let feature = scene_features::version_of("liquid_interface").expect("listed");
    let mut e = Editor::default();
    let id = liquid(&mut e);
    let text = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(!text.contains("interfaceTension") && !text.contains("separation"));
    for set in ["interfaceTension value:0.03", "separation value:0.1"] {
        ok(
            &mut e,
            &format!("operandi.physics.continuum.set item:{id} attr:{set}"),
        );
        let bytes = persistence::encode(&e.scene).unwrap();
        let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(
            doc["version"].as_u64().unwrap() >= u64::from(feature),
            "{set}"
        );
        let back = persistence::decode(&bytes).unwrap();
        assert_eq!(
            back.item(id).unwrap().continuum(),
            e.scene.item(id).unwrap().continuum()
        );
        doc["version"] = (feature - 1).into();
        let older = serde_json::to_vec(&doc).unwrap();
        assert!(persistence::decode(&older).is_err(), "{set}");
        e.dispatch(Command::Undo).unwrap();
    }
}

#[test]
fn a_liquid_refuses_the_material_point_density_and_viscosity() {
    let mut e = Editor::default();
    let id = liquid(&mut e);
    for (attr, word) in [
        ("density", "liquidDensity"),
        ("viscosity", "liquidViscosity"),
    ] {
        let refused = command_line::run_line(
            &mut e,
            &format!("operandi.physics.continuum.set item:{id} attr:{attr} value:400"),
        )
        .expect("headless")
        .expect_err("refused on a liquid");
        assert!(refused.contains(word), "{refused}");
    }
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{id} attr:liquidDensity value:400"),
    );
}
