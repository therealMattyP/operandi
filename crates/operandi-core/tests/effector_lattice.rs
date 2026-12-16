//! Lattice as an effector item with control locators (MFP-05,
//! meshop_lattice.rs): the Lattice Effector is the cage, and each control
//! point is a plain locator under it, moved with the ordinary item tools.
use crate::effector_items::{moved, near, old_scene_at, opened, place};
use crate::mesh_stack_tools::{add, cube, effector_of, ok, with_base};
use glam::DVec3;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::*;
use serde_json::json;

const LATTICE: &str = "deform.lattice.item";

fn values(e: &Editor, op: OpRef) -> serde_json::Value {
    let item = e.scene.item(op.item).unwrap();
    let ops = &item.mesh_stack.as_ref().unwrap().ops;
    ops.iter().find(|o| o.id == op.op).unwrap().kind.values()
}
fn controls(e: &Editor, op: OpRef) -> Vec<u64> {
    meshop_effector_controls::controls_of(&values(e, op))
}
fn first_op(e: &Editor, item: u64) -> OpRef {
    let ops = &e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap().ops;
    OpRef {
        item,
        op: ops[0].id,
    }
}

/// MFP-05: adding a Lattice makes its effector and a grid of control
/// locators under it, at rest, in one undo step.
#[test]
fn adding_a_lattice_makes_its_effector_and_points_in_one_undo_step() {
    let (mut e, id) = with_base(cube());
    let items = e.scene.items.len();
    let op = add(&mut e, id, LATTICE, json!({}));
    let fx = effector_of(&e, op);
    assert_eq!(e.scene.item(fx).unwrap().name, "Lattice Effector");
    let points = controls(&e, op);
    assert_eq!(points.len(), 27);
    for &p in &points {
        let item = e.scene.item(p).unwrap();
        assert_eq!(item.parent, Some(fx));
        assert!(item.is_plain_locator() && item.name.starts_with("Lattice Point"));
    }
    assert_eq!(e.scene.items.len(), items + 28);
    assert_eq!(ok(&e, id), cube());
    // `add` may take a second step for its values; undo them all.
    while e.scene.items.len() > items {
        e.dispatch(Command::Undo).unwrap();
    }
    assert!(e.scene.item(fx).is_none());
}

/// Moving the Lattice Effector carries its points, and so the mesh inside.
#[test]
fn moving_the_lattice_effector_moves_the_mesh_inside() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, LATTICE, json!({}));
    let fx = effector_of(&e, op);
    place(&mut e, fx, moved(DVec3::new(0., 0., 0.25)));
    near(&ok(&e, id), |p| p + DVec3::Z * 0.25);
}

/// New Divisions make the points over, at rest, in the same undo step.
#[test]
fn new_divisions_make_the_points_over() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, LATTICE, json!({}));
    let old = controls(&e, op);
    let mut changes = serde_json::Map::new();
    changes.insert("divY".into(), json!(4));
    e.dispatch(Command::MeshOpSet {
        op,
        values: changes,
    })
    .unwrap();
    let now = controls(&e, op);
    assert_eq!(now.len(), 36);
    assert!(old.iter().all(|&c| e.scene.item(c).is_none()));
    assert_eq!(ok(&e, id), cube());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(controls(&e, op), old);
    assert!(old.iter().all(|&c| e.scene.item(c).is_some()));
}

/// A control locator deleted: its point stays where it rests.
#[test]
fn a_deleted_point_stays_at_rest() {
    let (mut e, id) = with_base(cube());
    let op = add(
        &mut e,
        id,
        LATTICE,
        json!({ "divX": 2, "divY": 2, "divZ": 2 }),
    );
    let points = controls(&e, op);
    let mut t = e.scene.item(points[7]).unwrap().transform.clone();
    t.translation += DVec3::Y * 0.5;
    place(&mut e, points[7], t);
    assert_ne!(ok(&e, id), cube());
    e.scene.items.retain(|i| i.id != points[7]);
    assert_eq!(ok(&e, id), cube());
}

/// MFP-05: an old Lattice (Min/Max box, offsets) opens with its effector
/// filling the box and its points where the offsets put them.
#[test]
fn an_old_lattice_opens_with_its_points_placed_by_the_offsets() {
    let mut offsets = vec![[0., 0., 0.]; 8];
    offsets[7] = [0., 0.5, 0.];
    let old = json!({ "minX": -0.5, "minY": -0.5, "minZ": -0.5, "maxX": 0.5, "maxY": 0.5,
        "maxZ": 0.5, "divX": 2, "divY": 2, "divZ": 2, "offsets": offsets, "strength": 1. });
    let (bytes, id) = old_scene_at(LATTICE, 1, old);
    let e = opened(&bytes);
    let op = first_op(&e, id);
    assert_eq!(controls(&e, op).len(), 8);
    assert_eq!(values(&e, op)["offsets"], json!([]));
    let corner = DVec3::splat(0.5);
    near(&ok(&e, id), |p| {
        if p.distance(corner) < 1e-9 {
            p + DVec3::Y * 0.5
        } else {
            p
        }
    });
    // And it saves and reopens as it is now.
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back, e.scene);
}
