//! #1285: Shift+A (Frame Selection) over the Items list scrolls the list
//! to the selected item instead of framing the views; over a view it
//! frames there as before; over the Shader Tree it shows the selected
//! layer.
use crate::input_devices::frame_panel::FramePanel;
use crate::items::items_tree::ItemKey;
use crate::materials::shading_panel::ShaderKey;
use crate::tests::{box_app, draw, key};
use crate::*;
use operandi_core::shader_tree::NewLayer;

const SIZE: Vec2 = vec2(1440., 900.);

/// A box and `locators` locators, Items mode, drawn twice so the panels
/// have rects.
fn drawn_app(locators: usize) -> (Operandi, Context) {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    for _ in 0..locators {
        a.execute("Add Locator");
    }
    for _ in 0..2 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

/// The Items list's panel rect as last drawn.
fn items_list_rect(ctx: &Context) -> Rect {
    let (_, rects) = ctx
        .data(|d| d.get_temp::<(u64, Vec<Rect>)>(Id::new("items-list-key-rects")))
        .expect("the Items list was drawn");
    rects[0]
}

fn shift_a(pressed: bool) -> Event {
    Event::Key {
        key: Key::A,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::SHIFT,
    }
}

/// Moves the pointer to `at`, presses Shift+A there, and draws three more
/// frames: the list asks for the scroll while drawing the row, the scroll
/// area moves at the end of that frame, and the next one lays out there.
fn press_shift_a_at(a: &mut Operandi, ctx: &Context, at: Pos2) {
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at), shift_a(true)]);
    let _ = draw(a, ctx, SIZE, vec![shift_a(false)]);
    for _ in 0..2 {
        let _ = draw(a, ctx, SIZE, vec![]);
    }
}

/// The selected item's row rect in the Items list, as last drawn.
fn row_rect(a: &Operandi, item: u64) -> Rect {
    a.items_tree
        .rects
        .iter()
        .find(|(k, _)| matches!(k, ItemKey::Item(_, id) if *id == item))
        .map(|(_, r)| *r)
        .expect("the item has a row")
}

fn camera_state(a: &Operandi) -> String {
    format!("{:?}", a.camera)
}

#[test]
fn shift_a_over_the_items_list_scrolls_to_the_item_and_keeps_the_view() {
    let (mut a, ctx) = drawn_app(80);
    let item = a.editor.scene.selection.item.expect("the newest locator");
    let list = items_list_rect(&ctx);
    assert!(
        !list.contains_rect(row_rect(&a, item)),
        "the newest of 80 locators starts below the visible rows"
    );
    let camera = camera_state(&a);
    press_shift_a_at(&mut a, &ctx, list.center());
    assert_eq!(camera_state(&a), camera, "the view did not move");
    assert!(a.items_tree.scroll_to.is_none(), "the scroll was taken");
    assert!(
        items_list_rect(&ctx).contains_rect(row_rect(&a, item)),
        "{:?} shows in {list:?}: {}",
        row_rect(&a, item),
        a.status
    );
}

#[test]
fn f_over_the_items_list_reveals_the_selected_item_in_every_mode() {
    for mode in [Mode::Polygon, Mode::Vertex, Mode::Edge, Mode::Item] {
        let (mut a, ctx) = drawn_app(80);
        let item = a.editor.scene.selection.item.expect("the newest locator");
        let parent = a.editor.scene.items[a.editor.scene.items.len() - 2].id;
        a.editor.scene.items.last_mut().unwrap().parent = Some(parent);
        a.collapsed_items.insert(parent);
        a.run(Command::Mode(mode));
        assert_eq!(a.editor.scene.selection.item, Some(item));
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
        let list = items_list_rect(&ctx);
        let camera = camera_state(&a);
        let _ = draw(
            &mut a,
            &ctx,
            SIZE,
            vec![Event::PointerMoved(list.center()), key(Key::F)],
        );
        for _ in 0..3 {
            let _ = draw(&mut a, &ctx, SIZE, vec![]);
        }
        assert_eq!(camera_state(&a), camera, "{mode:?}: the view did not move");
        assert!(
            !a.collapsed_items.contains(&parent),
            "{mode:?}: F opens the parent"
        );
        assert!(
            items_list_rect(&ctx).contains_rect(row_rect(&a, item)),
            "{mode:?}: F scrolls the item into view"
        );
    }
}

#[test]
fn shift_a_over_a_view_still_frames_the_view() {
    let (mut a, ctx) = drawn_app(1);
    let camera = camera_state(&a);
    let at = a.viewport_rect.center();
    press_shift_a_at(&mut a, &ctx, at);
    assert_eq!(a.frame_panel, FramePanel::Views);
    assert_ne!(camera_state(&a), camera, "the view framed the locator");
}

#[test]
fn the_items_list_opens_the_parents_of_the_selected_item() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let parent = a.editor.scene.items[0].id;
    a.execute("Add Locator");
    let child = a.editor.scene.selection.item.expect("the locator");
    a.editor
        .scene
        .items
        .iter_mut()
        .find(|i| i.id == child)
        .unwrap()
        .parent = Some(parent);
    a.collapsed_items.insert(parent);
    a.frame_panel = FramePanel::ItemsList;
    a.frame(true);
    assert!(!a.collapsed_items.contains(&parent), "the parent opened");
    assert!(matches!(a.items_tree.scroll_to, Some(ItemKey::Item(_, id)) if id == child));
}

#[test]
fn the_shader_tree_opens_and_scrolls_to_the_selected_layer() {
    use operandi_core::ShaderTreeEdit;
    let mut a = box_app();
    // A material inside a group, the group collapsed.
    let parent = a.editor.scene.shader_tree.next_id;
    a.run(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::Group,
        selected: None,
    }));
    let layer = a.editor.scene.shader_tree.next_id;
    a.run(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::Material,
        selected: Some(parent),
    }));
    a.shading.collapsed_for_test(parent);
    a.shading.selected = vec![layer];
    let camera = camera_state(&a);
    a.frame_panel = FramePanel::ShaderTree;
    a.frame(true);
    assert!(!a.shading.is_collapsed(parent), "the parent opened");
    assert_eq!(a.shading.tree.scroll_to, Some(ShaderKey::Layer(layer)));
    assert_eq!(camera_state(&a), camera, "the view did not move");
}

#[test]
fn frame_all_over_a_list_still_frames_the_views() {
    let mut a = box_app();
    a.frame_panel = FramePanel::ItemsList;
    let camera = camera_state(&a);
    a.frame(false);
    assert!(a.items_tree.scroll_to.is_none());
    assert_ne!(camera_state(&a), camera, "A framed the views");
}
