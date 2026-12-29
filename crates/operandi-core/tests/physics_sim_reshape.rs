//! Reshape Each Frame, core side: the setting's command, query and undo,
//! a body that grows where it touches the floor, a body whose stack has
//! nothing to do keeping its shape, and save and reopen as version 170.
//! Names and defaults are Operandi's own provisional ones (PHYS-Q33).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
use operandi_core::meshop_selection::{SelKind, SelOp};
use operandi_core::*;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

fn version(e: &Editor) -> (u64, Value, Vec<u8>) {
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    (doc["version"].as_u64().unwrap(), doc, bytes)
}

/// A floor, and a 40 cm box resting on it with Reshape Each Frame on.
/// With `extrude`, its stack extrudes the polygons in `hit` that far
/// down every frame. Gives the box.
fn growing_box(e: &mut Editor, extrude: Option<f64>) -> u64 {
    let floor = add_box(e, "Floor", dvec3(0.0, -0.1, 0.0), dvec3(4.0, 0.2, 4.0));
    ok(e, &format!("operandi.physics.makeCollider item:{floor}"));
    let id = add_box(e, "Box", dvec3(0.0, 0.2, 0.0), DVec3::splat(0.4));
    ok(e, &format!("operandi.physics.makeDynamic item:{id}"));
    ok(
        e,
        &format!("operandi.physics.set item:{id} attr:reshape value:on"),
    );
    if let Some(down) = extrude {
        e.scene.select_item(Some(id));
        e.dispatch(Command::MeshOpCreate("poly.extrude.item".into()))
            .unwrap();
        let stack = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap();
        let op = OpRef {
            item: id,
            op: stack.ops.last().unwrap().id,
        };
        let values = serde_json::json!({ "shiftY": -down });
        let values = values.as_object().unwrap().clone();
        e.dispatch(Command::MeshOpSet { op, values }).unwrap();
        let row = SelOp::new(SelKind::VertexMapValue {
            map: "hit".into(),
            min: 0.5,
            max: 1.0,
        });
        e.dispatch(Command::MeshOpSelOp {
            op,
            edit: SelOpEdit::Add(row),
        })
        .unwrap();
    }
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    ok(
        e,
        &format!("operandi.physics.solver.set item:{solver} attr:end value:30"),
    );
    id
}

/// Item `id` as shown at `frame`, simulating to it: its world-space
/// points and its polygon count.
fn shown_at(e: &mut Editor, id: u64, frame: i64) -> (Vec<DVec3>, usize) {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let scene = e.evaluated(Purpose::Final);
    let world = scene.world_matrix(id).unwrap();
    let mesh = &scene.item(id).unwrap().mesh;
    let points = (mesh.vertices.iter())
        .map(|p| world.transform_point3(*p))
        .collect();
    (points, mesh.faces.len())
}

#[test]
fn reshape_is_a_setting_with_undo() {
    let mut e = Editor::default();
    let id = add_box(&mut e, "Box", DVec3::ZERO, DVec3::ONE);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{id}"));
    let body = |e: &Editor| e.scene.item(id).unwrap().physics_body().unwrap().reshape;
    assert!(!body(&e));
    ok(
        &mut e,
        &format!("operandi.physics.set item:{id} attr:reshape value:on"),
    );
    assert!(body(&e));
    e.dispatch(Command::Undo).unwrap();
    assert!(!body(&e));
}

#[test]
fn a_box_grows_down_where_it_touches_the_floor_and_rises() {
    let mut e = Editor::default();
    let id = growing_box(&mut e, Some(0.01));
    let (start, faces) = shown_at(&mut e, id, 1);
    let (end, grown) = shown_at(&mut e, id, 30);
    let top = |p: &[DVec3]| p.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    let low = |p: &[DVec3]| p.iter().map(|p| p.y).fold(f64::MAX, f64::min);
    // About a centimetre a frame, under the box, lifts it.
    assert!(grown > faces, "{grown} polygons, {faces} at the start");
    assert!(
        top(&end) - top(&start) > 0.1,
        "its top rose from {} to {}",
        top(&start),
        top(&end)
    );
    assert!(low(&end) > -0.02, "it sank to {}", low(&end));
}

#[test]
fn a_body_whose_stack_does_nothing_keeps_its_shape() {
    let mut e = Editor::default();
    let id = growing_box(&mut e, None);
    let before = e.scene.item(id).unwrap().mesh.vertices.clone();
    shown_at(&mut e, id, 30);
    // The shown mesh, in the item's own space, is the one it started as.
    let shown = e.evaluated(Purpose::Final);
    let after = &shown.item(id).unwrap().mesh;
    assert_eq!(after.faces.len(), 6);
    assert_eq!(after.vertices.len(), before.len());
    for (a, b) in before.iter().zip(&after.vertices) {
        assert!(a.distance(*b) < 1e-5, "{a:?} became {b:?}");
    }
}

#[test]
fn reshape_saves_as_version_170_and_older_files_refuse_it() {
    let mut e = Editor::default();
    let id = add_box(&mut e, "Box", DVec3::ZERO, DVec3::ONE);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{id}"));
    assert!(version(&e).0 < 170);
    ok(
        &mut e,
        &format!("operandi.physics.set item:{id} attr:reshape value:on"),
    );
    let (v, mut doc, bytes) = version(&e);
    assert_eq!(v, 170);
    let back = persistence::decode(&bytes).unwrap();
    assert!(back.item(id).unwrap().physics_body().unwrap().reshape);
    doc["version"] = 169.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("170"));
}
