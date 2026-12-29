//! A cloth's or soft body's Start Velocity (#2518): set like a rigid
//! body's, one undo step, saved with the scene; the free points start at
//! it, pinned points stay on their item.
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

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// The world-space middle of item `id`'s shown points.
fn shown_centre(e: &Editor, id: u64) -> DVec3 {
    let shown = e.evaluated(Purpose::Final);
    let item = shown.item(id).unwrap();
    let world = shown.world_matrix(id).unwrap();
    let points = &item.mesh.vertices;
    let sum: DVec3 = points.iter().map(|p| world.transform_point3(*p)).sum();
    sum / points.len() as f64
}

/// A 0.4 m soft box high above the ground, thrown at `velocity`.
fn thrown_soft_box(velocity: DVec3) -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Ball".into();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0., 20., 0.);
    let id = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.cloth.make item:{id} preset:softBody"),
    );
    let [x, y, z] = velocity.to_array();
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{id} attr:velocity value:[{x},{y},{z}]"),
    );
    (e, id)
}

fn start_frame(e: &Editor) -> i64 {
    e.scene.time.rate.frame_at(e.scene.time.start)
}

#[test]
fn a_thrown_soft_body_flies_off_at_its_start_velocity() {
    let (mut e, ball) = thrown_soft_box(dvec3(4., 0., 0.));
    let start = start_frame(&e);
    let frames = 12;
    ok(
        &mut e,
        &format!("operandi.physics.simulate frame:{}", start + frames),
    );
    go_to(&mut e, start + frames);
    let seconds = frames as f64 / e.scene.time.rate.as_f64();
    let moved = shown_centre(&e, ball).x;
    // 4 m/s for half a second, less what the air and damping take.
    assert!(
        moved > 0.7 * 4.0 * seconds && moved < 4.0 * seconds + 0.01,
        "{moved} m in {seconds} s"
    );

    let (mut still, ball) = thrown_soft_box(DVec3::ZERO);
    ok(
        &mut still,
        &format!("operandi.physics.simulate frame:{}", start + frames),
    );
    go_to(&mut still, start + frames);
    assert!(
        shown_centre(&still, ball).x.abs() < 1e-3,
        "dropped straight down"
    );
}

#[test]
fn pinned_points_keep_to_their_item() {
    let (mut e, ball) = thrown_soft_box(dvec3(0., 0., 3.));
    ok(
        &mut e,
        &format!("operandi.physics.cloth.pin item:{ball} points:[0]"),
    );
    let rest = e.scene.item(ball).unwrap().mesh.vertices[0];
    let start = start_frame(&e);
    ok(
        &mut e,
        &format!("operandi.physics.simulate frame:{}", start + 6),
    );
    go_to(&mut e, start + 6);
    let shown = e.evaluated(Purpose::Final);
    let pinned = shown.item(ball).unwrap().mesh.vertices[0];
    assert!((pinned - rest).length() < 1e-4, "{pinned} {rest}");
}

#[test]
fn start_velocity_is_one_undo_step_and_saves() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    let id = item.id;
    ok(&mut e, &format!("operandi.physics.cloth.make item:{id}"));
    let plain = persistence::encode(&e.scene).unwrap();
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{id} attr:velocity value:[1,2,3]"),
    );
    let cloth = |e: &Editor| e.scene.item(id).unwrap().cloth().unwrap().velocity;
    assert_eq!(cloth(&e), dvec3(1., 2., 3.));
    let query = command_line::run_line(&mut e, "operandi.physics.query")
        .unwrap()
        .unwrap()
        .unwrap();
    let query: Value = serde_json::from_str(&query).unwrap();
    assert_eq!(
        query["cloths"][0]["velocity"],
        serde_json::json!([1.0, 2.0, 3.0])
    );

    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    let feature = scene_features::version_of("cloth_start_velocity").unwrap();
    assert!(doc["version"].as_u64().unwrap() >= u64::from(feature));
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(id).unwrap().cloth().unwrap().velocity,
        dvec3(1., 2., 3.)
    );
    // Without one the file doesn't need this version.
    let doc: Value = serde_json::from_slice(&plain).unwrap();
    assert!(doc["version"].as_u64().unwrap() < u64::from(feature));

    e.dispatch(Command::Undo).unwrap();
    assert_eq!(cloth(&e), DVec3::ZERO);
}
