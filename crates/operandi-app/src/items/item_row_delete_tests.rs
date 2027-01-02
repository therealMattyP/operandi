//! UIC-147 (#3203): the row under the pointer shows an x that deletes its
//! item.
use crate::items_tree::{ItemKey, NAME};
use crate::tests::{box_app, draw, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// A box and three empty meshes, with `picked` of them selected.
fn app(picked: &[usize]) -> (Operandi, Context, Vec<u64>) {
    let mut a = box_app();
    for _ in 0..3 {
        a.run(Command::NewMesh);
    }
    let ids: Vec<u64> = a.editor.scene.items.iter().map(|i| i.id).collect();
    a.run(Command::SelectItems(
        picked.iter().map(|&i| ids[i]).collect(),
    ));
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx, ids)
}

fn key(a: &Operandi, id: u64) -> ItemKey {
    ItemKey::Item(a.scenes.active_tab().id, id)
}

/// Puts the pointer on the row's name and returns where its x shows.
fn hover(a: &mut Operandi, ctx: &Context, id: u64) -> Pos2 {
    let name = a.items_tree.cells[&(key(a, id), NAME)];
    for _ in 0..2 {
        draw(a, ctx, SIZE, vec![Event::PointerMoved(name.center())]);
    }
    let shown: Vec<ItemKey> = a.items_tree.delete_rects.keys().copied().collect();
    assert_eq!(shown, [key(a, id)], "only the row under the pointer");
    let x = a.items_tree.delete_rects[&key(a, id)];
    assert!(name.contains_rect(x), "{x:?} outside {name:?}");
    x.center()
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    let m = Modifiers::NONE;
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![pointer(at, true, m)]);
    draw(a, ctx, SIZE, vec![pointer(at, false, m)]);
    draw(a, ctx, SIZE, vec![]);
}

fn exists(a: &Operandi, id: u64) -> bool {
    a.editor.scene.item(id).is_some()
}

#[test]
fn no_row_shows_an_x_while_the_pointer_is_elsewhere() {
    let (mut a, ctx, ids) = app(&[1]);
    assert!(a.items_tree.delete_rects.is_empty());
    hover(&mut a, &ctx, ids[1]);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(pos2(5., 5.))]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.items_tree.delete_rects.is_empty());
}

#[test]
fn the_x_deletes_its_item_keeps_the_selection_and_undoes() {
    let (mut a, ctx, ids) = app(&[1, 3]);
    let steps = a.editor.history.undo.len();
    let picked = a.editor.scene.picked_items();
    assert_eq!(picked.len(), 2);
    let at = hover(&mut a, &ctx, ids[2]);
    click(&mut a, &ctx, at);
    assert!(!exists(&a, ids[2]), "{}", a.status);
    assert_eq!(a.editor.scene.items.len(), ids.len() - 1);
    assert_eq!(a.editor.scene.picked_items(), picked);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    a.run(Command::Undo);
    assert!(exists(&a, ids[2]), "{}", a.status);
}

#[test]
fn a_selected_rows_x_leaves_the_other_selected_items() {
    let (mut a, ctx, ids) = app(&[1, 2, 3]);
    let at = hover(&mut a, &ctx, ids[2]);
    click(&mut a, &ctx, at);
    assert!(!exists(&a, ids[2]), "{}", a.status);
    assert!(exists(&a, ids[1]) && exists(&a, ids[3]));
}

#[test]
fn a_double_click_deletes_one_item_not_the_next_too() {
    let (mut a, ctx, ids) = app(&[]);
    let at = hover(&mut a, &ctx, ids[1]);
    click(&mut a, &ctx, at);
    assert!(!exists(&a, ids[1]), "{}", a.status);
    // The next row has moved up, its x under the pointer.
    assert!(a.items_tree.delete_rects[&key(&a, ids[2])].contains(at));
    click(&mut a, &ctx, at);
    assert!(exists(&a, ids[2]), "{}", a.status);
}

#[test]
fn a_parents_x_asks_about_its_children_first() {
    let (mut a, ctx, ids) = app(&[1]);
    a.run(Command::ParentToGroupLocator);
    let group = a.editor.scene.selection.item.unwrap();
    a.run(Command::SelectItem(Some(ids[2])));
    draw(&mut a, &ctx, SIZE, vec![]);
    let at = hover(&mut a, &ctx, group);
    click(&mut a, &ctx, at);
    assert!(a.scenes.confirm_delete_children);
    assert!(exists(&a, group) && exists(&a, ids[1]));
}

#[test]
fn the_x_works_while_a_transform_tool_is_on() {
    let (mut a, ctx, ids) = app(&[1]);
    a.run(Command::Mode(Mode::Item));
    a.activate(Tool::Move);
    let at = hover(&mut a, &ctx, ids[2]);
    click(&mut a, &ctx, at);
    assert!(!exists(&a, ids[2]), "{}", a.status);
}
