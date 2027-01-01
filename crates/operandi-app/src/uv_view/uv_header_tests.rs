//! Every part of the UV view's header can be reached at any size (UIC-323).
use crate::tests::{draw, pointer};
use crate::uv_editing_tests::uv_app;
use crate::*;

/// The UV layout's window the report of a cut-off header came from, and one
/// that has room for it all.
const SMALL: Vec2 = vec2(1440., 900.);
const LARGE: Vec2 = vec2(2400., 1000.);

fn uv_layout(size: Vec2) -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = uv_app(&ctx);
    a.uv_views.clear();
    a.execute("layout.restore UV");
    for _ in 0..4 {
        draw(&mut a, &ctx, size, vec![]);
    }
    (a, ctx)
}

/// The UV panel and its rect.
fn uv_panel(a: &Operandi) -> (u32, Rect) {
    let (&view, &r) = a
        .view_rects
        .iter()
        .find(|&(&v, _)| a.is_uv_view(v))
        .unwrap();
    (view, r)
}

/// Where `text` is drawn in full, inside `within`.
fn find(a: &mut Operandi, ctx: &Context, size: Vec2, text: &str, within: Rect) -> Option<Pos2> {
    let out = draw(a, ctx, size, vec![]);
    out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == text => {
            let at = t.visual_bounding_rect();
            (s.clip_rect.contains_rect(at) && within.contains(at.center())).then_some(at.center())
        }
        _ => None,
    })
}

fn click(a: &mut Operandi, ctx: &Context, size: Vec2, at: Pos2) {
    for pressed in [true, false] {
        let events = vec![
            Event::PointerMoved(at),
            pointer(at, pressed, Modifiers::NONE),
        ];
        draw(a, ctx, size, events);
    }
    draw(a, ctx, size, vec![]);
}

/// With room for all, all are in the header and there is no menu.
#[test]
fn a_wide_view_shows_every_switch() {
    let (mut a, ctx) = uv_layout(LARGE);
    let (_, r) = uv_panel(&a);
    let header = Rect::from_min_size(r.min, vec2(r.width(), 34.));
    for text in ["Overlap", "Fill Grid", "Distortion", "Checker"] {
        assert!(find(&mut a, &ctx, LARGE, text, header).is_some(), "{text}");
    }
    assert_eq!(find(&mut a, &ctx, LARGE, "»", header), None);
}

/// In a small window the last ones are in the menu, which stays open and
/// whose switches work; the content arrow isn't covered.
#[test]
fn a_narrow_views_last_switches_work_from_its_menu() {
    let (mut a, ctx) = uv_layout(SMALL);
    let (view, r) = uv_panel(&a);
    let header = Rect::from_min_size(r.min, vec2(r.width(), 34.));
    assert_eq!(find(&mut a, &ctx, SMALL, "Checker", header), None);
    let more = find(&mut a, &ctx, SMALL, "»", header).expect("the » button");
    assert!(more.x < r.right() - 8. - crate::viewport_buttons::ARROW);
    click(&mut a, &ctx, SMALL, more);
    let all = Rect::from_min_size(Pos2::ZERO, SMALL);
    for text in ["Fill Grid", "Checker"] {
        let at = find(&mut a, &ctx, SMALL, text, all).unwrap_or_else(|| panic!("{text}"));
        click(&mut a, &ctx, SMALL, at);
    }
    let uv = &a.uv_views[&view];
    assert!(uv.fill_grid && uv.show_checker);
    // More room puts them back.
    for _ in 0..3 {
        draw(&mut a, &ctx, LARGE, vec![]);
    }
    let (_, r) = uv_panel(&a);
    let header = Rect::from_min_size(r.min, vec2(r.width(), 34.));
    assert!(find(&mut a, &ctx, LARGE, "Checker", header).is_some());
}
