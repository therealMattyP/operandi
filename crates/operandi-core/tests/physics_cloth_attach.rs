//! Cloth points attached to rigid bodies, core side: the attach command
//! (weight maps, the query, undo), a curtain hanging from a collider and
//! riding a falling body, and saving as native version 197.
#![cfg(feature = "physics")]
#![allow(dead_code)]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::physics_cloth::{PIN_MAP, attach_map, pinned_points, weighted_points};
use operandi_core::*;
use serde_json::{Value, json};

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

fn answer(e: &mut Editor, text: &str) -> Value {
    let answer = command_line::run_line(e, text)
        .expect("headless")
        .expect("answers")
        .expect("some JSON");
    serde_json::from_str(&answer).unwrap()
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// Points (in the item's space) that the shown scene has for item `id`.
fn shown(e: &Editor, id: u64) -> Vec<DVec3> {
    e.evaluated(Purpose::Final)
        .item(id)
        .unwrap()
        .mesh
        .vertices
        .clone()
}

const N: u32 = 9;

/// A mesh item of `N` × `N` points, 1 m wide, centred on its origin at
/// `at`: flat in XZ, or (`vertical`) a curtain in XY whose first row is
/// at the top.
fn add_sheet(e: &mut Editor, at: DVec3, vertical: bool) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let mut vertices = Vec::new();
    for j in 0..N {
        for i in 0..N {
            let u = i as f64 / (N - 1) as f64 - 0.5;
            let v = j as f64 / (N - 1) as f64 - 0.5;
            vertices.push(if vertical {
                dvec3(u, -v, 0.)
            } else {
                dvec3(u, 0., v)
            });
        }
    }
    let mut faces = Vec::new();
    for j in 0..N - 1 {
        for i in 0..N - 1 {
            let a = j * N + i;
            faces.push(Face {
                vertices: vec![a, a + N, a + N + 1, a + 1],
                uv: None,
                material: "Default".into(),
                smooth: true,
                part: None,
                material_label: None,
            });
        }
    }
    let item = e.scene.active_mut().unwrap();
    item.name = "Sheet".into();
    item.mesh = Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
    .into();
    item.transform.translation = at;
    item.id
}

fn add_box(e: &mut Editor, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Box".into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// A curtain at y = 2 made cloth, pinned along its top row.
fn curtain(e: &mut Editor) -> u64 {
    let sheet = add_sheet(e, dvec3(0., 2., 0.), true);
    ok(e, &format!("operandi.physics.cloth.make item:{sheet}"));
    let top: Vec<String> = (0..N).map(|i| i.to_string()).collect();
    ok(
        e,
        &format!(
            "operandi.physics.cloth.pin item:{sheet} points:[{}]",
            top.join(",")
        ),
    );
    sheet
}

/// A curtain at y = 2 (its top row at 2.5) made cloth, and a 0.2 m box
/// over the middle of that row.
fn curtain_and_box(e: &mut Editor) -> (u64, u64) {
    let sheet = add_sheet(e, dvec3(0., 2., 0.), true);
    ok(e, &format!("operandi.physics.cloth.make item:{sheet}"));
    let block = add_box(e, dvec3(0., 2.6, 0.), dvec3(0.2, 0.2, 0.2));
    (sheet, block)
}

fn top_row() -> String {
    let top: Vec<String> = (0..N).map(|i| i.to_string()).collect();
    format!("[{}]", top.join(","))
}

#[test]
fn attach_writes_a_weight_map_and_undoes_in_one_step() {
    let mut e = Editor::default();
    let (sheet, block) = curtain_and_box(&mut e);
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.cloth.attach item:{sheet} body:{block} points:[0]")
        )
        .contains("rigid body"),
        "the box isn't a body yet"
    );
    ok(
        &mut e,
        &format!("operandi.physics.makeDynamic item:{block}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.pin item:{sheet} points:[0,1]"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.attach item:{sheet} body:{block} points:[0,4,8]"),
    );
    let item = e.scene.item(sheet).unwrap();
    let map = attach_map(block);
    assert_eq!(weighted_points(&item.mesh, &map), vec![0, 4, 8]);
    assert_eq!(
        pinned_points(&item.mesh),
        vec![1],
        "attached points aren't pinned"
    );
    let c = item.cloth().unwrap();
    assert_eq!(c.attachments.len(), 1);
    assert_eq!(c.attachments[0].body, block);
    let q = answer(&mut e, "operandi.physics.query");
    assert_eq!(
        q["cloths"][0]["attachments"],
        json!([{"body": block, "map": map, "points": [0, 4, 8]}])
    );
    ok(
        &mut e,
        &format!(
            "operandi.physics.cloth.attach item:{sheet} body:{block} points:[4] attached:false"
        ),
    );
    assert_eq!(
        weighted_points(&e.scene.item(sheet).unwrap().mesh, &map),
        vec![0, 8]
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.attach item:{sheet} body:{block} attached:false"),
    );
    let item = e.scene.item(sheet).unwrap();
    assert!(item.cloth().unwrap().attachments.is_empty());
    assert!(!item.mesh.attributes.typed_maps.contains_key(&map));
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        weighted_points(&e.scene.item(sheet).unwrap().mesh, &map),
        vec![0, 4, 8]
    );
    e.dispatch(Command::Undo).unwrap();
    let item = e.scene.item(sheet).unwrap();
    assert!(item.cloth().unwrap().attachments.is_empty());
    assert!(item.mesh.attributes.typed_maps.contains_key(PIN_MAP));
}

#[test]
fn a_point_hangs_on_one_body_only() {
    let mut e = Editor::default();
    let (sheet, block) = curtain_and_box(&mut e);
    let other = add_box(&mut e, dvec3(1., 2.6, 0.), dvec3(0.2, 0.2, 0.2));
    ok(
        &mut e,
        &format!("operandi.physics.makeDynamic item:{block}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.makeDynamic item:{other}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.attach item:{sheet} body:{block} points:[0,8]"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.attach item:{sheet} body:{other} points:[8]"),
    );
    let mesh = &e.scene.item(sheet).unwrap().mesh;
    assert_eq!(weighted_points(mesh, &attach_map(block)), vec![0]);
    assert_eq!(weighted_points(mesh, &attach_map(other)), vec![8]);
}

#[test]
fn a_curtain_attached_to_a_collider_hangs_like_a_pinned_one() {
    let mut e = Editor::default();
    let (sheet, block) = curtain_and_box(&mut e);
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{block}"),
    );
    ok(
        &mut e,
        &format!(
            "operandi.physics.cloth.attach item:{sheet} body:{block} points:{}",
            top_row()
        ),
    );
    let rest = e.scene.item(sheet).unwrap().mesh.vertices.clone();
    ok(&mut e, "operandi.physics.simulate frame:24");
    go_to(&mut e, 24);
    let now = shown(&e, sheet);
    for i in 0..N as usize {
        assert!(
            (now[i] - rest[i]).length() < 1e-4,
            "attached point {i} moved: {}",
            now[i]
        );
    }
    let bottom = (N * N - 1) as usize;
    assert!(now[bottom].y < rest[0].y - 0.8, "{:?}", now[bottom]);
}

#[test]
fn a_curtain_rides_a_falling_body() {
    let mut e = Editor::default();
    let (sheet, block) = curtain_and_box(&mut e);
    ok(
        &mut e,
        &format!("operandi.physics.makeDynamic item:{block}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.attach item:{sheet} body:{block} points:[4]"),
    );
    let start = e.scene.item(sheet).unwrap().mesh.vertices[4];
    let start_box = e.scene.item(block).unwrap().transform.translation;
    ok(&mut e, "operandi.physics.simulate frame:12");
    go_to(&mut e, 12);
    let box_now = e
        .scene
        .world_matrix(block)
        .unwrap()
        .transform_point3(DVec3::ZERO);
    assert!(box_now.y < start_box.y - 0.3, "the box falls: {box_now}");
    // The sheet sits at y = 2 in the world; its points are in item space.
    let point = shown(&e, sheet)[4] + dvec3(0., 2., 0.);
    let was = start + dvec3(0., 2., 0.);
    let offset = (point - box_now) - (was - start_box);
    assert!(
        offset.length() < 0.05,
        "the point stays on the box: {offset}"
    );
}

#[test]
fn attachments_save_as_version_197_and_reopen() {
    let mut e = Editor::default();
    let (sheet, block) = curtain_and_box(&mut e);
    ok(
        &mut e,
        &format!("operandi.physics.makeDynamic item:{block}"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 195, "no attachment: as before");
    ok(
        &mut e,
        &format!("operandi.physics.cloth.attach item:{sheet} body:{block} points:[0]"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 197);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(sheet).unwrap().cloth(),
        e.scene.item(sheet).unwrap().cloth()
    );
    assert_eq!(
        weighted_points(&back.item(sheet).unwrap().mesh, &attach_map(block)),
        vec![0]
    );
    // A file that claims an older version can't hold attachments.
    let mut old = doc.clone();
    old["version"] = json!(195);
    let e2 = persistence::decode(&serde_json::to_vec(&old).unwrap()).unwrap_err();
    assert!(e2.to_string().contains("197"), "{e2}");
}
