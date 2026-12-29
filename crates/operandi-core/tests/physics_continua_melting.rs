//! Melting (physics_continua_melting.rs, PHYS-Q63): a body that flows
//! while it is hot and keeps its shape while it is cold. A general
//! setting a user sets on any material solid; the start temperature is
//! the `temperature` simulation value.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::physics_continua::{ContinuumMelting, ContinuumSettings};
use operandi_core::scene_features::version_of;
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

fn set(e: &mut Editor, attr: &str) {
    ok(e, &format!("operandi.physics.continuum.set attr:{attr}"));
}

fn settings(e: &Editor, id: u64) -> ContinuumSettings {
    e.scene.item(id).unwrap().continuum().unwrap().clone()
}

/// A 0.4 m cube resting on the floor of its domain, made `kind`.
fn body(kind: &str) -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0., 0.2, 0.);
    let id = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{id} type:{kind}"),
    );
    set(&mut e, "domain value:[-0.8,0,-0.8,0.8,0.8,0.8]");
    set(&mut e, "resolution value:0.05");
    (e, id)
}

/// The highest point and the widest x of item `id` at `frame`.
fn top_and_width(e: &mut Editor, id: u64, frame: i64) -> (f64, f64) {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let scene = e.evaluated(Purpose::Final);
    let world = scene.world_matrix(id).unwrap();
    let points: Vec<DVec3> = (scene.item(id).unwrap().mesh.vertices.iter())
        .map(|p| world.transform_point3(*p))
        .collect();
    assert!(!points.is_empty(), "nothing simulated");
    let top = points.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    let width = points.iter().map(|p| p.x.abs()).fold(0.0, f64::max);
    (top, width)
}

fn version(e: &Editor) -> u64 {
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"].as_u64().unwrap()
}

/// Encodes, checks the file's version is `feature`'s, that it reopens the
/// same, and that a file claiming one version less is refused.
fn saves_as(e: &Editor, id: u64, feature: &str) {
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(id).unwrap().continuum(),
        e.scene.item(id).unwrap().continuum()
    );
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    let wanted = u64::from(version_of(feature).expect("a scene-features file"));
    assert!(doc["version"].as_u64().unwrap() >= wanted, "{feature}");
    doc["version"] = (wanted - 1).into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(
        persistence::decode(&older)
            .unwrap_err()
            .contains(&wanted.to_string()),
        "{feature}"
    );
}

#[test]
fn melting_turns_on_edits_undoes_and_saves() {
    let (mut e, id) = body("jelly");
    let before = version(&e);
    assert_eq!(settings(&e, id).melting, None);
    set(&mut e, "melts value:on");
    assert_eq!(settings(&e, id).melting, Some(ContinuumMelting::default()));
    set(&mut e, "meltingPoint value:150");
    set(&mut e, "softening value:10");
    set(&mut e, "meltViscosity value:0.5");
    set(&mut e, "heatExchange value:3");
    set(&mut e, "conduction value:0");
    let m = settings(&e, id).melting.unwrap();
    assert_eq!(
        (
            m.melting_point,
            m.softening,
            m.viscosity,
            m.heat_exchange,
            m.conduction
        ),
        (150.0, 10.0, 0.5, 3.0, 0.0)
    );
    saves_as(&e, id, "material_melting");
    // Off takes the settings away (undo brings them back); on again
    // starts from the defaults. Each edit is one undo.
    set(&mut e, "melts value:off");
    assert_eq!(settings(&e, id).melting, None);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(settings(&e, id).melting, Some(m));
    set(&mut e, "melts value:off");
    set(&mut e, "melts value:on");
    assert_eq!(settings(&e, id).melting, Some(ContinuumMelting::default()));
    for _ in 0..8 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(settings(&e, id).melting, None);
    assert_eq!(version(&e), before, "no melting, no newer file");
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(settings(&e, id).melting, Some(ContinuumMelting::default()));
}

#[test]
fn out_of_range_melting_is_refused() {
    let (mut e, id) = body("jelly");
    set(&mut e, "melts value:on");
    let before = settings(&e, id);
    for attr in [
        "meltingPoint value:-1",
        "softening value:1e9",
        "meltViscosity value:-0.1",
        "heatExchange value:1e6",
        "conduction value:nan",
    ] {
        let message = err(
            &mut e,
            &format!("operandi.physics.continuum.set attr:{attr}"),
        );
        assert!(!message.is_empty(), "{attr}");
    }
    assert_eq!(settings(&e, id), before);
}

/// Two jelly cubes, one at its start temperature `kelvin`, holding it
/// (no heat exchange or conduction), simulated to `frame`.
fn warm_cube(kelvin: f64, frame: i64) -> (f64, f64) {
    let (mut e, id) = body("jelly");
    set(&mut e, "melts value:on");
    set(&mut e, "meltingPoint value:100");
    set(&mut e, "softening value:20");
    set(&mut e, "meltViscosity value:0.05");
    set(&mut e, "heatExchange value:0");
    set(&mut e, "conduction value:0");
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set attr:value name:temperature value:{kelvin}"),
    );
    top_and_width(&mut e, id, frame)
}

#[test]
fn a_hot_body_flows_and_a_cold_one_keeps_its_shape() {
    let (cold_top, cold_width) = warm_cube(0.0, 24);
    let (hot_top, hot_width) = warm_cube(300.0, 24);
    assert!(cold_top > 0.3, "cold top {cold_top}");
    assert!(hot_top < 0.6 * cold_top, "hot {hot_top} cold {cold_top}");
    assert!(
        hot_width > cold_width + 0.1,
        "hot {hot_width} cold {cold_width}"
    );
}

#[test]
fn melting_where_the_solver_cant_is_left_out_and_kept() {
    // A liquid, and a Position Based solid, simulate as before; the
    // setting stays for when the body can melt again.
    for (kind, method) in [("slurry", None), ("jelly", Some("positionBased"))] {
        let (mut e, id) = body(kind);
        if let Some(m) = method {
            set(&mut e, &format!("method value:{m}"));
        }
        set(&mut e, "melts value:on");
        let _ = top_and_width(&mut e, id, 6);
        let solver = e.scene.solver_of_continuum(e.scene.item(id).unwrap());
        let problems = e.physics_problems(solver.unwrap());
        assert!(problems.is_empty(), "{kind}: {problems:?}");
        assert!(settings(&e, id).melting.is_some(), "{kind}");
    }
}

#[test]
fn query_lists_melting() {
    let (mut e, _) = body("jelly");
    set(&mut e, "melts value:on");
    let answer = command_line::run_line(&mut e, "operandi.physics.query")
        .expect("headless")
        .expect("answers")
        .expect("json");
    let doc: Value = serde_json::from_str(&answer).unwrap();
    let row = &doc["continua"][0];
    assert_eq!(row["type"], "jelly");
    assert_eq!(row["melting"]["meltingPoint"], 300.0);
}

/// A wax block resting on its domain's floor with a fire source inside
/// it, built only from menu commands; and the same block without the
/// fire. Returns the block's top after `frame`.
fn wax_over_fire(with_fire: bool, frame: i64) -> f64 {
    let (mut e, wax) = body("jelly");
    set(&mut e, "melts value:on");
    set(&mut e, "meltingPoint value:15");
    set(&mut e, "softening value:20");
    set(&mut e, "meltViscosity value:0.05");
    set(&mut e, "heatExchange value:10");
    if with_fire {
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active_mut().unwrap();
        // The fire fills the block, so its hot air reaches every part.
        item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.5))
            .unwrap()
            .into();
        item.transform.translation = dvec3(0., 0.2, 0.);
        let source = item.id;
        ok(
            &mut e,
            &format!("operandi.physics.smoke.source item:{source} type:fire"),
        );
        let d = e.scene.smoke_domains().next().unwrap().id;
        // 0.09 m voxels: no other fire test's setup, so no shared folder of
        // shown frames.
        for attr in ["voxelSize value:0.09", "size value:[1.8,1.8,1.8]"] {
            ok(
                &mut e,
                &format!("operandi.physics.smoke.set item:{d} attr:{attr}"),
            );
        }
    }
    top_and_width(&mut e, wax, frame).0
}

#[test]
fn a_fire_melts_a_wax_block_and_without_it_the_block_stands() {
    let cold = wax_over_fire(false, 36);
    let hot = wax_over_fire(true, 36);
    assert!(cold > 0.3, "without fire {cold}");
    // The smoke's hot air is uneven at this coarse voxel size: the block
    // sags by a few centimetres rather than running out flat.
    assert!(hot < cold - 0.02, "with fire {hot}, without {cold}");
}

/// A jelly block that melts at 60 K, resting on a Collider plate at
/// `kelvin`: returns its top after `frame`, and the editor with the plate.
fn block_on_plate(kelvin: f64, frame: i64) -> (f64, Editor, u64) {
    let (mut e, block) = body("jelly");
    // The domain reaches below the plate, so the block rests on the plate.
    set(&mut e, "domain value:[-0.8,-0.3,-0.8,0.8,0.8,0.8]");
    set(&mut e, "melts value:on");
    set(&mut e, "meltingPoint value:60");
    set(&mut e, "softening value:20");
    set(&mut e, "meltViscosity value:0.05");
    set(&mut e, "heatExchange value:10");
    set(&mut e, "conduction value:20");
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    // Thick enough (three grid cells) that the material can't pass it.
    item.mesh = cube_geometry(DVec3::ZERO, dvec3(1.2, 0.3, 1.2))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0., -0.15, 0.);
    let plate = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{plate}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{plate} attr:temperature value:{kelvin}"),
    );
    let top = top_and_width(&mut e, block, frame).0;
    (top, e, plate)
}

#[test]
fn a_hot_plate_melts_what_rests_on_it_and_saves() {
    let (cold, _, _) = block_on_plate(0.0, 48);
    let (hot, e, plate) = block_on_plate(400.0, 48);
    assert!(cold > 0.3, "on a plate at the air's temperature {cold}");
    assert!(
        hot < cold - 0.05,
        "on a hot plate {hot}, on a cold one {cold}"
    );
    let body = |s: &Scene| s.item(plate).unwrap().physics_body().unwrap().temperature;
    assert_eq!(body(&e.scene), 400.0);
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(body(&persistence::decode(&bytes).unwrap()), 400.0);
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    let wanted = u64::from(version_of("body_temperature").expect("a scene-features file"));
    assert!(doc["version"].as_u64().unwrap() >= wanted);
    doc["version"] = (wanted - 1).into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).is_err());
    let mut e = e;
    let refused = err(
        &mut e,
        &format!("operandi.physics.set item:{plate} attr:temperature value:1e6"),
    );
    assert!(refused.contains("between"), "{refused}");
}
