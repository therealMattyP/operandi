//! The selection mode pointers: which one a 3D view shows, and what wins
//! over them.
use super::*;
use crate::input_devices::mode_pointer::ModePointer;
use crate::tests::{box_app, draw};
use eframe::egui::CursorIcon;

const SIZE: Vec2 = vec2(1440., 900.);
/// The middle of the view's header buttons, below its top edge.
const HEADER_ROW: f32 = 12.;
/// How finely the header row is searched for a button.
const HEADER_STEP: f32 = 20.;

/// The box app in `mode`, drawn once so its view has a place.
fn app(mode: Mode, ctx: &Context) -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(mode));
    draw(&mut a, ctx, SIZE, vec![]);
    a
}

/// The system pointer with the mouse resting at `at`.
fn icon_at(a: &mut Operandi, ctx: &Context, at: Pos2) -> CursorIcon {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![]).platform_output.cursor_icon
}

#[test]
fn component_modes_show_a_crosshair_and_item_modes_the_arrow() {
    for (mode, pointer) in [
        (Mode::Vertex, Some(ModePointer::Vertex)),
        (Mode::Edge, Some(ModePointer::Edge)),
        (Mode::Polygon, Some(ModePointer::Polygon)),
        (Mode::Item, None),
        (Mode::Center, None),
        (Mode::Pivot, None),
    ] {
        let ctx = Context::default();
        let mut a = app(mode, &ctx);
        assert_eq!(a.selection_mode_pointer(), pointer, "{mode:?}");
        let at = a.viewport_rect.center();
        let icon = if pointer.is_some() {
            CursorIcon::Crosshair
        } else {
            CursorIcon::Default
        };
        assert_eq!(icon_at(&mut a, &ctx, at), icon, "{mode:?}");
    }
}

/// A mode key changes the pointer at once, the mouse still.
#[test]
fn switching_mode_changes_the_pointer_without_moving_the_mouse() {
    let ctx = Context::default();
    let mut a = app(Mode::Item, &ctx);
    let at = a.viewport_rect.center();
    assert_eq!(icon_at(&mut a, &ctx, at), CursorIcon::Default);
    a.run(Command::Mode(Mode::Edge));
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(out.platform_output.cursor_icon, CursorIcon::Crosshair);
}

#[test]
fn outside_the_view_the_arrow_stays() {
    let ctx = Context::default();
    let mut a = app(Mode::Vertex, &ctx);
    let below = pos2(a.viewport_rect.center().x, SIZE.y - 2.);
    assert!(!a.viewport_rect.contains(below));
    assert_ne!(icon_at(&mut a, &ctx, below), CursorIcon::Crosshair);
}

/// The buttons along the view's top edge are clicked, not picked through.
#[test]
fn a_button_over_the_view_shows_the_arrow() {
    let ctx = Context::default();
    let mut a = app(Mode::Polygon, &ctx);
    let r = a.viewport_rect;
    let mut arrows = 0;
    let mut x = r.left() + 4.;
    while x < r.center().x {
        let at = pos2(x, r.top() + HEADER_ROW);
        arrows += usize::from(icon_at(&mut a, &ctx, at) != CursorIcon::Crosshair);
        x += HEADER_STEP;
    }
    assert!(arrows > 0, "no header button showed the arrow");
    assert_eq!(icon_at(&mut a, &ctx, r.center()), CursorIcon::Crosshair);
}

/// A tool turns the mode's pointer off; dropping it brings the crosshair
/// back at once (MPT-11). Materials has its own mark (MPT-02).
#[test]
fn dropping_a_tool_brings_the_crosshair_back_and_materials_has_its_own_mark() {
    let ctx = Context::default();
    let mut a = app(Mode::Polygon, &ctx);
    a.execute("Move");
    assert!(a.any_tool_on());
    assert_eq!(a.selection_mode_pointer(), None);
    a.execute("Drop");
    assert_eq!(a.selection_mode_pointer(), Some(ModePointer::Polygon));
    a.toggle_tag_mode(false);
    assert!(a.tag_mode_active());
    assert_eq!(a.selection_mode_pointer(), Some(ModePointer::Material));
}

/// NC-29: the navigation pointer wins while its keys are held or its drag
/// runs; a selection drag keeps the crosshair.
#[test]
fn navigation_wins_and_a_selection_drag_keeps_the_crosshair() {
    let ctx = Context::default();
    let mut a = app(Mode::Vertex, &ctx);
    let at = a.viewport_rect.center();
    a.navigation = Some(input::Navigation {
        kind: input::GestureKind::Navigate(input::NavigationKind::Pan),
        start: at,
        last: at,
        modifiers: Modifiers::NONE,
        button: PointerButton::Primary,
    });
    assert_eq!(icon_at(&mut a, &ctx, at), CursorIcon::Move);
    a.navigation = None;
    let held = |pressed| Event::PointerButton {
        pos: at,
        pressed,
        modifiers: Modifiers::NONE,
        button: PointerButton::Secondary,
    };
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![held(true)]);
    let to = at + vec2(40., 30.);
    let out = draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
    assert!(matches!(
        a.navigation.as_ref().map(|g| &g.kind),
        Some(input::GestureKind::Lasso(..))
    ));
    assert_eq!(out.platform_output.cursor_icon, CursorIcon::Crosshair);
}

fn left(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        pressed,
        modifiers: Modifiers::NONE,
        button: PointerButton::Primary,
    }
}

/// The pointer the frame after `event`.
fn icon_after(a: &mut Operandi, ctx: &Context, event: Event) -> CursorIcon {
    draw(a, ctx, SIZE, vec![event]);
    draw(a, ctx, SIZE, vec![]).platform_output.cursor_icon
}

/// MPT-08..10: with Move on, in every mode, the tool pointer in empty space,
/// the arrow on a handle, and no pointer from the press to the release.
#[test]
fn a_tool_shows_its_pointer_the_arrow_on_handles_and_hides_while_pressed() {
    for mode in [
        Mode::Vertex,
        Mode::Edge,
        Mode::Polygon,
        Mode::Item,
        Mode::Center,
        Mode::Pivot,
    ] {
        let ctx = Context::default();
        let mut a = app(mode, &ctx);
        a.execute("Move");
        draw(&mut a, &ctx, SIZE, vec![]);
        assert!(a.editor.session.live.is_some(), "{mode:?}");
        let r = a.viewport_rect;
        let empty = r.left_center() + vec2(60., 60.);
        assert!(!a.on_a_tool_handle(empty, r));
        assert_eq!(icon_at(&mut a, &ctx, empty), CursorIcon::Crosshair);
        // On the arrows, but clear of the centre square.
        let (_, _, tip, _) = a.handles(r)[0].clone();
        assert!(a.on_a_tool_handle(tip, r), "{mode:?}");
        assert_eq!(icon_at(&mut a, &ctx, tip), CursorIcon::Default);

        // Hidden at the press, before the mouse moves, and through the drag.
        let to = tip + vec2(40., 10.);
        for event in [left(tip, true), Event::PointerMoved(to)] {
            assert_eq!(icon_after(&mut a, &ctx, event), CursorIcon::None);
        }
        let out = icon_after(&mut a, &ctx, left(to, false));
        assert_ne!(out, CursorIcon::None, "{mode:?}: back at the release");
        assert_eq!(icon_at(&mut a, &ctx, empty), CursorIcon::Crosshair);
        // The same for a click in empty space.
        let pressed = icon_after(&mut a, &ctx, left(empty, true));
        assert_eq!(pressed, CursorIcon::None, "{mode:?}");
        let released = icon_after(&mut a, &ctx, left(empty, false));
        assert_ne!(released, CursorIcon::None, "{mode:?}");
    }
}

/// MPT-08, MPT-10: a sculpt brush has the tool pointer too, hidden during a
/// stroke, and it's back after it.
#[test]
fn a_sculpt_brush_shows_the_tool_pointer_and_hides_it_during_a_stroke() {
    let ctx = Context::default();
    let mut a = app(Mode::Polygon, &ctx);
    a.sculpt.brush = Some(operandi_core::sculpt::SculptBrush::Push);
    let on_mesh = a.viewport_rect.center();
    assert_eq!(icon_at(&mut a, &ctx, on_mesh), CursorIcon::Crosshair);
    let pressed = icon_after(&mut a, &ctx, left(on_mesh, true));
    assert!(a.sculpt.stroke.is_some());
    assert_eq!(pressed, CursorIcon::None);
    let released = icon_after(&mut a, &ctx, left(on_mesh, false));
    assert_eq!(released, CursorIcon::Crosshair);
}

/// MPT-17: the Pen shows the arrow over a point it has placed.
#[test]
fn the_pen_shows_the_arrow_over_a_placed_point() {
    let ctx = Context::default();
    let mut a = app(Mode::Polygon, &ctx);
    a.editor.dispatch(Command::PenStart).unwrap();
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.editor.session.pen_draft.is_some());
    let point = a.viewport_rect.center() + vec2(-150., 90.);
    assert_eq!(icon_at(&mut a, &ctx, point), CursorIcon::Crosshair);
    let pressed = icon_after(&mut a, &ctx, left(point, true));
    assert_eq!(pressed, CursorIcon::None);
    let released = icon_after(&mut a, &ctx, left(point, false));
    assert_eq!(released, CursorIcon::Default);
    let beside = point + vec2(40., 0.);
    assert_eq!(icon_at(&mut a, &ctx, beside), CursorIcon::Crosshair);
}
