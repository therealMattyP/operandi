//! Flick scrolling in the tool list (Jason, 2026-12-15): a fast drag that
//! lets go keeps the tools coasting, slowing to a stop or stopping at the
//! end; a slow drag stops where it lets go, and a click still runs a tool.
use crate::tests::{draw, pointer};
use crate::toolbox::Category;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// The shipped Model layout on a long tab (Deform has more tools than fit).
fn long_tab() -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    a.category = Category::Deform;
    frames(&mut a, &ctx, 3);
    (a, ctx)
}

fn frames(a: &mut Operandi, ctx: &Context, n: usize) {
    for _ in 0..n {
        draw(a, ctx, SIZE, vec![]);
    }
}

/// One tool button low in the list's first view, to watch the list move.
fn marker(a: &Operandi) -> String {
    let list = a.toolbox_rects[crate::tool_tab_cycle::DRAWER];
    a.form_rects
        .iter()
        .filter(|(_, r)| list.contains(r.center()) && r.bottom() < list.bottom())
        .max_by(|x, y| x.1.top().total_cmp(&y.1.top()))
        .map(|(k, _)| k.clone())
        .expect("tools in the list")
}

/// How far the list has scrolled, from where `marker` sits now.
fn scrolled(a: &Operandi, marker: &str, home: f32) -> f32 {
    home - a.form_rects[marker].top()
}

/// How far the list can scroll in all: drag a long way slowly first.
fn end_of(a: &mut Operandi, ctx: &Context, marker: &str, home: f32) -> f32 {
    drag_by(a, ctx, 3000., 60, 10);
    let end = scrolled(a, marker, home);
    drag_by(a, ctx, -3000., 60, 10);
    assert!(scrolled(a, marker, home).abs() < 0.5, "back at the top");
    end
}

/// Press in the list, move up by `travel` (down if negative) over `steps`
/// frames (one frame is 1/60 s in the test context), hold still for
/// `hold` frames, and let go.
fn drag_by(a: &mut Operandi, ctx: &Context, travel: f32, steps: usize, hold: usize) {
    let list = a.toolbox_rects[crate::tool_tab_cycle::DRAWER];
    let from = if travel > 0. {
        pos2(list.center().x, list.bottom() - 30.)
    } else {
        pos2(list.center().x, list.top() + 30.)
    };
    let to = from - vec2(0., travel);
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![pointer(from, true, Modifiers::NONE)]);
    for step in 1..=steps {
        let at = from.lerp(to, step as f32 / steps as f32);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    }
    frames(a, ctx, hold);
    draw(a, ctx, SIZE, vec![pointer(to, false, Modifiers::NONE)]);
}

fn setup() -> (Operandi, Context, String, f32) {
    let (a, ctx) = long_tab();
    let m = marker(&a);
    let home = a.form_rects[&m].top();
    (a, ctx, m, home)
}

#[test]
fn a_flick_keeps_the_tools_coasting_then_stops_at_the_end() {
    let (mut a, ctx, m, home) = setup();
    let end = end_of(&mut a, &ctx, &m, home);
    assert!(end > 100., "Deform is a long tab: {end}");
    // 60 points in 4 frames is 900 points a second.
    drag_by(&mut a, &ctx, 60., 4, 0);
    let released = scrolled(&a, &m, home);
    frames(&mut a, &ctx, 3);
    let soon = scrolled(&a, &m, home);
    assert!(soon > released + 10., "coasting: {released} -> {soon}");
    frames(&mut a, &ctx, 120);
    let rest = scrolled(&a, &m, home);
    assert!(
        rest > soon && rest <= end + 0.5,
        "{soon} -> {rest} (end {end})"
    );
    // A hard flick runs to the end and stops there.
    drag_by(&mut a, &ctx, 200., 3, 0);
    frames(&mut a, &ctx, 120);
    assert!((scrolled(&a, &m, home) - end).abs() < 0.5, "at the end");
}

#[test]
fn a_slow_drag_stops_where_it_lets_go() {
    // Jason: a plain drag still feels the same: 1:1 with the pointer, and
    // a drag that stops before letting go stays put.
    let (mut a, ctx, m, home) = setup();
    drag_by(&mut a, &ctx, 80., 8, 10);
    let released = scrolled(&a, &m, home);
    assert!(released > 60., "moved with the pointer: {released}");
    frames(&mut a, &ctx, 30);
    assert_eq!(scrolled(&a, &m, home), released);
}

#[test]
fn a_press_catches_a_coast_without_running_a_tool() {
    let (mut a, ctx, m, home) = setup();
    let status = a.status.clone();
    drag_by(&mut a, &ctx, 40., 4, 0);
    let released = scrolled(&a, &m, home);
    frames(&mut a, &ctx, 2);
    assert!(scrolled(&a, &m, home) > released + 5., "coasting");
    let at = a.toolbox_rects[crate::tool_tab_cycle::DRAWER].center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    let caught = scrolled(&a, &m, home);
    frames(&mut a, &ctx, 20);
    assert_eq!(scrolled(&a, &m, home), caught, "stopped where it was");
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(at, false, Modifiers::NONE)],
    );
    frames(&mut a, &ctx, 2);
    assert_eq!(a.status, status, "the catching press ran nothing");
    assert!(a.editor.session.live.is_none());
}

#[test]
fn a_click_on_a_tool_still_runs_it() {
    // On an empty scene a Deform tool says what it needs: proof it ran.
    let (mut a, ctx, m, _) = setup();
    let status = a.status.clone();
    let at = a.form_rects[&m].center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    for pressed in [true, false] {
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![pointer(at, pressed, Modifiers::NONE)],
        );
    }
    frames(&mut a, &ctx, 2);
    assert_ne!(a.status, status, "the click reached {m}");
}
