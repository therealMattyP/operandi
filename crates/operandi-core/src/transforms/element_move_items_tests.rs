use super::*;
use crate::{Command, CubeShape};
use glam::DQuat;

/// A selected cube item with a child cube at (1, 0, 0), and Element Move
/// live in Items mode. Returns the two ids.
fn family() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let mut ids = Vec::new();
    for _ in 0..2 {
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active_mut().unwrap();
        item.mesh = CubeShape::default().mesh().unwrap().into();
        ids.push(item.id);
    }
    let (parent, child) = (ids[0], ids[1]);
    e.scene.item_mut(child).unwrap().parent = Some(parent);
    e.scene.item_mut(child).unwrap().transform.translation = DVec3::X;
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::SelectItem(Some(parent))).unwrap();
    (e, parent, child)
}

fn drag(e: &mut Editor, delta: DVec3, change: impl Fn(&mut HandsOnOptions)) -> Result<()> {
    if e.session.live.is_none() {
        e.dispatch(Command::Activate(Tool::Tweak))?;
    }
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    change(&mut p.hands_on);
    p.tweak_at = Some(DVec3::ZERO);
    p.delta = delta;
    e.dispatch(Command::Preview(p))?;
    e.dispatch(Command::CommitViewportTransformStep)
}

fn position(e: &Editor, id: u64) -> DVec3 {
    e.scene.item(id).unwrap().transform.translation
}

/// EMV-51: the item's position changes, its mesh and the selection don't;
/// a child moves along. Undo, redo and save keep it.
#[test]
fn emv51_the_selected_item_moves() {
    let (mut e, parent, child) = family();
    let start = e.scene.clone();
    let delta = DVec3::new(0.116, 0.058, 0.);
    drag(&mut e, delta, |_| {}).unwrap();
    assert!(position(&e, parent).abs_diff_eq(delta, 1e-12));
    assert_eq!(position(&e, child), DVec3::X);
    assert_eq!(e.scene.selection, start.selection);
    let mesh = |s: &Scene| s.item(parent).unwrap().mesh.vertices.clone();
    assert_eq!(mesh(&e.scene), mesh(&start));
    e.dispatch(Command::Drop).unwrap();
    let moved = e.scene.clone();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(position(&e, parent), DVec3::ZERO);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(position(&e, parent), position_in(&moved, parent));
}

fn position_in(scene: &Scene, id: u64) -> DVec3 {
    scene.item(id).unwrap().transform.translation
}

/// EMV-51: a child of a turned parent moves along the scene's axes, and
/// several selected items move together.
#[test]
fn emv51_the_offset_is_in_the_scene() {
    let (mut e, parent, child) = family();
    e.scene.item_mut(parent).unwrap().transform.rotation = DVec3::new(0., 0.5, 0.3);
    e.dispatch(Command::SelectItem(Some(child))).unwrap();
    let before = e.scene.world_matrix(child).unwrap().w_axis.truncate();
    drag(&mut e, DVec3::X, |_| {}).unwrap();
    let after = e.scene.world_matrix(child).unwrap().w_axis.truncate();
    assert!((after - before).abs_diff_eq(DVec3::X, 1e-9));
    e.dispatch(Command::Drop).unwrap();

    e.dispatch(Command::SelectItems(vec![parent, child]))
        .unwrap();
    drag(&mut e, DVec3::Y, |_| {}).unwrap();
    let both = e.scene.world_matrix(child).unwrap().w_axis.truncate();
    assert!((both - after).abs_diff_eq(DVec3::Y, 1e-9));
    assert!(position(&e, parent).abs_diff_eq(DVec3::Y, 1e-9));
}

/// EMV-56, the measured case: Pivot moves the pivot by the drag, written
/// in the item's own axes, and the item stays.
#[test]
fn emv56_pivot_moves_alone() {
    let (mut e, parent, child) = family();
    e.scene.item_mut(parent).unwrap().transform.rotation.y = 30_f64.to_radians();
    let start = DVec3::new(0.5, 0., 0.);
    e.scene
        .move_pivot_of(parent, start, DQuat::IDENTITY)
        .unwrap();
    let place = |e: &Editor, id| e.scene.world_matrix(id).unwrap();
    let (old, old_child) = (place(&e, parent), place(&e, child));
    let (at, own) = (e.scene.item_pivot(parent).unwrap(), position(&e, parent));
    let delta = DVec3::new(0.118, 0.058, 0.);
    drag(&mut e, delta, |h| h.pivot = true).unwrap();
    let pivot = e.scene.pivot_of(parent).unwrap().position;
    assert!(
        pivot.abs_diff_eq(DVec3::new(0.602, 0.058, 0.059), 6e-4),
        "{pivot}"
    );
    assert!(
        e.scene
            .item_pivot(parent)
            .unwrap()
            .abs_diff_eq(at + delta, 1e-9)
    );
    assert!(place(&e, parent).abs_diff_eq(old, 1e-9));
    assert!(place(&e, child).abs_diff_eq(old_child, 1e-9));
    assert_eq!(position(&e, parent), own);
}

/// EMV-57, the measured case, and EMV-58: Child Compensate keeps the
/// children in place and is still on when the tool is picked again.
#[test]
fn emv57_child_compensate_keeps_the_children() {
    let (mut e, parent, child) = family();
    drag(&mut e, DVec3::new(0.116, 0.058, 0.), |h| {
        h.compensation = true
    })
    .unwrap();
    assert!(position(&e, child).abs_diff_eq(DVec3::new(0.884, -0.058, 0.), 1e-9));
    assert!(position(&e, parent).abs_diff_eq(DVec3::new(0.116, 0.058, 0.), 1e-9));
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Activate(Tool::Tweak)).unwrap();
    let live = e.session.live.as_ref().unwrap();
    assert!(live.params.hands_on.compensation);
}

/// EMV-31..33: the item is held after a drag, so a typed offset is the
/// whole offset, and a click holds it without an undo step.
#[test]
fn emv51_the_item_is_held() {
    let (mut e, parent, _) = family();
    drag(&mut e, DVec3::X, |_| {}).unwrap();
    let mut held = e.held_element_params().unwrap();
    assert_eq!(held.delta, DVec3::X);
    held.delta = DVec3::new(0.25, 0., 0.);
    e.dispatch(Command::AdjustTransformStep(held)).unwrap();
    assert!(position(&e, parent).abs_diff_eq(DVec3::new(0.25, 0., 0.), 1e-12));
    drag(&mut e, DVec3::ZERO, |_| {}).unwrap();
    assert_eq!(e.held_element().unwrap().delta, DVec3::ZERO);
    e.dispatch(Command::Undo).unwrap();
    assert!(position(&e, parent).abs_diff_eq(DVec3::X, 1e-12));
}

/// Cancel puts everything back, a locked item refuses and changes nothing,
/// and with nothing selected the tool doesn't start.
#[test]
fn cancel_locked_and_nothing_selected() {
    let (mut e, parent, _) = family();
    let start = e.scene.clone();
    drag(&mut e, DVec3::X, |h| h.compensation = true).unwrap();
    e.dispatch(Command::Cancel).unwrap();
    assert!(e.scene == start);

    let item = e.scene.item_mut(parent).unwrap();
    item.common.assembly.lock = crate::item_common::Choice::Yes;
    let locked = e.scene.clone();
    assert!(drag(&mut e, DVec3::X, |_| {}).is_err());
    assert!(drag(&mut e, DVec3::X, |h| h.pivot = true).is_err());
    assert!(e.scene == locked);
    e.dispatch(Command::Cancel).unwrap();
    e.scene.selection.item = None;
    assert!(e.dispatch(Command::Activate(Tool::Tweak)).is_err());
}
