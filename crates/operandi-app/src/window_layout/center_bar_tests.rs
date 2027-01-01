//! Jason, 2026-12-31: the tool's instructions stand in a bar of their own
//! between the message line and Command; messages stay in the message line.
use crate::layouts_tests::{data_root, launch};
use crate::tests::{box_app, draw};
use crate::*;

const SIZE: Vec2 = vec2(1600., 1000.);

fn scaling() -> (Operandi, Context) {
    let ctx = Context::default();
    theme::install(&ctx);
    // The shipped layout, which `box_app` lacks.
    let mut a = launch(&data_root(), &ctx);
    a.editor = box_app().editor;
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    a.camera.view = View::Perspective;
    a.activate(Tool::Scale);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

/// The bar and what it says with these `events`.
fn bar(a: &mut Operandi, ctx: &Context, events: Vec<Event>) -> (Rect, String) {
    draw(a, ctx, SIZE, events);
    draw(a, ctx, SIZE, vec![]);
    a.center_bar.drawn.clone().expect("the center bar")
}

/// An axis handle's end that the pointer can grab.
fn handle(a: &Operandi) -> Pos2 {
    let r = a.viewport_rect;
    a.handles(r)
        .into_iter()
        .find(|h| h.0 < 3 && a.handle_hit(h.2, r) == Some(h.0))
        .expect("an axis handle")
        .2
}

#[test]
fn it_says_how_while_a_handle_is_hovered_or_dragged() {
    let (mut a, ctx) = scaling();
    let status = a.status.clone();
    let at = handle(&a);
    let away = a.viewport_rect.left_top() + vec2(60., 200.);
    let (_, idle) = bar(&mut a, &ctx, vec![Event::PointerMoved(away)]);
    assert!(idle.starts_with("Live tool"), "{idle}");
    assert!(idle.contains("drop tool"), "{idle}");
    let (_, hovered) = bar(&mut a, &ctx, vec![Event::PointerMoved(at)]);
    assert!(hovered.starts_with("Drag: scale along"), "{hovered}");
    assert!(hovered.contains("Ctrl-drag: scale all axes"), "{hovered}");
    assert!(hovered.contains("drop tool"), "{hovered}");
    assert_eq!(a.status, status, "the message line keeps its message");
    bar(
        &mut a,
        &ctx,
        vec![Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }],
    );
    let moved = vec![Event::PointerMoved(at + vec2(40., 25.))];
    let (_, dragged) = bar(&mut a, &ctx, moved);
    assert!(a.navigation.is_some(), "dragging");
    assert!(dragged.starts_with("Drag: scale along"), "{dragged}");
}

#[test]
fn the_views_end_above_it_and_the_side_columns_beside_it() {
    let (mut a, ctx) = scaling();
    let (both, _) = bar(&mut a, &ctx, vec![]);
    assert!(a.viewport_rect.bottom() <= both.top() + 0.5);
    let message = a.layouts.message_line_rect.expect("the message line");
    assert!(message.right() <= both.left(), "{message} {both}");
    a.execute("operandi.bar.collapse bar:left on:true");
    a.execute("operandi.bar.collapse bar:right on:true");
    draw(&mut a, &ctx, SIZE, vec![]);
    let (alone, _) = bar(&mut a, &ctx, vec![]);
    assert!(alone.width() > both.width() + 300., "{alone} {both}");
    assert!(a.viewport_rect.bottom() <= alone.top() + 0.5);
}

#[test]
fn every_view_of_a_quad_keeps_clear_of_it() {
    let (mut a, ctx) = scaling();
    a.execute("viewport.maximize");
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let (rect, _) = bar(&mut a, &ctx, vec![]);
    for (view, r) in &a.view_rects {
        assert!(r.bottom() <= rect.top() + 0.5, "view {view}: {r} {rect}");
    }
}

/// Too narrow for its words, the bar still fits between its neighbours.
#[test]
fn a_narrow_window_keeps_it_between_its_neighbours() {
    let (mut a, ctx) = scaling();
    let narrow = vec2(900., 700.);
    for _ in 0..3 {
        draw(&mut a, &ctx, narrow, vec![]);
    }
    let (rect, text) = a.center_bar.drawn.clone().expect("the center bar");
    assert!(!text.is_empty());
    let view = a.viewport_rect;
    assert!(
        (rect.left() - view.left()).abs() < 2. && (rect.right() - view.right()).abs() < 2.,
        "{rect} {view}"
    );
}
