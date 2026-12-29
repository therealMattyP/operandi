//! Item commands that scripts aim at exact items (MCP report,
//! 2026-12-13). Acceptance criteria:
//!
//! 1. `item.create` with `parent:root` makes the item at the end of the
//!    scene root whatever is selected, alone selected; one undo step.
//! 2. `item.create` with `parent:<id>` makes it that item's last child,
//!    after the parent's descendants in the list, at the parent's origin.
//! 3. Without `parent`, `item.create` puts it at the top level, at the
//!    origin, whatever is selected (NI-02, NI-03).
//! 4. A missing parent, or an environment under a parent, is an error
//!    and leaves the scene as it was.
//! 5. `item.delete item:<id>` deletes that item, not the selection; the
//!    rest of the selection stays; one undo step brings it back. The
//!    typed line form (`item:12`) does the same.
//! 6. `item.delete` with an unknown id is an error and deletes nothing.
//! 7. `item.parent keep_position:false` keeps the local transform.
use glam::DVec3;
use operandi_core::*;
use serde_json::{Map, Value, json};

fn args(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}
fn run(e: &mut Editor, name: &str, a: Value) -> Result<()> {
    command_exec::run(e, name, &args(a))
}
fn locator(e: &mut Editor, name: &str) -> u64 {
    run(
        e,
        "item.create",
        json!({"type": "locator", "parent": "root"}),
    )
    .unwrap();
    let id = e.scene.selection.item.unwrap();
    e.scene.items.iter_mut().find(|i| i.id == id).unwrap().name = name.into();
    id
}
fn parent_of(e: &Editor, id: u64) -> Option<u64> {
    e.scene.item(id).unwrap().parent
}
fn order(e: &Editor) -> Vec<u64> {
    e.scene.items.iter().map(|i| i.id).collect()
}
/// A group with a child, the child selected.
fn group_with_child(e: &mut Editor) -> (u64, u64) {
    let group = locator(e, "Group");
    let child = locator(e, "Child");
    run(e, "item.parent", json!({"item": child, "parent": group})).unwrap();
    e.dispatch(Command::SelectItem(Some(child))).unwrap();
    (group, child)
}

#[test]
fn create_at_root_ignores_the_selection() {
    let mut e = Editor::default();
    let (_, child) = group_with_child(&mut e);
    let steps = e.history.undo.len();
    run(
        &mut e,
        "item.create",
        json!({"type": "mesh", "parent": "root"}),
    )
    .unwrap();
    let new = e.scene.selection.item.unwrap();
    assert_ne!(new, child);
    assert_eq!(parent_of(&e, new), None);
    assert_eq!(order(&e).last(), Some(&new));
    assert!(e.scene.selection.also.is_empty());
    assert_eq!(e.history.undo.len(), steps + 1);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(new).is_none());
}

#[test]
fn create_under_a_parent_is_its_last_child() {
    let mut e = Editor::default();
    let (group, child) = group_with_child(&mut e);
    let other = locator(&mut e, "Other");
    {
        let g = e.scene.items.iter_mut().find(|i| i.id == group).unwrap();
        g.transform.translation = DVec3::new(2.0, 0.0, 0.0);
    }
    e.dispatch(Command::SelectItem(Some(other))).unwrap();
    run(
        &mut e,
        "item.create",
        json!({"type": "light.point", "parent": group}),
    )
    .unwrap();
    let new = e.scene.selection.item.unwrap();
    assert_eq!(parent_of(&e, new), Some(group));
    let ids = order(&e);
    let at = |id| ids.iter().position(|i| *i == id).unwrap();
    assert_eq!(at(new), at(child) + 1, "after the parent's other child");
    assert!(at(new) < at(other));
    // At the parent's origin: its own transform is the identity.
    assert_eq!(
        e.scene.item(new).unwrap().transform.translation,
        DVec3::ZERO
    );
    let world = e.scene.world_point(new, DVec3::ZERO);
    assert!((world - DVec3::new(2.0, 0.0, 0.0)).length() < 1e-9);
    // The typed line form takes the same arguments.
    command_line::run_line(&mut e, &format!("item.create type:locator parent:{group}"))
        .unwrap()
        .unwrap();
    let line_new = e.scene.selection.item.unwrap();
    assert_eq!(parent_of(&e, line_new), Some(group));
}

#[test]
fn create_without_parent_goes_to_the_top_level() {
    let mut e = Editor::default();
    let (group, child) = group_with_child(&mut e);
    let grandchild = {
        run(
            &mut e,
            "item.create",
            json!({"type": "locator", "parent": child}),
        )
        .unwrap();
        e.scene.selection.item.unwrap()
    };
    for picked in [None, Some(group), Some(child), Some(grandchild)] {
        for kind in ["locator", "mesh", "camera", "light.point"] {
            e.scene.select_item(picked);
            let before = e.scene.items.clone();
            run(&mut e, "item.create", json!({"type": kind})).unwrap();
            let new = e.scene.selection.item.unwrap();
            assert_eq!(parent_of(&e, new), None, "{kind}, {picked:?} selected");
            assert_eq!(e.scene.selected_items(), [new]);
            let world = e.scene.world_matrix(new).unwrap();
            assert_eq!(world, glam::DMat4::IDENTITY, "{kind}, {picked:?} selected");
            e.dispatch(Command::Undo).unwrap();
            assert!(e.scene.items == before, "one undo step");
        }
    }
}

#[test]
fn create_refuses_a_missing_parent_and_an_environment_under_one() {
    let mut e = Editor::default();
    let (group, _) = group_with_child(&mut e);
    let before = e.scene.clone();
    let err = run(
        &mut e,
        "item.create",
        json!({"type": "mesh", "parent": 999}),
    )
    .unwrap_err();
    assert!(err.contains("No item 999"), "{err}");
    let err = run(
        &mut e,
        "item.create",
        json!({"type": "environment", "parent": group}),
    )
    .unwrap_err();
    assert!(err.contains("can't be created under a parent"), "{err}");
    let err = run(
        &mut e,
        "item.create",
        json!({"type": "mesh", "parent": "up"}),
    )
    .unwrap_err();
    assert!(err.contains("item id"), "{err}");
    assert!(e.scene == before);
}

#[test]
fn delete_given_item_keeps_the_selection() {
    let mut e = Editor::default();
    let a = locator(&mut e, "A");
    let b = locator(&mut e, "B");
    let c = locator(&mut e, "C");
    e.dispatch(Command::SelectItem(Some(a))).unwrap();
    let steps = e.history.undo.len();
    run(&mut e, "item.delete", json!({"item": b})).unwrap();
    assert!(e.scene.item(b).is_none());
    assert!(e.scene.item(a).is_some() && e.scene.item(c).is_some());
    assert_eq!(e.scene.selection.item, Some(a));
    assert_eq!(e.history.undo.len(), steps + 1);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(b).is_some());
    // The typed line gives the id as text.
    command_line::run_line(&mut e, &format!("item.delete item:{c}"))
        .unwrap()
        .unwrap();
    assert!(e.scene.item(c).is_none());
    assert_eq!(e.scene.selection.item, Some(a));
}

#[test]
fn delete_given_item_moves_or_deletes_its_children() {
    let mut e = Editor::default();
    let (group, child) = group_with_child(&mut e);
    run(&mut e, "item.delete", json!({"item": group})).unwrap();
    assert_eq!(
        parent_of(&e, child),
        None,
        "children go to the root by default"
    );
    assert_eq!(e.scene.selection.item, Some(child));
    e.dispatch(Command::Undo).unwrap();
    run(
        &mut e,
        "item.delete",
        json!({"item": group, "children": "delete"}),
    )
    .unwrap();
    assert!(e.scene.item(child).is_none());
    assert_eq!(e.scene.selection.item, None, "the selected child went too");
}

#[test]
fn delete_unknown_item_deletes_nothing() {
    let mut e = Editor::default();
    let a = locator(&mut e, "A");
    let before = e.scene.clone();
    let err = run(&mut e, "item.delete", json!({"item": 999})).unwrap_err();
    assert!(err.contains("No item 999"), "{err}");
    let err = run(&mut e, "item.delete", json!({"item": "A"})).unwrap_err();
    assert!(err.contains("item id"), "{err}");
    assert!(e.scene == before);
    assert!(e.scene.item(a).is_some());
}

#[test]
fn parent_without_keep_position_keeps_the_local_transform() {
    let mut e = Editor::default();
    let group = locator(&mut e, "Group");
    let child = locator(&mut e, "Child");
    for (id, x) in [(group, 5.0), (child, 1.0)] {
        let item = e.scene.items.iter_mut().find(|i| i.id == id).unwrap();
        item.transform.translation = DVec3::new(x, 0.0, 0.0);
    }
    run(
        &mut e,
        "item.parent",
        json!({"item": child, "parent": group, "keep_position": false}),
    )
    .unwrap();
    assert_eq!(
        e.scene.item(child).unwrap().transform.translation,
        DVec3::new(1.0, 0.0, 0.0)
    );
    e.dispatch(Command::Undo).unwrap();
    // The default keeps the world place instead.
    run(
        &mut e,
        "item.parent",
        json!({"item": child, "parent": group}),
    )
    .unwrap();
    let local = e.scene.item(child).unwrap().transform.translation;
    assert!(
        (local - DVec3::new(-4.0, 0.0, 0.0)).length() < 1e-9,
        "{local}"
    );
}
