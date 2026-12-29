//! Cloth, core side (physics stage 6): making meshes cloth, pinning
//! points, the simulated shape in the shown scene, pins following the
//! item's animation, Freeze Simulation, save and reopen, and the cache
//! file. Names and defaults are Operandi's own provisional ones
//! (PHYS-Q15).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::physics_cloth::{PIN_MAP, pinned_points};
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

#[test]
fn make_and_pin_are_one_undo_step_each() {
    let mut e = Editor::default();
    let sheet = add_sheet(&mut e, DVec3::ZERO, false);
    ok(&mut e, &format!("operandi.physics.cloth.make item:{sheet}"));
    assert!(e.scene.item(sheet).unwrap().is_cloth());
    assert_eq!(
        e.scene.dynamics_solvers().count(),
        1,
        "a solver came with it"
    );
    assert!(
        err(&mut e, &format!("operandi.physics.cloth.make item:{sheet}")).contains("Select"),
        "already cloth"
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.pin item:{sheet} points:[0,8]"),
    );
    assert_eq!(
        pinned_points(&e.scene.item(sheet).unwrap().mesh),
        vec![0, 8]
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.pin item:{sheet} points:[0] pinned:false"),
    );
    assert_eq!(pinned_points(&e.scene.item(sheet).unwrap().mesh), vec![8]);
    let q = answer(&mut e, "operandi.physics.query");
    assert_eq!(q["cloths"][0]["item"], sheet);
    assert_eq!(q["cloths"][0]["pinned"], serde_json::json!([8]));
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert!(
        !e.scene
            .item(sheet)
            .unwrap()
            .mesh
            .attributes
            .typed_maps
            .contains_key(PIN_MAP)
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(!e.scene.item(sheet).unwrap().is_cloth());
    assert_eq!(e.scene.dynamics_solvers().count(), 0);
}

#[test]
fn settings_are_checked() {
    let mut e = Editor::default();
    let sheet = add_sheet(&mut e, DVec3::ZERO, false);
    ok(&mut e, &format!("operandi.physics.cloth.make item:{sheet}"));
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{sheet} attr:pressure value:1.5"),
    );
    assert_eq!(e.scene.item(sheet).unwrap().cloth().unwrap().pressure, 1.5);
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.cloth.set item:{sheet} attr:mass value:0")
        )
        .contains("Mass")
    );
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.cloth.set item:{sheet} attr:substeps value:0")
        )
        .contains("Substeps")
    );
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.cloth.set item:{sheet} attr:fluffiness value:1")
        )
        .contains("Unknown")
    );
    // An empty mesh can't be cloth.
    e.dispatch(Command::NewMesh).unwrap();
    let empty = e.scene.active_mut().unwrap().id;
    assert!(err(&mut e, &format!("operandi.physics.cloth.make item:{empty}")).contains("polygons"));
    ok(
        &mut e,
        &format!("operandi.physics.cloth.remove item:{sheet}"),
    );
    assert!(!e.scene.item(sheet).unwrap().is_cloth());
}

#[test]
fn a_curtain_hangs_from_its_pinned_row() {
    let mut e = Editor::default();
    let sheet = curtain(&mut e);
    let rest = e.scene.item(sheet).unwrap().mesh.vertices.clone();
    ok(&mut e, "operandi.physics.simulate frame:24");
    let start = e.scene.time.rate.frame_at(e.scene.time.start);
    go_to(&mut e, start);
    assert_eq!(shown(&e, sheet), rest, "the start frame is the mesh itself");
    go_to(&mut e, 24);
    let now = shown(&e, sheet);
    for i in 0..N as usize {
        assert!((now[i] - rest[i]).length() < 1e-4, "pinned point {i} moved");
    }
    // The curtain swings down and back under its pins: the bottom row
    // stays below the top, and nothing is far longer than it was.
    let bottom = (N * N - 1) as usize;
    assert!(now[bottom].y < rest[0].y - 0.8, "{:?}", now[bottom]);
    // The document keeps its own points.
    assert_eq!(e.scene.item(sheet).unwrap().mesh.vertices, rest);
}

#[test]
fn a_sheet_drapes_over_a_collider() {
    let mut e = Editor::default();
    let block = add_box(&mut e, dvec3(0., 0.25, 0.), dvec3(0.5, 0.5, 0.5));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{block}"),
    );
    let sheet = add_sheet(&mut e, dvec3(0., 0.8, 0.), false);
    ok(&mut e, &format!("operandi.physics.cloth.make item:{sheet}"));
    ok(&mut e, "operandi.physics.simulate frame:36");
    go_to(&mut e, 36);
    let world = e.scene.world_matrix(sheet).unwrap();
    let points: Vec<DVec3> = shown(&e, sheet)
        .iter()
        .map(|p| world.transform_point3(*p))
        .collect();
    let middle = points[(N * N / 2) as usize];
    assert!(middle.y > 0.5 && middle.y < 0.6, "on the box: {middle:?}");
    let lowest = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    assert!(lowest < 0.45, "its edges hang down: {lowest}");
}

#[test]
fn pinned_points_follow_the_items_animation() {
    let mut e = Editor::default();
    let sheet = curtain(&mut e);
    ok(
        &mut e,
        &format!("operandi.key.add channel:{sheet}:pos.X frame:1 value:0"),
    );
    ok(
        &mut e,
        &format!("operandi.key.add channel:{sheet}:pos.X frame:24 value:2"),
    );
    ok(&mut e, "operandi.physics.simulate frame:24");
    go_to(&mut e, 24);
    let world = e.scene.world_matrix(sheet).unwrap();
    let rest = e.scene.item(sheet).unwrap().mesh.vertices.clone();
    let now = shown(&e, sheet);
    for i in 0..N as usize {
        let a = world.transform_point3(now[i]);
        let b = world.transform_point3(rest[i]);
        assert!((a - b).length() < 1e-3, "pin {i}: {a:?} vs {b:?}");
    }
    // While the item speeds up, the free bottom trails behind its pins.
    go_to(&mut e, 8);
    let bottom = (N * N - 1) as usize;
    let early = shown(&e, sheet);
    assert!(
        early[bottom].x < rest[bottom].x - 0.001,
        "{:?}",
        early[bottom]
    );
}

#[test]
fn freeze_writes_the_simulated_shape_and_ends_the_cloth() {
    let mut e = Editor::default();
    let sheet = curtain(&mut e);
    let rest = e.scene.item(sheet).unwrap().mesh.vertices.clone();
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.cloth.freeze item:{sheet}")
        )
        .contains("Simulate")
    );
    ok(&mut e, "operandi.physics.simulate frame:12");
    go_to(&mut e, 12);
    let simulated = shown(&e, sheet);
    ok(
        &mut e,
        &format!("operandi.physics.cloth.freeze item:{sheet}"),
    );
    let item = e.scene.item(sheet).unwrap();
    assert!(!item.is_cloth());
    assert_eq!(item.mesh.vertices, simulated);
    assert_eq!(shown(&e, sheet), simulated);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(sheet).unwrap().is_cloth());
    assert_eq!(e.scene.item(sheet).unwrap().mesh.vertices, rest);
}

/// Freeze depends on the scene and the frame, not on a loaded cache: the
/// same scene reopened without its cache freezes to the same shape
/// (review of #862).
#[test]
fn freeze_without_a_cache_simulates_to_the_same_shape() {
    let mut e = Editor::default();
    let sheet = curtain(&mut e);
    ok(&mut e, "operandi.physics.simulate frame:12");
    go_to(&mut e, 12);
    let simulated = shown(&e, sheet);
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut fresh = Editor {
        scene: persistence::decode(&bytes).unwrap(),
        ..Editor::default()
    };
    go_to(&mut fresh, 12);
    ok(
        &mut fresh,
        &format!("operandi.physics.cloth.freeze item:{sheet}"),
    );
    let frozen = &fresh.scene.item(sheet).unwrap().mesh.vertices;
    for (a, b) in frozen.iter().zip(&simulated) {
        assert!(a.distance(*b) < 1e-9, "{a} not {b}");
    }
}

#[test]
fn cloth_saves_reopens_and_keeps_its_cache() {
    let mut e = Editor::default();
    let sheet = curtain(&mut e);
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{sheet} attr:tethers value:on"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    // A new cloth pushes bodies (version 195).
    assert_eq!(doc["version"], 195);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(sheet).unwrap().cloth(),
        e.scene.item(sheet).unwrap().cloth()
    );
    assert_eq!(
        pinned_points(&back.item(sheet).unwrap().mesh),
        (0..N).collect::<Vec<u32>>()
    );

    let dir = std::env::temp_dir().join(format!("operandi-cloth-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("curtain.opscene");
    persistence::save(&path, &e.scene).unwrap();
    ok(&mut e, "operandi.physics.simulate frame:20");
    go_to(&mut e, 20);
    let simulated = shown(&e, sheet);
    e.physics_save_cache(&path).unwrap();
    let mut opened = Editor {
        scene: persistence::load(&path).unwrap(),
        ..Editor::default()
    };
    opened.physics_load_cache(&path);
    go_to(&mut opened, 20);
    assert_eq!(shown(&opened, sheet), simulated);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Method VBD with its passes: set by command, shown by the query, checked,
/// and a VBD sheet still drapes over a collider.
#[test]
fn a_vbd_sheet_drapes_over_a_collider() {
    let mut e = Editor::default();
    let block = add_box(&mut e, dvec3(0., 0.25, 0.), dvec3(0.5, 0.5, 0.5));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{block}"),
    );
    let sheet = add_sheet(&mut e, dvec3(0., 0.8, 0.), false);
    ok(&mut e, &format!("operandi.physics.cloth.make item:{sheet}"));
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{sheet} attr:method value:vbd"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{sheet} attr:passes value:6"),
    );
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.cloth.set item:{sheet} attr:passes value:0")
        )
        .contains("Passes")
    );
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.cloth.set item:{sheet} attr:method value:fem")
        )
        .contains("vbd")
    );
    let q = answer(&mut e, "operandi.physics.query");
    assert_eq!(q["cloths"][0]["method"], "vbd");
    // Saved as version 195 (it pushes bodies, and VBD needs 153); an
    // older file holding VBD is refused.
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 195);
    assert_eq!(
        persistence::decode(&bytes)
            .unwrap()
            .item(sheet)
            .unwrap()
            .cloth(),
        e.scene.item(sheet).unwrap().cloth()
    );
    doc["version"] = 125.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("153"));
    assert_eq!(q["cloths"][0]["passes"], 6);
    ok(&mut e, "operandi.physics.simulate frame:36");
    for f in [12, 24, 36] {
        go_to(&mut e, f);
        let world = e.scene.world_matrix(sheet).unwrap();
        let points: Vec<DVec3> = shown(&e, sheet)
            .iter()
            .map(|p| world.transform_point3(*p))
            .collect();
        let middle = points[(N * N / 2) as usize];
        assert!(
            middle.y > 0.5 && middle.y < 0.6 && middle.x.abs() < 0.05,
            "frame {f}: on the box {middle:?}"
        );
    }
    // Undo goes back to XPBD.
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    let c = e.scene.item(sheet).unwrap().cloth().unwrap().clone();
    assert_eq!(c.method, operandi_core::physics_cloth::ClothMethod::Xpbd);
}

/// Push Bodies: on for a new cloth, set by command and channel, shown by
/// the query, undone, saved as version 195 (left out of the file while
/// on), and off for a cloth from an older file, which left the bodies
/// alone when it was saved.
#[test]
fn push_bodies_is_on_for_a_new_cloth_and_off_in_an_older_file() {
    let mut e = Editor::default();
    let sheet = curtain(&mut e);
    let pushes = |e: &Editor| e.scene.item(sheet).unwrap().cloth().unwrap().push_bodies;
    assert!(pushes(&e));
    let q = answer(&mut e, "operandi.physics.query");
    assert_eq!(q["cloths"][0]["pushBodies"], true);
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 195);
    assert!(
        persistence::decode(&bytes)
            .unwrap()
            .item(sheet)
            .unwrap()
            .cloth()
            .unwrap()
            .push_bodies
    );
    doc["version"] = 194.into();
    let older = serde_json::to_vec(&doc).unwrap();
    let back = persistence::decode(&older).unwrap();
    assert!(!back.item(sheet).unwrap().cloth().unwrap().push_bodies);

    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{sheet} attr:pushBodies value:off"),
    );
    assert!(!pushes(&e));
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(
        doc["version"].as_u64().unwrap() < 195,
        "off needs no newer file"
    );
    let back = persistence::decode(&bytes).unwrap();
    assert!(!back.item(sheet).unwrap().cloth().unwrap().push_bodies);
    e.dispatch(Command::Undo).unwrap();
    assert!(pushes(&e));
}
