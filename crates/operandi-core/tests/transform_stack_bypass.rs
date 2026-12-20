//! Transform stack lane A (#1074): code that rebuilds an item's local
//! matrix, or solves its channels back from a world matrix, must hold the
//! added stack entries fixed. One test per spot: an item with an added
//! Position entry keeps its world placement through the operation.
use glam::{DMat4, DVec3};
use operandi_core::camera_props::TransformReset;
use operandi_core::scene::Transform;
use operandi_core::transform_stack::{StackKind, TransformStack};
use operandi_core::*;

const TOLERANCE: f64 = 1e-9;

fn same(a: DMat4, b: DMat4) {
    assert!(a.abs_diff_eq(b, TOLERANCE), "{a} vs {b}");
}

/// An editor with a parent item (moved, turned, scaled) and a mesh child
/// that carries an added Position entry above its primaries.
fn rig() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.next_item_id = e.scene.next_id;
    for _ in 0..2 {
        e.scene.new_mesh().unwrap();
        e.next_item_id = e.scene.next_id;
    }
    let (parent, child) = (e.scene.items[0].id, e.scene.items[1].id);
    e.scene.item_mut(parent).unwrap().transform = Transform {
        translation: DVec3::new(2., -1., 3.),
        rotation: DVec3::new(0.2, 0.5, -0.3),
        scale: DVec3::new(2., 1.5, 0.5),
        ..Default::default()
    };
    let c = e.scene.item_mut(child).unwrap();
    c.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    c.transform = Transform {
        translation: DVec3::new(1., 2., 0.),
        rotation: DVec3::new(0.1, 0.0, 0.4),
        ..Default::default()
    };
    let mut stack = TransformStack::default();
    stack
        .insert(0, StackKind::Position, "Position 2".into())
        .unwrap();
    stack.extra_mut(0).unwrap().value = DVec3::new(0.5, 0., -2.);
    c.transform_stack = Some(Box::new(stack));
    (e, parent, child)
}

fn world(e: &Editor, id: u64) -> DMat4 {
    e.scene.world_matrix(id).unwrap()
}

fn extra_kept(e: &Editor, id: u64) {
    let stack = e.scene.item(id).unwrap().transform_stack.as_ref().unwrap();
    assert_eq!(stack.extra(0).unwrap().value, DVec3::new(0.5, 0., -2.));
}

#[test]
fn set_parent_keep_position_holds_the_added_entry() {
    let (mut e, parent, child) = rig();
    let before = world(&e, child);
    e.scene.set_parent(child, Some(parent), true).unwrap();
    same(world(&e, child), before);
    extra_kept(&e, child);
}

#[test]
fn drop_action_parent_in_place_holds_the_added_entry() {
    let (mut e, parent, child) = rig();
    let before = world(&e, child);
    e.dispatch(Command::DropAction {
        action: DropAction::ParentInPlace,
        sources: vec![child],
        destination: parent,
        ray: None,
    })
    .unwrap();
    same(world(&e, child), before);
    extra_kept(&e, child);
}

#[test]
fn drop_action_match_position_lands_on_the_destination() {
    let (mut e, parent, child) = rig();
    e.dispatch(Command::DropAction {
        action: DropAction::MatchPosition,
        sources: vec![child],
        destination: parent,
        ray: None,
    })
    .unwrap();
    let got = world(&e, child).w_axis.truncate();
    assert!(got.abs_diff_eq(world(&e, parent).w_axis.truncate(), 1e-6));
    extra_kept(&e, child);
}

#[test]
fn freezing_the_parent_keeps_a_stacked_childs_world() {
    let (mut e, parent, child) = rig();
    e.scene.set_parent(child, Some(parent), false).unwrap();
    let before = world(&e, child);
    e.dispatch(Command::FreezeTransform {
        items: vec![parent],
        part: TransformReset::Scale,
    })
    .unwrap();
    same(world(&e, child), before);
    extra_kept(&e, child);
}

#[test]
fn baking_a_parents_shear_keeps_a_stacked_childs_points_in_place() {
    let (mut e, parent, child) = rig();
    e.scene.set_parent(child, Some(parent), false).unwrap();
    // The leaning parent keeps to simple channels so the child's lean is
    // one the channels can say exactly.
    let p = &mut e.scene.item_mut(parent).unwrap().transform;
    p.shear = DVec3::new(0.2, 0., 0.);
    p.rotation = DVec3::ZERO;
    e.scene.item_mut(child).unwrap().transform.rotation = DVec3::ZERO;
    let points = |scene: &Scene| {
        let w = scene.world_matrix(child).unwrap();
        let mesh = &scene.item(child).unwrap().mesh;
        mesh.vertices
            .iter()
            .map(|p| w.transform_point3(*p))
            .collect::<Vec<_>>()
    };
    let before = points(&e.scene);
    let (baked, _) = operandi_core::item_shear::baked_into_points(&e.scene);
    // The lean moves into the points, so compare where the points land.
    for (a, b) in before.iter().zip(points(&baked)) {
        assert!(a.abs_diff_eq(b, 1e-9), "{a} vs {b}");
    }
    assert!(baked.item(child).unwrap().transform_stack.is_some());
}

#[test]
fn duplicating_a_stacked_item_puts_the_copy_in_the_same_place() {
    let (mut e, _parent, child) = rig();
    let before = world(&e, child);
    e.dispatch(Command::DuplicateItem).unwrap();
    let copy = e.scene.items.last().unwrap().id;
    assert_ne!(copy, child);
    same(world(&e, copy), before);
}
