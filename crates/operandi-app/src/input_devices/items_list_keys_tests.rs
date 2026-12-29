//! Panel keys (#504 follow-up, Jason 2026-12-04): over the Items list L
//! adds a locator in every selection mode; over a view L keeps its
//! app-wide job (Select Loop in the component modes, Add Locator in Items
//! mode).
use crate::input_devices::input;
use crate::tests::{box_app, draw, key};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// An app and context after a couple of frames, so the panels have rects.
fn drawn_app(mode: Mode) -> (Operandi, Context) {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    a.run(Command::Mode(mode));
    for _ in 0..2 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

/// A point inside the Items list as last drawn.
fn items_list_point(ctx: &Context) -> Pos2 {
    let (_, rects) = ctx
        .data(|d| d.get_temp::<(u64, Vec<Rect>)>(Id::new("items-list-key-rects")))
        .expect("the Items list was drawn");
    rects[0].center()
}

/// Moves the pointer to `at`, then presses L there.
fn press_l_at(a: &mut Operandi, ctx: &Context, at: Pos2) {
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at), key(Key::L)]);
    let release = Event::Key {
        key: Key::L,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let _ = draw(a, ctx, SIZE, vec![release]);
}

fn item_count(a: &Operandi) -> usize {
    a.editor.scene.items.len()
}

#[test]
fn l_over_the_items_list_adds_a_locator_in_every_mode() {
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon, Mode::Item] {
        let (mut a, ctx) = drawn_app(mode);
        let before = item_count(&a);
        let at = items_list_point(&ctx);
        press_l_at(&mut a, &ctx, at);
        assert_eq!(item_count(&a), before + 1, "{mode:?}: {}", a.status);
        // One undo step, like the Items-mode key.
        a.execute("app.undo");
        assert_eq!(item_count(&a), before, "{mode:?} undo");
    }
}

#[test]
fn l_over_the_view_keeps_select_loop_in_component_modes() {
    let (mut a, ctx) = drawn_app(Mode::Edge);
    let before = item_count(&a);
    let at = a.viewport_rect.center();
    press_l_at(&mut a, &ctx, at);
    assert_eq!(item_count(&a), before, "{}", a.status);
    assert!(
        !a.status.contains("conflict"),
        "L over the view is not a clash: {}",
        a.status
    );
    // Items mode over the view: L still adds a locator (KD-03).
    a.run(Command::Mode(Mode::Item));
    press_l_at(&mut a, &ctx, at);
    assert_eq!(item_count(&a), before + 1, "{}", a.status);
}

#[test]
fn a_focused_items_list_takes_l_with_the_pointer_off_the_views() {
    let (mut a, ctx) = drawn_app(Mode::Polygon);
    a.scene_focus_tab = Some(crate::panel_registry::PanelKind::Items);
    ctx.memory_mut(|m| m.request_focus(Id::new("scene-list-focus")));
    let before = item_count(&a);
    // Off every view and panel: the top-left corner of the menu bar row.
    press_l_at(&mut a, &ctx, pos2(SIZE.x - 2., 2.));
    assert_eq!(item_count(&a), before + 1, "{}", a.status);
}

#[test]
fn the_panel_key_never_clashes_with_app_wide_keys() {
    use crate::input_devices::keymap::{Panel, default_extra_keys};
    let extras = default_extra_keys();
    let l = extras
        .iter()
        .find(|b| b.chord == "L" && b.scope.panel == Panel::ItemsList)
        .expect("the factory's Items list L");
    assert_eq!(l.command, "Add Locator");
    let rows = input::default_bindings();
    assert!(crate::input_map_editor::clashes_with(&rows, &extras, l).is_empty());
    assert!(crate::input_map_editor::warnings(&rows, &extras).is_empty());
    // The Input Map says where it works.
    let words = crate::settings::input_map_extra_keys::scope_words(&l.scope);
    assert_eq!(words, "Over the Items list · any mode · no active tool");
}

/// Presses Ctrl+D (the real Control key on every platform, #1990) with
/// the pointer at `at`.
fn press_ctrl_d_at(a: &mut Operandi, ctx: &Context, at: Pos2) {
    let event = |pressed| Event::Key {
        key: Key::D,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::CTRL,
    };
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at), event(true)]);
    let _ = draw(a, ctx, SIZE, vec![event(false)]);
}

/// #1990 (Jason, 2026-12-22): with no tool active, Ctrl+D duplicates the
/// selected item over the Items list in every mode, and in Items mode
/// anywhere; over the view in a component mode it does nothing.
#[test]
fn ctrl_d_duplicates_over_the_items_list_or_in_items_mode() {
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon, Mode::Item] {
        let (mut a, ctx) = drawn_app(mode);
        let before = item_count(&a);
        let view = a.viewport_rect.center();
        press_ctrl_d_at(&mut a, &ctx, view);
        let over_view = usize::from(mode == Mode::Item);
        assert_eq!(item_count(&a), before + over_view, "{mode:?} over the view");
        assert!(!a.status.contains("conflict"), "{mode:?}: {}", a.status);
        let list = items_list_point(&ctx);
        press_ctrl_d_at(&mut a, &ctx, list);
        assert_eq!(
            item_count(&a),
            before + over_view + 1,
            "{mode:?} over the list: {}",
            a.status
        );
    }
}

#[test]
fn ctrl_d_resets_a_live_tool_over_the_items_list_and_the_view() {
    for over_list in [true, false] {
        let (mut a, ctx) = drawn_app(Mode::Polygon);
        a.editor.scene.selection.faces = vec![0].into();
        a.activate(Tool::Move);
        let moved = Parameters {
            delta: DVec3::new(0., 1., 0.),
            ..a.editor.session.live.as_ref().unwrap().params.clone()
        };
        a.run(Command::Preview(moved));
        let before = item_count(&a);
        let at = if over_list {
            items_list_point(&ctx)
        } else {
            a.viewport_rect.center()
        };
        press_ctrl_d_at(&mut a, &ctx, at);
        assert_eq!(item_count(&a), before, "{}", a.status);
        let live = a.editor.session.live.as_ref().expect("the tool stays");
        assert_eq!(
            live.params.delta,
            DVec3::ZERO,
            "over list {over_list}: {}",
            a.status
        );
    }
}

#[test]
fn cmd_d_no_longer_resets_or_duplicates_on_a_mac() {
    if !cfg!(target_os = "macos") {
        return;
    }
    let (mut a, ctx) = drawn_app(Mode::Item);
    let before = item_count(&a);
    let event = Event::Key {
        key: Key::D,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: crate::tests::PLATFORM_CMD,
    };
    let at = items_list_point(&ctx);
    let _ = draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at), event]);
    assert_eq!(item_count(&a), before, "{}", a.status);
}

/// Shift+1 to 9 and 0 over the Items list pick its first ten meshes
/// (shortcut audit 2026-12-22); over the view they do nothing.
#[test]
fn shift_and_a_digit_over_the_items_list_picks_a_mesh() {
    let (mut a, ctx) = drawn_app(Mode::Item);
    a.run(Command::NewMesh);
    let meshes: Vec<u64> = a
        .editor
        .scene
        .tree_order()
        .into_iter()
        .filter(|&id| a.editor.scene.item(id).unwrap().is_mesh())
        .collect();
    let press = |a: &mut Operandi, digit: Key, at: Pos2| {
        let _ = draw(a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
        // The main row's digit, as the window reports it.
        a.native_numbers = vec![native::NumberKey {
            digit: input::physical_digit(digit).unwrap(),
            keypad: false,
            pressed: true,
        }];
        let event = |pressed| Event::Key {
            key: digit,
            physical_key: Some(digit),
            pressed,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        };
        let _ = draw(a, &ctx, SIZE, vec![event(true)]);
        a.native_numbers.clear();
        let _ = draw(a, &ctx, SIZE, vec![event(false)]);
    };
    let (list, view) = (items_list_point(&ctx), a.viewport_rect.center());
    press(&mut a, Key::Num1, view);
    assert_eq!(a.editor.scene.selected_items(), [meshes[1]]);
    press(&mut a, Key::Num1, list);
    assert_eq!(a.editor.scene.selected_items(), [meshes[0]], "{}", a.status);
    press(&mut a, Key::Num2, list);
    assert_eq!(a.editor.scene.selected_items(), [meshes[1]], "{}", a.status);
}
