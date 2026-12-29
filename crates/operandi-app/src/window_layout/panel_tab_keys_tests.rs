//! Ctrl+Shift+Home, End, Page Up and Page Down over a panel (measured
//! 2026-12-22, panel_tab_keys.rs).
use crate::floating::Panel;
use crate::panel_dot::{DockTarget, Dot, Over, Zone};
use crate::tests::{box_app, draw};
use crate::*;
use egui_tiles::{Container, Tile};
use operandi_layout::Pane;

const SIZE: Vec2 = vec2(1440., 900.);
const CTRL_SHIFT: Modifiers = Modifiers {
    ctrl: true,
    shift: true,
    ..Modifiers::NONE
};

fn drawn_app() -> (Operandi, Context) {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    for _ in 0..3 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

fn press(a: &mut Operandi, ctx: &Context, over: Pos2, key: Key) {
    let event = |pressed| Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers: CTRL_SHIFT,
    };
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(over)]);
    let _ = draw(a, ctx, SIZE, vec![event(true)]);
    let _ = draw(a, ctx, SIZE, vec![event(false)]);
}

fn panel_center(a: &Operandi, panel: Panel) -> Pos2 {
    if !a.layouts.mixed_dock {
        return a.side_panel_rects[&panel.pane()].center();
    }
    let tiles = &a.views.main.tiles;
    let id = tiles.find_pane(&panel.pane()).unwrap();
    tiles.rect(id).unwrap().center()
}

#[test]
fn the_keys_switch_the_tabs_of_the_list_under_the_pointer() {
    let (mut a, ctx) = drawn_app();
    let over = panel_center(&a, Panel::Items);
    let last = a.upper_frame.tabs.len() - 1;
    assert!(last >= 2, "the test needs three tabs");
    let lower = a.lower_frame.active;
    let undo = a.editor.scene.clone();
    a.upper_frame.active = 0;
    for (key, expected) in [
        (Key::PageUp, 1),
        (Key::PageDown, 0),
        // Both ends wrap.
        (Key::PageDown, last),
        (Key::PageUp, 0),
        (Key::End, last),
        (Key::Home, 0),
    ] {
        press(&mut a, &ctx, over, key);
        assert_eq!(a.upper_frame.active, expected, "{key:?}: {}", a.status);
    }
    assert_eq!(a.lower_frame.active, lower, "the other panel keeps its tab");
    assert_eq!(a.editor.scene, undo, "layout, not scene");
}

#[test]
fn over_a_view_they_switch_the_views_own_tabs() {
    let (mut a, ctx) = drawn_app();
    let front = a.upper_frame.active;
    // One view alone: nothing to switch, and the lists keep their tabs.
    let view = a.viewport_rect.center();
    press(&mut a, &ctx, view, Key::PageUp);
    assert_eq!(a.upper_frame.active, front);
    assert!(a.status.contains("more than one tab"), "{}", a.status);

    a.drop_for_test(
        Dot::ToolProperties,
        Over::Dock(DockTarget::Compass(Dot::View(0), Zone::Center)),
    );
    for _ in 0..3 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    let group = a.views.dock_slot(Pane::ToolProperties).unwrap();
    let tabs = |a: &Operandi| match a.views.main.tiles.get(group) {
        Some(Tile::Container(Container::Tabs(tabs))) => {
            (tabs.children.clone(), tabs.active.unwrap())
        }
        other => panic!("expected tabs, found {other:?}"),
    };
    let over = a.views.main.tiles.rect(group).unwrap().center();
    let (children, _) = tabs(&a);
    assert_eq!(children.len(), 2);
    press(&mut a, &ctx, over, Key::Home);
    assert_eq!(tabs(&a).1, children[0], "{}", a.status);
    press(&mut a, &ctx, over, Key::PageUp);
    assert_eq!(tabs(&a).1, children[1], "{}", a.status);
    press(&mut a, &ctx, over, Key::PageUp);
    assert_eq!(tabs(&a).1, children[0], "{}", a.status);
    press(&mut a, &ctx, over, Key::End);
    assert_eq!(tabs(&a).1, children[1], "{}", a.status);
}

/// The keypad picks Poly Haul's mode while the tool is active, and only
/// then; the mode is all it changes (measured 2026-12-22).
#[test]
fn the_keypad_picks_poly_hauls_mode() {
    use operandi_core::PolyHaulMode;
    let (mut a, ctx) = drawn_app();
    a.run(Command::Mode(Mode::Polygon));
    a.execute("Select All");
    let keypad = |a: &mut Operandi, digit: u8, key: Key| {
        let over = a.viewport_rect.center();
        let _ = draw(a, &ctx, SIZE, vec![Event::PointerMoved(over)]);
        a.native_numbers = vec![native::NumberKey {
            digit,
            keypad: true,
            pressed: true,
        }];
        let event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let _ = draw(a, &ctx, SIZE, vec![event(true)]);
        a.native_numbers.clear();
        let _ = draw(a, &ctx, SIZE, vec![event(false)]);
    };
    a.execute("Poly Haul");
    let before = a.editor.scene.active().unwrap().mesh.clone();
    let view = a.camera.view;
    for (digit, key, mode) in [
        (1, Key::Num1, PolyHaulMode::Extrude),
        (2, Key::Num2, PolyHaulMode::Split),
        (4, Key::Num4, PolyHaulMode::Scale),
        (5, Key::Num5, PolyHaulMode::Bevel),
        (0, Key::Num0, PolyHaulMode::Offset),
    ] {
        keypad(&mut a, digit, key);
        let live = a.editor.session.live.as_ref().expect("the tool stays on");
        assert_eq!(live.params.poly_haul_mode, mode, "{}", a.status);
    }
    assert_eq!(a.camera.view, view);
    assert_eq!(a.editor.scene.active().unwrap().mesh, before);
    // Tool off: 1 is Top View again (or its opposite, from Top).
    a.execute("Drop");
    keypad(&mut a, 1, Key::Num1);
    assert_ne!(a.camera.view, view, "{}", a.status);
}
