//! Effector items (MFP-05..08, DVM-01..04; meshop_effector.rs): a
//! Transform or Rotation Effector step is driven by a locator item of its
//! own, moved like any item; the mesh deforms by how far it has moved
//! from its rest pose.
use crate::mesh_stack_tools::{add, cube, effector_of, ok, with_base};
use glam::{DMat4, DQuat, DVec3};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::scene::Transform;
use operandi_core::*;
use serde_json::{Value, json};

const MOVE: &str = "deform.transform.item";
const TURN: &str = "deform.rotate.item";

pub(crate) fn run(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

/// Places item `id` by `t` through the ordinary item transform command.
pub(crate) fn place(e: &mut Editor, id: u64, t: Transform) {
    e.dispatch(Command::ItemTransform {
        item: id,
        transform: t,
    })
    .unwrap();
}
pub(crate) fn moved(x: DVec3) -> Transform {
    Transform {
        translation: x,
        ..Default::default()
    }
}

pub(crate) fn near(a: &Mesh, want: impl Fn(DVec3) -> DVec3) {
    for (p, was) in a.vertices.iter().zip(&cube().vertices) {
        assert!(
            p.distance(want(*was)) < 1e-9,
            "{was} -> {p}, want {}",
            want(*was)
        );
    }
}

/// MFP-05/07, DVM-13: adding a Transform Effector makes a locator named
/// after it beside the mesh, linked and selected, at rest (nothing moves);
/// one undo step takes both away.
#[test]
fn adding_an_effector_makes_its_item_at_rest_in_one_undo_step() {
    let (mut e, id) = with_base(cube());
    let items = e.scene.items.len();
    let undo = e.history.undo.len();
    let op = add(&mut e, id, MOVE, json!({}));
    let fx = effector_of(&e, op);
    let item = e.scene.item(fx).unwrap();
    assert_eq!(item.name, "Transform Effector");
    assert!(item.is_plain_locator() && item.is_effector());
    assert_eq!(item.parent, e.scene.item(id).unwrap().parent);
    assert_eq!(e.scene.items.len(), items + 1);
    assert_eq!(e.history.undo.len(), undo + 1);
    // Selected, with its step still picked (DVM-13, MFP-16).
    assert_eq!(e.scene.active().map(|i| i.id), Some(fx));
    assert_eq!(e.meshop_row.and_then(|r| r.op), Some(op.op));
    assert_eq!(e.stack_owner().map(|i| i.id), Some(id));
    assert_eq!(ok(&e, id), cube());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), items);
    assert!(e.scene.item(fx).is_none());
}

/// MFP-07: moving the effector +1 in X moves every point +1; turning it
/// 45° about Z then turns the mesh about the effector's position.
#[test]
fn the_transform_effector_moves_and_turns_the_mesh_by_its_item() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, MOVE, json!({}));
    let fx = effector_of(&e, op);
    place(&mut e, fx, moved(DVec3::X));
    near(&ok(&e, id), |p| p + DVec3::X);
    let turned = Transform {
        translation: DVec3::X,
        rotation: DVec3::new(0., 0., 45f64.to_radians()),
        ..Default::default()
    };
    place(&mut e, fx, turned.clone());
    let m = turned.matrix();
    near(&ok(&e, id), |p| m.transform_point3(p));
    // The turn pivots at the effector: the point under it stays put
    // relative to the move.
    let q = DQuat::from_rotation_z(45f64.to_radians());
    near(&ok(&e, id), |p| DVec3::X + q * p);
    // Strength scales the change.
    e.dispatch(Command::MeshOpSet {
        op,
        values: json!({ "strength": 0.5 }).as_object().unwrap().clone(),
    })
    .unwrap();
    near(&ok(&e, id), |p| p + (DVec3::X + q * p - p) * 0.5);
}

/// MFP-08: moving a Rotation Effector alone changes nothing; turning it
/// turns the mesh about its position.
#[test]
fn the_rotation_effector_turns_about_its_position_and_ignores_moves() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, TURN, json!({}));
    let fx = effector_of(&e, op);
    assert_eq!(e.scene.item(fx).unwrap().name, "Rotation Effector");
    place(&mut e, fx, moved(DVec3::X));
    assert_eq!(ok(&e, id), cube());
    place(
        &mut e,
        fx,
        Transform {
            translation: DVec3::X,
            rotation: DVec3::new(0., 0., 45f64.to_radians()),
            ..Default::default()
        },
    );
    let q = DQuat::from_rotation_z(45f64.to_radians());
    near(&ok(&e, id), |p| DVec3::X + q * (p - DVec3::X));
}

/// EFI-Q1: Set Rest Pose makes the effector's place its rest, so the mesh
/// goes back to undeformed; undo brings the deformation back.
#[test]
fn set_rest_pose_takes_the_effector_as_it_is_now() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, MOVE, json!({}));
    let fx = effector_of(&e, op);
    place(&mut e, fx, moved(DVec3::Y));
    near(&ok(&e, id), |p| p + DVec3::Y);
    run(&mut e, &format!("operandi.effector.setRest item:{fx}"));
    assert_eq!(ok(&e, id), cube());
    // Moving it on from there deforms again.
    place(&mut e, fx, moved(DVec3::Y * 2.));
    near(&ok(&e, id), |p| p + DVec3::Y);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    near(&ok(&e, id), |p| p + DVec3::Y);
    // At rest already: refused, nothing recorded.
    run(&mut e, &format!("operandi.effector.setRest item:{fx}"));
    let undo = e.history.undo.len();
    assert!(
        command_line::run_line(&mut e, &format!("operandi.effector.setRest item:{fx}"))
            .unwrap()
            .is_err()
    );
    assert_eq!(e.history.undo.len(), undo);
}

/// DVM-08: with an effector selected, adding the same deformer to another
/// mesh links that effector; moving it deforms both.
#[test]
fn one_effector_drives_several_meshes() {
    let (mut e, a) = with_base(cube());
    let op = add(&mut e, a, MOVE, json!({}));
    let fx = effector_of(&e, op);
    e.scene.new_mesh().unwrap();
    let b = e.scene.items.last().unwrap().id;
    e.scene.item_mut(b).unwrap().mesh = cube().into();
    // The effector, then the mesh last (the mesh is the active one).
    e.dispatch(Command::SelectItem(Some(fx))).unwrap();
    e.dispatch(Command::ToggleItemSelection(b)).unwrap();
    assert_eq!(e.scene.active().map(|i| i.id), Some(b));
    let items = e.scene.items.len();
    e.dispatch(Command::MeshOpCreate(MOVE.into())).unwrap();
    assert_eq!(e.scene.items.len(), items, "no new effector");
    let op_b = OpRef {
        item: b,
        op: e.scene.item(b).unwrap().mesh_stack.as_ref().unwrap().ops[0].id,
    };
    assert_eq!(effector_of(&e, op_b), fx);
    assert_eq!(e.scene.effector_users(fx).len(), 2);
    place(&mut e, fx, moved(DVec3::Z));
    near(&ok(&e, a), |p| p + DVec3::Z);
    near(&ok(&e, b), |p| p + DVec3::Z);
}

/// DVM-04: each mesh reads the effector against its own placement; in
/// World mode a moved mesh still follows the effector's world move.
#[test]
fn deformation_mode_saves_and_the_move_reads_in_the_mesh_s_space() {
    let (mut e, id) = with_base(cube());
    // A mesh turned 90° about Y: a world +X move is a local +Z move.
    place(
        &mut e,
        id,
        Transform {
            rotation: DVec3::new(0., 90f64.to_radians(), 0.),
            ..Default::default()
        },
    );
    let op = add(&mut e, id, MOVE, json!({}));
    let fx = effector_of(&e, op);
    let rest = e.scene.item(fx).unwrap().transform.clone();
    place(
        &mut e,
        fx,
        Transform {
            translation: rest.translation + DVec3::X,
            ..rest
        },
    );
    let local = e
        .scene
        .world_to_local(id)
        .unwrap()
        .transform_vector3(DVec3::X);
    near(&ok(&e, id), |p| p + local);
    run(
        &mut e,
        &format!("operandi.effector.mode mode:local item:{fx}"),
    );
    let saved = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&saved).unwrap();
    // 141: the effector holds its settings (EFX-01).
    assert_eq!(doc["version"], 141);
    let back = persistence::decode(&saved).unwrap();
    let settings = back.item(fx).unwrap().common.effector.as_deref().unwrap();
    assert_eq!(settings.mode, meshop_effector::DeformationMode::Local);
    assert_eq!(
        settings.rest,
        e.scene
            .item(fx)
            .unwrap()
            .common
            .effector
            .as_deref()
            .unwrap()
            .rest
    );
    // An unkeyed mesh rests where it is: Local reads the same.
    near(&ok(&e, id), |p| p + local);
    // An older reader refuses the effector's settings cleanly.
    let mut old = doc.clone();
    old["version"] = 140.into();
    let err = persistence::decode(&serde_json::to_vec(&old).unwrap()).unwrap_err();
    assert!(
        err.contains("Effector settings require native version 141"),
        "{err}"
    );
}

/// The scene saved by an older Operandi: one step of `type_id` at
/// version 1 with `values`, on a cube mesh.
fn old_scene(type_id: &str, values: Value) -> (Vec<u8>, u64) {
    old_scene_at(type_id, 1, values)
}
/// [`old_scene`] with the step saved at `version`.
pub(crate) fn old_scene_at(type_id: &str, version: u32, values: Value) -> (Vec<u8>, u64) {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "pmodel.triangulate.item", json!({}));
    let mut doc: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    let items = doc["scene"]["items"].as_array_mut().unwrap();
    let mesh = items.iter_mut().find(|i| i["id"] == json!(id)).unwrap();
    mesh["mesh_ops"]["ops"] = json!([{ "type": type_id, "version": version, "id": 1,
                                       "enabled": true, "values": values }]);
    mesh["mesh_ops"]["next_id"] = json!(2);
    (serde_json::to_vec(&doc).unwrap(), id)
}
pub(crate) fn opened(bytes: &[u8]) -> Editor {
    Editor {
        scene: persistence::decode(bytes).unwrap(),
        ..Default::default()
    }
}

/// MFP-05: an old Transform Effector step (its own Center, Position,
/// Rotation, Scale) opens with an effector item placed to deform the same.
#[test]
fn an_old_transform_effector_opens_with_its_item_and_the_same_result() {
    let values = json!({ "centerX": 0., "centerY": 0.5, "centerZ": 0., "posX": 1., "posY": 0.,
        "posZ": 0., "rotX": 0., "rotY": 0., "rotZ": std::f64::consts::FRAC_PI_2, "sclX": 2.,
        "sclY": 1., "sclZ": 1., "strength": 1. });
    let (bytes, id) = old_scene(MOVE, values);
    let e = opened(&bytes);
    let ops = &e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops;
    let fx = effector_of(
        &e,
        OpRef {
            item: id,
            op: ops[0].id,
        },
    );
    assert!(e.scene.item(fx).unwrap().is_effector());
    assert!(ops[0].kind.values().get("placement").is_none());
    let c = DVec3::new(0., 0.5, 0.);
    let turn = DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2);
    near(&ok(&e, id), |p| {
        c + turn * ((p - c) * DVec3::new(2., 1., 1.)) + DVec3::X
    });
}

/// MFP-05: an old Rotate Effector step (Angle about Axis through Center)
/// opens with its effector item turned to match.
#[test]
fn an_old_rotate_effector_opens_turned_the_same() {
    let values = json!({ "angle": 0.5, "centerX": 1., "centerY": 0., "centerZ": 0.,
        "axis": 2, "strength": 1. });
    let (bytes, id) = old_scene(TURN, values);
    let e = opened(&bytes);
    let c = DVec3::X;
    let q = DQuat::from_rotation_z(0.5);
    near(&ok(&e, id), |p| c + q * (p - c));
}

/// An effector item deleted: its steps say so and move nothing.
#[test]
fn a_deleted_effector_leaves_its_steps_moving_nothing() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, MOVE, json!({}));
    let fx = effector_of(&e, op);
    place(&mut e, fx, moved(DVec3::X));
    e.scene.items.retain(|i| i.id != fx);
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    let OpStatus::Noted(notes) = &r.statuses[0] else {
        panic!("{:?}", r.statuses[0]);
    };
    assert!(notes[0].text.contains("effector item is gone"));
    assert_eq!(*r.mesh, cube());
}

/// A step whose Effector was set to none reopens that way: opening makes
/// effector items only for steps saved before effectors were items.
#[test]
fn a_step_with_no_effector_reopens_without_a_new_item() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, MOVE, json!({}));
    let mut none = serde_json::Map::new();
    none.insert("effector".into(), json!(0));
    e.dispatch(Command::MeshOpSet { op, values: none }).unwrap();
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back, e.scene);
}

/// MFP-16: with the effector selected the stack shown is its mesh's, and
/// the step stays picked; selecting another mesh lets go of it.
#[test]
fn selecting_the_effector_keeps_its_mesh_s_stack() {
    let (mut e, id) = with_base(cube());
    e.scene.new_mesh().unwrap();
    let other = e.scene.items.last().unwrap().id;
    let op = add(&mut e, id, MOVE, json!({}));
    let fx = effector_of(&e, op);
    e.dispatch(Command::SelectItem(Some(id))).unwrap();
    e.dispatch(Command::SelectItem(Some(fx))).unwrap();
    assert_eq!(e.stack_owner().map(|i| i.id), Some(id));
    assert_eq!(e.meshop_row.and_then(|r| r.op), Some(op.op));
    // A second step added now goes on the same mesh, with its own effector.
    e.dispatch(Command::MeshOpCreate(TURN.into())).unwrap();
    let ops = &e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops;
    assert_eq!(ops.len(), 2);
    assert_ne!(
        effector_of(
            &e,
            OpRef {
                item: id,
                op: ops[1].id
            }
        ),
        fx
    );
    e.dispatch(Command::SelectItem(Some(other))).unwrap();
    assert_eq!(e.meshop_row, None);
}

/// The effector's own matrix math: rest and current in the mesh's space.
#[test]
fn an_effector_frame_at_rest_changes_nothing() {
    let at = DMat4::from_translation(DVec3::new(1., 2., 3.));
    let f = meshop_effector::EffectorFrame::at_rest(at);
    assert!(f.delta().abs_diff_eq(DMat4::IDENTITY, 1e-12));
    assert!(f.turn().abs_diff_eq(DQuat::IDENTITY, 1e-12));
}
