//! Dragging a toolbox popover by its title strip: the distance it is
//! remembered at (popover_offset.rs), and the strip's buttons, which take
//! clicks but never a drag (popup_title.rs). Jason, 2026-12-24.
use crate::form_editor::dynamic::{OPEN_LINE, SHIPPED};
use crate::layouts_tests::{SIZE, data_root, frames, launch};
use crate::tests::{draw, pointer};
use crate::window_layout::toolbox_edit::EDIT_PENCIL;
use crate::*;
use std::path::Path;

const START: Pos2 = pos2(400., 100.);

fn open_at(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    a.execute(OPEN_LINE);
    frames(a, ctx, 2);
}

fn app(root: &Path) -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = launch(root, &ctx);
    frames(&mut a, &ctx, 2);
    open_at(&mut a, &ctx, START);
    (a, ctx)
}

fn rect(a: &Operandi) -> Rect {
    let open = a.panel_popovers.active.as_ref().expect("open");
    open.rect.expect("drawn")
}

fn pinned(a: &Operandi) -> bool {
    a.panel_popovers.active.as_ref().is_some_and(|p| p.pinned)
}

fn close(now: Vec2, want: Vec2) {
    assert!((now - want).length() < 2., "{now:?}, not {want:?}");
}

/// Press at `from`, move through `stops` and let go at the last.
fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, stops: &[Vec2]) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![pointer(from, true, Modifiers::NONE)]);
    for stop in stops {
        draw(a, ctx, SIZE, vec![Event::PointerMoved(from + *stop)]);
    }
    let end = from + *stops.last().unwrap();
    draw(a, ctx, SIZE, vec![pointer(end, false, Modifiers::NONE)]);
    frames(a, ctx, 2);
}

/// The middle of the title strip.
fn strip(a: &Operandi) -> Pos2 {
    let r = rect(a);
    pos2(r.left() + 45., r.top() + 16.)
}

fn pencil(a: &Operandi) -> Pos2 {
    a.toolbox_rects[EDIT_PENCIL].center()
}

/// The pin circle, as far from the right as the pencil is from the left.
fn circle(a: &Operandi) -> Pos2 {
    let (r, p) = (rect(a), pencil(a));
    pos2(r.right() - (p.x - r.left()), p.y)
}

/// Dragged away, it opens that far from the pointer next time, also after
/// a restart.
#[test]
fn it_opens_as_far_away_as_it_was_dragged() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    let usual = rect(&a).min - START;
    let from = strip(&a);
    drag(&mut a, &ctx, from, &[vec2(30., 20.), vec2(120., 60.)]);
    let want = usual + vec2(120., 60.);
    close(rect(&a).min - START, want);
    a.execute(OPEN_LINE);
    let next = pos2(600., 200.);
    open_at(&mut a, &ctx, next);
    close(rect(&a).min - next, want);
    let (a, _ctx) = app(&root);
    close(rect(&a).min - START, want);
}

/// Near the window's edge it stays on screen for that once, and the
/// distance it remembers is the dragged one.
#[test]
fn the_window_edge_doesnt_change_the_distance() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    let from = strip(&a);
    drag(&mut a, &ctx, from, &[vec2(30., 20.), vec2(120., 60.)]);
    let want = rect(&a).min - START;
    a.execute(OPEN_LINE);
    open_at(&mut a, &ctx, pos2(SIZE.x - 20., SIZE.y - 20.));
    assert!(rect(&a).right() <= SIZE.x + 1. && rect(&a).bottom() <= SIZE.y + 1.);
    a.execute(OPEN_LINE);
    open_at(&mut a, &ctx, START);
    close(rect(&a).min - START, want);
}

/// Pinned with its circle first, a drag only puts it somewhere to stay.
#[test]
fn moving_a_pinned_one_isnt_remembered() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    let usual = rect(&a).min - START;
    let at = circle(&a);
    drag(&mut a, &ctx, at, &[Vec2::ZERO]);
    assert!(pinned(&a));
    let from = strip(&a);
    drag(&mut a, &ctx, from, &[vec2(30., 20.), vec2(120., 60.)]);
    close(rect(&a).min - START, usual + vec2(120., 60.));
    a.execute(OPEN_LINE);
    open_at(&mut a, &ctx, START);
    close(rect(&a).min - START, usual);
}

/// A press on the pencil that drags moves the toolbox and never starts
/// editing, even when it is let go back where it began.
#[test]
fn dragging_from_the_pencil_only_moves_it() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    let before = rect(&a).min;
    let from = pencil(&a);
    drag(&mut a, &ctx, from, &[vec2(20., 10.), vec2(60., 40.)]);
    close(rect(&a).min - before, vec2(60., 40.));
    assert!(a.workbench.editing.is_none(), "still not editing");
    let before = rect(&a).min;
    let from = pencil(&a);
    drag(&mut a, &ctx, from, &[vec2(40., 20.), Vec2::ZERO]);
    close(rect(&a).min - before, Vec2::ZERO);
    assert!(a.workbench.editing.is_none(), "nor back where it began");
}

/// A slightly shaky click on the pencil is a click: it edits when the
/// button comes up, and moves nothing.
#[test]
fn a_shaky_click_on_the_pencil_edits() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    let before = rect(&a).min;
    let at = pencil(&a);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    let down = pointer(at, true, Modifiers::NONE);
    draw(&mut a, &ctx, SIZE, vec![down]);
    let end = at + vec2(2., 2.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(end)]);
    assert!(a.workbench.editing.is_none(), "not on the press");
    let up = pointer(end, false, Modifiers::NONE);
    draw(&mut a, &ctx, SIZE, vec![up]);
    frames(&mut a, &ctx, 2);
    assert_eq!(a.workbench.editing.as_deref(), Some(SHIPPED));
    close(rect(&a).min - before, Vec2::ZERO);
}

/// The pin circle likewise: a drag from it moves the toolbox and doesn't
/// close it, and a shaky click pins it.
#[test]
fn the_pin_circle_takes_clicks_not_drags() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    let at = circle(&a);
    drag(&mut a, &ctx, at, &[vec2(2., 2.)]);
    assert!(pinned(&a), "pinned, not pinned and closed");
    let before = rect(&a).min;
    let from = circle(&a);
    drag(&mut a, &ctx, from, &[vec2(20., 10.), vec2(60., 40.)]);
    close(rect(&a).min - before, vec2(60., 40.));
    assert!(pinned(&a), "a drag doesn't close it");
}
