//! Resizing the Dynamic Toolbox by its corner (popover_size.rs, Jason
//! 2026-12-24).
use crate::form_editor::dynamic::{OPEN_LINE, SHIPPED};
use crate::layouts_tests::{SIZE, data_root, frames, launch};
use crate::panel_popover::PopPanel;
use crate::tests::{draw, pointer};
use crate::window_layout::popover_size::MIN_SIZE;
use crate::*;
use std::path::Path;

const TOOLBOX: &str = "operandi.panel.popover panel:toolbox";

/// An app with the pointer at `at` and the Dynamic Toolbox open.
fn open(root: &Path, at: Pos2) -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = launch(root, &ctx);
    frames(&mut a, &ctx, 2);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    a.execute(OPEN_LINE);
    frames(&mut a, &ctx, 2);
    (a, ctx)
}

fn rect(a: &Operandi) -> Rect {
    a.panel_popovers
        .active
        .as_ref()
        .and_then(|p| p.rect)
        .expect("open")
}

fn close(now: Vec2, want: Vec2) {
    assert!((now - want).length() < 2., "{now:?}, not {want:?}");
}

/// Press the corner and move it by `by`, still holding.
fn hold(a: &mut Operandi, ctx: &Context, by: Vec2) -> Pos2 {
    let from = rect(a).max - vec2(5., 5.);
    let to = from + by;
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![pointer(from, true, Modifiers::NONE)]);
    for step in 1..=4 {
        let at = from.lerp(to, step as f32 / 4.);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    }
    to
}

fn drag(a: &mut Operandi, ctx: &Context, by: Vec2) {
    let to = hold(a, ctx, by);
    draw(a, ctx, SIZE, vec![pointer(to, false, Modifiers::NONE)]);
    frames(a, ctx, 2);
}

/// The corner resizes it, its top-left stays put, and it stays open
/// without pinning itself.
#[test]
fn the_corner_resizes_the_dynamic_toolbox() {
    let root = data_root();
    let (mut a, ctx) = open(&root, pos2(400., 100.));
    let before = rect(&a);
    drag(&mut a, &ctx, vec2(80., -120.));
    let after = rect(&a);
    close(after.size(), before.size() + vec2(80., -120.));
    assert_eq!(after.min, before.min);
    assert!(!a.panel_popovers.active.as_ref().unwrap().pinned);
}

/// Dragged wider, more buttons fit side by side, all one width and in the
/// same order; at its usual width there is one per line.
#[test]
fn a_wider_one_fits_more_buttons_per_line() {
    let root = data_root();
    let (mut a, ctx) = open(&root, pos2(400., 100.));
    a.run(Command::Mode(Mode::Polygon));
    frames(&mut a, &ctx, 2);
    // The tool bar behind shows other tools: only the popover draws these.
    let first = |a: &Operandi| {
        ["Bevel", "Twist Bevel", "Extrude"].map(|l| crate::toolbox_form_tests::button_by_line(a, l))
    };
    let [one, two, three] = first(&a);
    assert!(one.bottom() <= two.top() && two.bottom() <= three.top());
    let usual = one.width();
    drag(&mut a, &ctx, vec2(280., 0.));
    let panel = rect(&a);
    let now = first(&a);
    for pair in now.windows(2) {
        assert!((pair[0].width() - pair[1].width()).abs() < 1., "{now:?}");
        let beside = pair[1].left() >= pair[0].right();
        let below = pair[1].top() >= pair[0].bottom();
        assert!(beside || below, "in order: {now:?}");
    }
    assert!(
        now.windows(2).any(|p| p[1].left() >= p[0].right()),
        "{now:?}"
    );
    assert!(now[0].width() < usual, "{} then {usual}", now[0].width());
    assert!(now.iter().all(|b| panel.contains_rect(*b)), "{now:?}");
}

/// It opens at that size again, also after a restart; another form and
/// the other popovers keep their own.
#[test]
fn the_size_is_kept_across_restarts() {
    let root = data_root();
    let at = pos2(400., 100.);
    let (mut a, ctx) = open(&root, at);
    let usual = rect(&a).size();
    a.execute(OPEN_LINE);
    a.execute(TOOLBOX);
    frames(&mut a, &ctx, 2);
    let toolbox = rect(&a).size();
    a.execute(OPEN_LINE);
    frames(&mut a, &ctx, 2);
    drag(&mut a, &ctx, vec2(60., -90.));
    let size = rect(&a).size();
    let (mut a, ctx) = open(&root, at);
    close(rect(&a).size(), size);
    a.execute(TOOLBOX);
    frames(&mut a, &ctx, 2);
    close(rect(&a).size(), toolbox);
    let screen = Rect::from_min_size(Pos2::ZERO, SIZE);
    let other = PopPanel::Form("toolbox.edge".into());
    close(a.popover_size(&other, screen), usual);
}

/// It never gets smaller than its smallest size or leaves the window.
#[test]
fn it_stops_at_its_smallest_size_and_the_window_edge() {
    let root = data_root();
    let (mut a, ctx) = open(&root, pos2(400., 100.));
    let min = rect(&a).min;
    drag(&mut a, &ctx, vec2(-1000., -1000.));
    close(rect(&a).size(), MIN_SIZE);
    drag(&mut a, &ctx, vec2(3000., 3000.));
    let now = rect(&a);
    assert_eq!(now.min, min);
    assert!(now.right() <= SIZE.x + 1. && now.bottom() <= SIZE.y + 1.);
}

/// Esc during the drag puts the size back and leaves it open; the rest of
/// that drag does nothing.
#[test]
fn escape_cancels_the_resize() {
    let root = data_root();
    let (mut a, ctx) = open(&root, pos2(400., 100.));
    let before = rect(&a);
    let to = hold(&mut a, &ctx, vec2(70., -70.));
    let esc = Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    draw(&mut a, &ctx, SIZE, vec![esc]);
    let on = to + vec2(20., 20.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(on)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(on, false, Modifiers::NONE)],
    );
    frames(&mut a, &ctx, 2);
    close(rect(&a).size(), before.size());
}

/// A pinned one resizes too, beside an open one.
#[test]
fn a_pinned_one_resizes() {
    let root = data_root();
    let (mut a, ctx) = open(&root, pos2(700., 100.));
    a.panel_popovers.active.as_mut().unwrap().pinned = true;
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(pos2(100., 100.))],
    );
    a.execute(TOOLBOX);
    frames(&mut a, &ctx, 2);
    let pinned = |a: &Operandi| a.panel_popovers.pinned[0].rect.expect("drawn");
    assert_eq!(
        a.panel_popovers.pinned[0].panel,
        PopPanel::Form(SHIPPED.into())
    );
    let before = pinned(&a);
    let from = before.max - vec2(5., 5.);
    let to = from + vec2(40., -60.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(from, true, Modifiers::NONE)],
    );
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(to, false, Modifiers::NONE)],
    );
    frames(&mut a, &ctx, 2);
    close(pinned(&a).size(), before.size() + vec2(40., -60.));
}

/// The Add browsers (AB-10, #3187).
mod add_browsers {
    use super::*;
    use crate::add_browser::{MIN_WINDOW, RECTS, State};
    use crate::items::add_item_key::{ACTION, KEY};

    fn drawn(what: &str) -> Rect {
        RECTS.with(|r| {
            let rects = r.borrow();
            let found = rects.iter().rev().find(|(text, _)| text == what);
            found.expect("drawn").1
        })
    }

    /// An app with the Add Item browser opened at `at`.
    fn open(root: &Path, at: Pos2) -> (Operandi, Context) {
        let ctx = Context::default();
        let mut a = launch(root, &ctx);
        frames(&mut a, &ctx, 2);
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
        a.execute(ACTION);
        frames(&mut a, &ctx, 3);
        (a, ctx)
    }

    fn state(a: &Operandi) -> &State {
        &a.add_browsers[KEY].0
    }

    fn hold(a: &mut Operandi, ctx: &Context, by: Vec2) -> Pos2 {
        let from = drawn("corner").center();
        draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
        draw(a, ctx, SIZE, vec![pointer(from, true, Modifiers::NONE)]);
        for step in 1..=4 {
            let at = from + by * (step as f32 / 4.);
            draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
        }
        from + by
    }

    fn drag(a: &mut Operandi, ctx: &Context, by: Vec2) {
        let to = hold(a, ctx, by);
        draw(a, ctx, SIZE, vec![pointer(to, false, Modifiers::NONE)]);
        frames(a, ctx, 2);
    }

    /// Its top-left stays put, also where it opened to the left of its
    /// button for want of room, and it opens at that size after a restart.
    #[test]
    fn the_corner_resizes_it_and_the_size_is_kept() {
        for x in [300., SIZE.x - 30.] {
            let root = data_root();
            let (mut a, ctx) = open(&root, pos2(x, 60.));
            let before = drawn("window");
            close(before.size(), vec2(450., 600.));
            drag(&mut a, &ctx, vec2(-120., -200.));
            let after = drawn("window");
            close(after.size(), vec2(330., 400.));
            assert_eq!(after.min, before.min, "opened at {x}");
            assert!(state(&a).open && !state(&a).pinned);
            let (_a, _ctx) = open(&root, pos2(x, 60.));
            close(drawn("window").size(), vec2(330., 400.));
        }
    }

    /// Every part stays inside the window however short it is; the bars
    /// give way to the lists.
    #[test]
    fn a_short_one_keeps_its_search_and_lists() {
        let root = data_root();
        let (mut a, ctx) = open(&root, pos2(300., 60.));
        drag(&mut a, &ctx, vec2(-1000., -1000.));
        let smallest = drawn("window");
        close(smallest.size(), MIN_WINDOW);
        for height in (150..=230).step_by(10) {
            let height = height as f32;
            let now = drawn("window").height();
            drag(&mut a, &ctx, vec2(0., height - now));
            RECTS.with(|r| r.borrow_mut().clear());
            draw(&mut a, &ctx, SIZE, vec![]);
            let window = drawn("window");
            let size = window.size();
            assert!(
                (size - vec2(MIN_WINDOW.x, height)).length() < 1.,
                "{size:?} at {height}"
            );
            let parts = RECTS.with(|r| r.borrow().clone());
            for (part, rect) in &parts {
                if ["search", "lists", "bottom bar"].contains(&part.as_str()) {
                    assert!(window.contains_rect(*rect), "{part} {rect:?}, {window:?}");
                }
            }
            assert!(drawn("lists").height() >= 60.);
            let bar = parts.iter().any(|(part, _)| part == "bottom bar");
            assert!(bar || height < 200., "no bottom bar at {height}");
        }
        drag(&mut a, &ctx, vec2(3000., 3000.));
        let now = drawn("window");
        assert_eq!(now.min, smallest.min);
        assert!(now.right() <= SIZE.x + 1. && now.bottom() <= SIZE.y + 1.);
    }

    /// Esc during the drag puts the size back and leaves it open.
    #[test]
    fn escape_cancels_the_resize() {
        let root = data_root();
        let (mut a, ctx) = open(&root, pos2(300., 60.));
        let before = drawn("window");
        hold(&mut a, &ctx, vec2(-100., -100.));
        draw(&mut a, &ctx, SIZE, vec![crate::tests::key(Key::Escape)]);
        frames(&mut a, &ctx, 2);
        assert!(state(&a).open);
        assert_eq!(drawn("window"), before);
    }
}
