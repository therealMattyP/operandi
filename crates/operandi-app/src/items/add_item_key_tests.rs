//! Shift+N's Add Item browser: opening, closing, and what each kind of
//! entry makes.
use super::add_item_key::catalog;
use crate::tests::{box_app, draw};
use crate::*;

const SIZE: Vec2 = Vec2::new(1000., 700.);

/// A box with the browser open over it, the pointer at (300, 200).
fn opened() -> (Operandi, Context) {
    let mut a = box_app();
    let ctx = Context::default();
    draw(&mut a, &ctx, SIZE, vec![]);
    let at = Event::PointerMoved(pos2(300., 200.));
    draw(&mut a, &ctx, SIZE, vec![at]);
    a.execute("Add Item");
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

fn is_open(a: &Operandi) -> bool {
    a.add_browsers
        .get("add-item-key")
        .is_some_and(|(s, _)| s.open)
}

/// Searches for `label` and adds it with Enter, as a user does.
fn add(a: &mut Operandi, ctx: &Context, label: &str) {
    let id = catalog()
        .entries
        .into_iter()
        .find(|e| e.label == label)
        .unwrap_or_else(|| panic!("no entry {label}"))
        .id;
    let state = &mut a.add_browsers.get_mut("add-item-key").unwrap().0;
    state.selected = Some(id);
    draw(a, ctx, SIZE, vec![crate::tests::key(Key::Enter)]);
}

#[test]
fn it_opens_beside_the_pointer_and_the_command_closes_it() {
    let (mut a, ctx) = opened();
    assert!(is_open(&a));
    let anchor = a.add_browsers["add-item-key"].1;
    assert_eq!(anchor.min, pos2(300., 200.));
    a.execute("Add Item");
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(!is_open(&a));
}

#[test]
fn a_new_item_is_the_only_selection_at_the_top_level_and_the_list_closes() {
    for label in ["Mesh", "Locator", "Camera", "Wind Force"] {
        let (mut a, ctx) = opened();
        let before = a.editor.scene.clone();
        add(&mut a, &ctx, label);
        assert!(!is_open(&a), "{label}");
        let picked = a.editor.scene.selected_items();
        assert_eq!(picked.len(), 1, "{label}: {}", a.status);
        let item = a.editor.scene.item(picked[0]).unwrap();
        assert!(before.item(item.id).is_none(), "{label} is new");
        assert_eq!(item.parent, None, "{label}");
        a.execute("app.undo");
        assert!(a.editor.scene.items == before.items, "{label}: one undo");
    }
}

#[test]
fn a_mesh_operation_goes_on_the_first_mesh_picked() {
    let (mut a, ctx) = opened();
    let first = a.editor.scene.selected_items()[0];
    a.run(Command::NewMesh);
    let second = a.editor.scene.selected_items()[0];
    // `also` holds the earlier picks: `first`, then `second`.
    a.editor.scene.select_item(Some(second));
    a.editor.scene.selection.also = vec![first].into();
    add(&mut a, &ctx, "Polygon Bevel");
    let steps = |id| {
        let stack = &a.editor.scene.item(id).unwrap().mesh_stack;
        stack.as_ref().map_or(0, |s| s.ops.len())
    };
    assert_eq!((steps(first), steps(second)), (1, 0), "{}", a.status);
}

#[test]
fn a_mesh_operation_without_a_mesh_selected_changes_nothing() {
    let (mut a, ctx) = opened();
    a.run(Command::SelectItems(vec![]));
    let before = a.editor.scene.clone();
    add(&mut a, &ctx, "Polygon Bevel");
    assert!(a.editor.scene.items == before.items);
    assert!(a.status.contains("Select a mesh"), "{}", a.status);
}

/// Every entry's command line runs, and no two entries share an id.
#[test]
fn every_dynamics_entry_makes_an_item() {
    let mut ids: Vec<String> = catalog().entries.into_iter().map(|e| e.id).collect();
    let count = ids.len();
    for line in ids.iter().filter_map(|id| id.strip_prefix("line:")) {
        let mut a = box_app();
        let before = a.editor.scene.items.len();
        a.execute(line);
        assert!(a.editor.scene.items.len() > before, "{line}: {}", a.status);
    }
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), count);
}
