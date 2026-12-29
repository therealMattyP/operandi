//! Tool Bar Scroll Bars (Jason, 2026-12-19): a preference, off by default,
//! that gives the tool bar's tool lists a scroll bar. Off, nothing
//! changes; on, the bar has room of its own beside the tools and can be
//! dragged, and the wheel, drag and flick still work.
use crate::tests::{draw, pointer};
use crate::toolbox::Category;
use crate::window_layout::toolbar_scroll_bars as bars;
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

fn list(a: &Operandi) -> Rect {
    a.toolbox_rects[crate::tool_tab_cycle::DRAWER]
}

/// The tool buttons drawn inside the list.
fn buttons(a: &Operandi) -> Vec<(String, Rect)> {
    let list = list(a);
    a.form_rects
        .iter()
        .filter(|(_, r)| list.contains(r.center()))
        .map(|(k, r)| (k.clone(), *r))
        .collect()
}

fn turn_on(a: &mut Operandi, ctx: &Context) {
    a.execute("pref.value ui.toolbar_scroll_bars true");
    assert!(a.ui_preferences.toolbar_scroll_bars, "{}", a.status);
    frames(a, ctx, 3);
}

#[test]
fn off_by_default_and_older_files_read_off() {
    let d = crate::ui_preferences::UiPreferences::default();
    assert!(!d.toolbar_scroll_bars, "Jason: off by default");
    let old: crate::ui_preferences::UiPreferences =
        serde_json::from_str(r#"{"version":1}"#).unwrap();
    assert!(!old.toolbar_scroll_bars);
    let (a, _) = long_tab();
    assert!(!bars::on());
    assert_eq!(bars::room(), 0.);
    let list = list(&a);
    assert_eq!(bars::tools_rect(list), list, "no gutter when off");
}

#[test]
fn on_the_tools_stay_clear_of_the_bar() {
    let (mut a, ctx) = long_tab();
    let widest_off = buttons(&a)
        .iter()
        .map(|(_, r)| r.right())
        .fold(f32::MIN, f32::max);
    turn_on(&mut a, &ctx);
    let list = list(&a);
    let room = bars::room();
    assert!(room > 0.);
    for (name, r) in buttons(&a) {
        assert!(
            r.right() <= list.right() - room + 0.5,
            "{name} {r:?} reaches under the bar (list {list:?}, room {room})"
        );
    }
    let widest_on = buttons(&a)
        .iter()
        .map(|(_, r)| r.right())
        .fold(f32::MIN, f32::max);
    assert!(widest_on < widest_off, "{widest_off} -> {widest_on}");
}

#[test]
fn dragging_the_bar_scrolls_the_tools() {
    let (mut a, ctx) = long_tab();
    turn_on(&mut a, &ctx);
    let list = list(&a);
    let (name, home) = buttons(&a)
        .into_iter()
        .min_by(|x, y| x.1.top().total_cmp(&y.1.top()))
        .expect("tools");
    // The bar's handle sits at the top of its strip at the start.
    let from = pos2(list.right() - bars::room() / 2. + 1., list.top() + 6.);
    let to = from + vec2(0., 120.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(from, true, Modifiers::NONE)],
    );
    for step in 1..=10 {
        let at = from.lerp(to, step as f32 / 10.);
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(to, false, Modifiers::NONE)],
    );
    frames(&mut a, &ctx, 2);
    // Dragging the bar down shows tools further down: the list moves up,
    // the opposite of dragging the tools themselves.
    let now = a.form_rects[&name];
    assert!(now.top() < home.top() - 50., "{name}: {home:?} -> {now:?}");
}

#[test]
fn compact_and_the_pop_out_grow_by_the_bar_instead_of_squeezing() {
    let (mut a, ctx) = long_tab();
    let compact_off = a.compact_bar_width();
    let pop_out_off = a.collapsed_list_width(&ctx);
    turn_on(&mut a, &ctx);
    let room = bars::room();
    assert!((a.compact_bar_width() - compact_off - room).abs() < 0.01);
    assert!((a.collapsed_list_width(&ctx) - pop_out_off - room).abs() < 0.01);
}
