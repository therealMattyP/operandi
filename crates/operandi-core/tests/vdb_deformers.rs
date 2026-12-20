//! Deformers on VDB Volumes (volume_stack.rs, VDB-Q2), as on Gaussian
//! Splats: the item's own Mesh Stack takes deformer steps only; the
//! deformation field they make sends every point of the deformed volume
//! back to the texel it came from; falloffs weight it; a proxy mesh
//! drives it for Skin and Wrap; turning the steps off shows the volume as
//! read; undo, redo and save/reopen keep the steps and the proxy.
use crate::mesh_stack_tools::{add, add_effector, add_falloff};
use glam::{DMat4, DQuat, DVec3};
use operandi_core::channels::{self, Target};
use operandi_core::item_list::AddItemKind;
use operandi_core::mesh_stack::OpStatus;
use operandi_core::splat_stack;
use operandi_core::volume_bricks::{self, Bricks, LoadOptions};
use operandi_core::volume_stack::{self, DeformField, Lattice, VolumeDrive};
use operandi_core::*;
use serde_json::json;
use std::sync::atomic::AtomicBool;

const TWIST: &str = "deform.twist.item";
const TRANSFORM: &str = "deform.transform.item";

fn fixture() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/volumes/sphere.vdb"
    )
    .to_owned()
}

/// A VDB Volume showing the fixture sphere (1.1 m across, at the origin).
fn volume_item() -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::AddItem(AddItemKind::Volume)).unwrap();
    let id = e.scene.selection.item.unwrap();
    channels::set(&mut e, Target::Item(id), "vdbFile", &fixture()).unwrap();
    (e, id)
}

fn bricks() -> Bricks {
    volume_bricks::load(std::path::Path::new(&fixture()), &LoadOptions::default()).unwrap()
}

fn drive(e: &Editor, id: u64) -> VolumeDrive {
    let shown = e.evaluated(evaluate::Purpose::Final).into_owned();
    volume_stack::drive(&e.scene, &shown, &e.mesh_stack, id, true)
        .unwrap()
        .unwrap()
}

/// The field for item `id` as its stack moves it, and the volume's
/// texel-to-item placement.
fn field(e: &Editor, id: u64) -> (DeformField, Vec<OpStatus>, DMat4) {
    let b = bricks();
    let v = e.scene.item(id).unwrap().volume.as_deref().unwrap().clone();
    let m = v.box_to_item(&b);
    let (f, statuses) =
        volume_stack::deformation_field(m, b.texel_dims(), &drive(e, id), &AtomicBool::new(false))
            .unwrap();
    (f, statuses, m)
}

/// Where the deformed volume's item-space point `q` came from, in the
/// item's space.
fn came_from(f: &DeformField, m: DMat4, q: DVec3) -> Option<DVec3> {
    let texel = f.rest_at(f.box_to_item.inverse().transform_point3(q))?;
    Some(m.transform_point3(texel))
}

fn near(a: DVec3, b: DVec3, tolerance: f64) {
    assert!(a.distance(b) < tolerance, "{a} vs {b}");
}

#[test]
fn a_volume_stack_takes_deformers_only() {
    let (mut e, id) = volume_item();
    let refused = e.dispatch(Command::MeshOpCreate("poly.bevel.item".into()));
    assert_eq!(refused.unwrap_err(), splat_stack::NOT_A_DEFORMER);
    assert!(e.scene.item(id).unwrap().mesh_stack.is_none());
    add(&mut e, id, TWIST, json!({}));
    assert_eq!(
        e.scene
            .item(id)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap()
            .ops
            .len(),
        1
    );
    // One undo step, and redo brings it back.
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(id).unwrap().mesh_stack.is_none());
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.item(id).unwrap().mesh_stack.is_some());
}

#[test]
fn no_steps_or_only_disabled_ones_leave_the_volume_as_read() {
    let (mut e, id) = volume_item();
    assert!(drive(&e, id).is_empty());
    let op = add_effector(&mut e, id, TRANSFORM, json!({ "posY": 2.0 }));
    assert!(!drive(&e, id).is_empty());
    // Off: nothing moves it, so the viewport draws the voxels as read.
    e.dispatch(Command::MeshOpEnable { op, on: false }).unwrap();
    assert!(drive(&e, id).is_empty());
    let (_, statuses, _) = field(&e, id);
    assert_eq!(statuses, vec![OpStatus::Off]);
}

#[test]
fn a_step_that_moves_nothing_maps_every_point_to_itself() {
    let (mut e, id) = volume_item();
    add(&mut e, id, TRANSFORM, json!({}));
    let (f, statuses, m) = field(&e, id);
    assert_eq!(statuses, vec![OpStatus::Ok]);
    for p in [
        DVec3::ZERO,
        DVec3::new(0.3, -0.2, 0.1),
        DVec3::new(-0.5, 0.5, 0.5),
    ] {
        near(came_from(&f, m, p).unwrap(), p, 1e-4);
    }
    // The field's box is the volume's and a lattice cell around it.
    let b = bricks();
    let step = Lattice::new(b.texel_dims()).step;
    let [lo, hi] = f.item_bounds();
    let rest_lo = m.transform_point3(-step);
    let rest_hi = m.transform_point3(b.texel_dims() + step);
    near(lo, rest_lo, 1e-4);
    near(hi, rest_hi, 1e-4);
    assert!((f.shrink - 1.0).abs() < 1e-4, "{}", f.shrink);
}

#[test]
fn transform_moves_and_stretches_the_volume() {
    let (mut e, id) = volume_item();
    add_effector(&mut e, id, TRANSFORM, json!({ "posY": 2.0, "sclX": 2.0 }));
    let (f, _, m) = field(&e, id);
    // A point of the smoke shows 2 m up and twice as far out along X.
    for p in [DVec3::new(0.2, 0.1, -0.3), DVec3::new(-0.4, -0.3, 0.2)] {
        let shown = DVec3::new(p.x * 2.0, p.y + 2.0, p.z);
        near(came_from(&f, m, shown).unwrap(), p, 1e-3);
    }
    // Where the volume was is empty now.
    assert!(came_from(&f, m, DVec3::ZERO).is_none());
    let [lo, hi] = f.item_bounds();
    assert!(lo.y > 1.0 && hi.y < 3.0, "{lo} {hi}");
}

#[test]
fn twist_turns_the_smoke_with_its_height() {
    let (mut e, id) = volume_item();
    // 90° about Y per metre, from the origin: at y the angle is 90° y.
    add(
        &mut e,
        id,
        TWIST,
        json!({ "twistPerUnit": std::f64::consts::FRAC_PI_2 }),
    );
    let (f, statuses, m) = field(&e, id);
    assert_eq!(statuses, vec![OpStatus::Ok]);
    for p in [
        DVec3::new(0.3, 0.5, 0.0),
        DVec3::new(-0.2, 0.25, 0.3),
        DVec3::new(0.4, 0.1, -0.1),
    ] {
        let turned = DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2 * p.y) * p;
        // Within a small part of a voxel (0.1 m): the lattice is
        // trilinear between its points.
        near(came_from(&f, m, turned).unwrap(), p, 5e-3);
    }
}

/// MSF-08 on volumes: a falloff linked into a deformer's Falloffs slot
/// weights the move, as on a mesh and on splats.
#[test]
fn a_deformers_falloff_weights_the_part_of_the_volume_it_moves() {
    let (mut e, id) = volume_item();
    let op = add_effector(&mut e, id, TRANSFORM, json!({ "posY": 1.0 }));
    // Full at y = 0.5, nothing at y = -0.5.
    add_falloff(
        &mut e,
        op,
        Falloff::Linear(LinearFalloff {
            start: DVec3::new(0., 0.5, 0.),
            end: DVec3::new(0., -0.5, 0.),
            ..Default::default()
        }),
    );
    let (f, _, m) = field(&e, id);
    // The bottom stays, the top moves up its full metre, and halfway the
    // move is half. Within a tenth of a voxel (0.1 m): the falloff's kinks
    // at its ends fall inside lattice cells.
    let bottom = DVec3::new(0.0, -0.5, 0.0);
    near(came_from(&f, m, bottom).unwrap(), bottom, 1e-2);
    let top = DVec3::new(0.0, 0.5, 0.0);
    near(came_from(&f, m, top + DVec3::Y).unwrap(), top, 1e-2);
    let middle = DVec3::new(0.1, 0.0, 0.0);
    near(
        came_from(&f, m, middle + DVec3::Y * 0.5).unwrap(),
        middle,
        1e-3,
    );
}

#[test]
fn a_still_deformer_keeps_its_field_from_frame_to_frame() {
    // The time is in what moves the volume only for steps that read it
    // (as on splats and meshes), so playing a scene whose deformers
    // don't change makes no new field each frame.
    let (mut e, id) = volume_item();
    add(&mut e, id, TWIST, json!({}));
    let at_start = drive(&e, id);
    command_line::run_line(&mut e, "operandi.time.set frame:12")
        .unwrap()
        .unwrap();
    assert!(at_start.same(&drive(&e, id)));
    // A changed value does.
    add_effector(&mut e, id, TRANSFORM, json!({ "posY": 1.0 }));
    assert!(!at_start.same(&drive(&e, id)));
}

#[test]
fn a_proxy_drives_the_volume_and_survives_undo_and_save() {
    let (mut e, id) = volume_item();
    let v = e.scene.item(id).unwrap().volume.as_deref().unwrap().clone();
    let points = volume_stack::proxy_points(&v, &bricks(), 200);
    assert!(!points.is_empty() && points.len() <= 200);
    // The points sit in the smoke's bricks.
    for p in &points {
        assert!(p.abs().max_element() < 0.9, "{p}");
    }
    let before = e.scene.items.len();
    e.dispatch(Command::MakeSplatProxy { item: id, points })
        .unwrap();
    let proxy = e.scene.item(id).unwrap().volume.as_deref().unwrap().proxy;
    let p = e.scene.item(proxy).unwrap();
    assert!(p.is_mesh() && p.parent == Some(id) && p.mesh.faces.is_empty());
    assert_eq!(e.scene.items.len(), before + 1);
    // As made, the proxy moves nothing.
    let (f, _, m) = field(&e, id);
    let inside = DVec3::new(0.1, 0.2, -0.1);
    near(came_from(&f, m, inside).unwrap(), inside, 1e-3);
    // A step on the proxy (a skin or Wrap in real use) moves it along.
    add_effector(&mut e, proxy, TRANSFORM, json!({ "posZ": 1.0 }));
    let (f, _, m) = field(&e, id);
    near(came_from(&f, m, inside + DVec3::Z).unwrap(), inside, 1e-3);
    // Save and reopen keep the link and the proxy's stack, at version 81
    // or later (the effector item needs 136), which a version 80 reader
    // refuses.
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(doc["version"].as_u64().unwrap() >= 81);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(id).unwrap().volume.as_deref().unwrap().proxy,
        proxy
    );
    assert!(back.item(proxy).unwrap().mesh_stack.is_some());
    let mut old = doc.clone();
    old["version"] = 80.into();
    let err = persistence::decode(&serde_json::to_vec(&old).unwrap()).unwrap_err();
    assert!(err.contains("require native version"), "{err}");
    // Undo the step (made and set: two steps) and the proxy: the link
    // goes with it.
    for _ in 0..3 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(e.scene.items.len(), before);
    assert_eq!(
        e.scene.item(id).unwrap().volume.as_deref().unwrap().proxy,
        0
    );
}

#[test]
fn a_volume_stack_saves_and_reopens_and_a_plain_volume_keeps_version_71() {
    let (mut e, id) = volume_item();
    let plain = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&plain).unwrap();
    assert_eq!(doc["version"], 71, "no deformers: the old number");
    assert!(
        !String::from_utf8_lossy(&plain).contains("\"proxy\""),
        "no proxy is written"
    );
    add(&mut e, id, TWIST, json!({ "twistPerUnit": 0.5 }));
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(
        back.item(id).unwrap().mesh_stack,
        e.scene.item(id).unwrap().mesh_stack
    );
}

#[test]
fn a_missing_proxy_is_an_error_not_a_crash() {
    let (mut e, id) = volume_item();
    let mut v = e.scene.item(id).unwrap().volume.as_deref().unwrap().clone();
    v.proxy = 999;
    e.dispatch(Command::EditVolume {
        item: id,
        volume: Box::new(v),
    })
    .unwrap();
    let shown = e.evaluated(evaluate::Purpose::Final).into_owned();
    let err = volume_stack::drive(&e.scene, &shown, &e.mesh_stack, id, true).unwrap_err();
    assert!(err.contains("proxy"), "{err}");
    let no_points = e.dispatch(Command::MakeSplatProxy {
        item: id,
        points: Vec::new(),
    });
    assert!(no_points.is_err());
}
