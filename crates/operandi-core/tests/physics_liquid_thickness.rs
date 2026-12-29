//! A liquid's own Viscosity and Density (PHYS-Q54): one undo step each,
//! refused out of range, read by the solver (thick liquid spreads less,
//! the same Viscosity over a heavier liquid spreads more), and saved as
//! native version 202 only when set.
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

fn err(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err("should be refused")
}

/// A 0.4 m liquid cube resting on y = 0 in a 1.6 m wide domain; returns
/// its id.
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
    for set in [
        "domain value:[-0.8,0,-0.8,0.8,0.8,0.8]",
        "resolution value:0.05",
    ] {
        ok(
            e,
            &format!("operandi.physics.continuum.set item:{id} attr:{set}"),
        );
    }
    id
}

fn thickness(e: &Editor, id: u64) -> (f64, f64) {
    let c = e.scene.item(id).unwrap().continuum().unwrap();
    (c.liquid_viscosity, c.liquid_density)
}

#[test]
fn viscosity_and_density_are_one_undo_step_each_and_refused_out_of_range() {
    let mut e = Editor::default();
    let id = liquid(&mut e);
    assert_eq!(thickness(&e, id), (0.0, 1000.0), "new liquid is water");
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{id} attr:liquidViscosity value:0.2"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{id} attr:liquidDensity value:1330"),
    );
    assert_eq!(thickness(&e, id), (0.2, 1330.0));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(thickness(&e, id), (0.2, 1000.0));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(thickness(&e, id), (0.0, 1000.0));
    for bad in [
        "liquidViscosity value:-1",
        "liquidViscosity value:20000",
        "liquidDensity value:0",
        "liquidDensity value:30000",
    ] {
        let msg = err(
            &mut e,
            &format!("operandi.physics.continuum.set item:{id} attr:{bad}"),
        );
        assert!(msg.contains("Liquid"), "{msg}");
    }
    assert_eq!(thickness(&e, id), (0.0, 1000.0));
}

/// How far out the liquid has spread at frame 12, metres from the centre.
fn spread(set: &[&str]) -> f64 {
    let mut e = Editor::default();
    let id = liquid(&mut e);
    for s in set {
        ok(
            &mut e,
            &format!("operandi.physics.continuum.set item:{id} attr:{s}"),
        );
    }
    ok(&mut e, "operandi.physics.simulate frame:12");
    let t = e.scene.time.rate.tick_of(12);
    e.set_current_time(t, false).unwrap();
    let scene = e.evaluated(Purpose::Final);
    let mesh = &scene.item(id).unwrap().mesh;
    assert!(mesh.vertices.len() > 100, "it simulated");
    mesh.vertices
        .iter()
        .map(|p| p.x.abs().max(p.z.abs()))
        .fold(0.0, f64::max)
}

#[test]
fn thick_liquid_spreads_less_and_heavy_liquid_more() {
    let water = spread(&[]);
    let thick = spread(&["liquidViscosity value:50"]);
    let heavy = spread(&["liquidViscosity value:50", "liquidDensity value:8000"]);
    println!("water {water}, thick {thick}, heavy {heavy}");
    assert!(thick < water - 0.05, "thick {thick} vs water {water}");
    assert!(heavy > thick + 0.03, "heavy {heavy} vs thick {thick}");
}

#[test]
fn thickness_saves_as_version_202_and_older_files_refuse_it() {
    let mut e = Editor::default();
    let id = liquid(&mut e);
    let plain: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(plain["version"].as_u64().unwrap() < 202);
    let text = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(!text.contains("liquidViscosity") && !text.contains("liquidDensity"));
    for set in ["liquidViscosity value:3", "liquidDensity value:1420"] {
        ok(
            &mut e,
            &format!("operandi.physics.continuum.set item:{id} attr:{set}"),
        );
        let bytes = persistence::encode(&e.scene).unwrap();
        let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(doc["version"], 202, "{set}");
        let back = persistence::decode(&bytes).unwrap();
        assert_eq!(
            back.item(id).unwrap().continuum(),
            e.scene.item(id).unwrap().continuum()
        );
        doc["version"] = 196.into();
        let older = serde_json::to_vec(&doc).unwrap();
        assert!(persistence::decode(&older).unwrap_err().contains("202"));
        // Each one alone needs the newer file.
        e.dispatch(Command::Undo).unwrap();
    }
}
