//! Tests for the view header's Analysis button.
use super::*;
use crate::tests::{box_app, draw, key, pointer};
use crate::view_display::{Drawing, Style};

const SIZE: Vec2 = vec2(1440., 900.);
/// Frames past a double-click's time, and past the hold time.
const SETTLE: usize = 30;

fn app() -> (Operandi, Context) {
    let mut a = box_app();
    a.camera.view = View::Perspective;
    a.display.settings.active.style = Style::Advanced;
    let ctx = Context::default();
    settle(&mut a, &ctx);
    (a, ctx)
}

fn settle(a: &mut Operandi, ctx: &Context) {
    for _ in 0..SETTLE {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn press(a: &mut Operandi, ctx: &Context, at: Pos2, button: PointerButton) {
    let event = |pressed| Event::PointerButton {
        pos: at,
        pressed,
        modifiers: Modifiers::NONE,
        button,
    };
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![event(true)]);
    draw(a, ctx, SIZE, vec![event(false)]);
    settle(a, ctx);
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    press(a, ctx, at, PointerButton::Primary);
}

fn right_click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    press(a, ctx, at, PointerButton::Secondary);
}

fn button(a: &Operandi) -> Pos2 {
    a.corner.rects[&(0, Corner::Analysis)].center()
}

fn entry(a: &Operandi, view: AnalysisView) -> Pos2 {
    let list = a.corner.analysis.list.as_ref().expect("the list is open");
    let (_, rect) = list.entries.iter().find(|(v, _)| *v == view).unwrap();
    rect.center()
}

fn on(a: &Operandi) -> Vec<AnalysisView> {
    views_on(&a.display.settings)
}

#[test]
fn right_click_opens_ticks_keep_it_open_and_right_click_closes() {
    let (mut a, ctx) = app();
    let at = button(&a);
    assert!(on(&a).is_empty(), "all off in a new view");
    right_click(&mut a, &ctx, at);
    let mut wanted = Vec::new();
    for view in AnalysisView::ALL {
        let at = entry(&a, view);
        click(&mut a, &ctx, at);
        wanted.push(view);
        assert_eq!(on(&a), wanted, "several at once: {}", a.status);
        assert!(a.corner.analysis.list.is_some(), "a tick keeps it open");
    }
    let distortion = entry(&a, AnalysisView::Distortion);
    click(&mut a, &ctx, distortion);
    assert!(!on(&a).contains(&AnalysisView::Distortion));
    right_click(&mut a, &ctx, at);
    assert!(a.corner.analysis.list.is_none());
}

#[test]
fn a_press_away_or_esc_closes_the_list_unchanged() {
    let (mut a, ctx) = app();
    let at = button(&a);
    right_click(&mut a, &ctx, at);
    click(&mut a, &ctx, pos2(SIZE.x / 2., SIZE.y / 2.));
    assert!(a.corner.analysis.list.is_none());
    right_click(&mut a, &ctx, at);
    assert!(a.corner.analysis.list.is_some());
    draw(&mut a, &ctx, SIZE, vec![key(Key::Escape)]);
    assert!(a.corner.analysis.list.is_none());
    // A quick click within one slow frame closes it too.
    right_click(&mut a, &ctx, at);
    let away = pos2(SIZE.x / 2., SIZE.y / 2.);
    let event = |pressed| pointer(away, pressed, Modifiers::NONE);
    let quick = vec![Event::PointerMoved(away), event(true), event(false)];
    draw(&mut a, &ctx, SIZE, quick);
    assert!(a.corner.analysis.list.is_none());
    assert!(on(&a).is_empty());
}

#[test]
fn a_click_toggles_the_whole_set() {
    let (mut a, ctx) = app();
    let at = button(&a);
    a.execute("operandi.view3d.showChecker true");
    a.execute("view3d.showUVBounds true");
    let set = [AnalysisView::Checker, AnalysisView::UvBoundaries];
    assert_eq!(on(&a), set, "{}", a.status);
    click(&mut a, &ctx, at);
    assert!(on(&a).is_empty());
    assert!(a.corner.analysis.list.is_none(), "a click opens no list");
    click(&mut a, &ctx, at);
    assert_eq!(on(&a), set, "the same set comes back");
    // The other settings of the view are left alone.
    let d = &a.display.settings.drawing;
    let plain = Drawing {
        checker: false,
        uv_seams: false,
        ..*d
    };
    a.execute("Toggle Analysis Views");
    assert_eq!(a.display.settings.drawing, plain, "its command is the same");
}

#[test]
fn the_first_click_ever_opens_the_list() {
    let (mut a, ctx) = app();
    let at = button(&a);
    click(&mut a, &ctx, at);
    assert!(a.corner.analysis.list.is_some());
    assert!(on(&a).is_empty());
    let checker = entry(&a, AnalysisView::Checker);
    click(&mut a, &ctx, checker);
    // Unticking the last one keeps it as the set to go back to.
    click(&mut a, &ctx, checker);
    assert!(on(&a).is_empty());
    click(&mut a, &ctx, at);
    assert_eq!(on(&a), [AnalysisView::Checker]);
    assert!(a.corner.analysis.list.is_some(), "the open list follows");
}

#[test]
fn the_set_is_kept_for_the_next_launch() {
    let (mut a, _ctx) = app();
    a.execute("view3d.showDistortion true");
    a.toggle_analysis();
    // What a new launch reads.
    a.corner.analysis = AnalysisState::default();
    a.toggle_analysis();
    assert_eq!(on(&a), [AnalysisView::Distortion]);
}

#[test]
fn holding_opens_the_list_and_letting_go_on_an_entry_ticks_it() {
    let (mut a, ctx) = app();
    let at = button(&a);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    settle(&mut a, &ctx);
    let seams = entry(&a, AnalysisView::UvBoundaries);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(seams)]);
    let up = pointer(seams, false, Modifiers::NONE);
    draw(&mut a, &ctx, SIZE, vec![up]);
    settle(&mut a, &ctx);
    assert_eq!(on(&a), [AnalysisView::UvBoundaries]);
}

#[test]
fn views_that_cannot_show_grey_out_but_still_turn_off() {
    let (mut a, ctx) = app();
    let at = button(&a);
    a.execute("view3d.showDistortion true");
    a.display.settings.active.style = Style::Wireframe;
    let settings = a.display.settings;
    let greyed: Vec<_> = AnalysisView::ALL
        .into_iter()
        .filter(|v| v.unavailable(&settings).is_some())
        .collect();
    // Lines show in Wireframe; surface colours don't (HT-18).
    use AnalysisView::*;
    assert_eq!(greyed, [Weights, Distortion, Checker, Curvature]);
    right_click(&mut a, &ctx, at);
    let checker = entry(&a, Checker);
    click(&mut a, &ctx, checker);
    assert!(!a.display.settings.drawing.checker, "a greyed entry");
    let distortion = entry(&a, Distortion);
    click(&mut a, &ctx, distortion);
    assert!(on(&a).is_empty(), "one that is on turns off");
    a.toggle_analysis();
    assert!(on(&a).is_empty(), "nothing of the set would show");
    assert!(a.status.contains("Wireframe"), "{}", a.status);
}

#[test]
fn curvature_needs_lux_and_leaves_a_materials_own_alone() {
    let (mut a, _ctx) = app();
    let curvature = AnalysisView::Curvature;
    assert_eq!(curvature.unavailable(&a.display.settings), None);
    a.display.settings.active.transparency.mode = TransparencyMode::Ghost;
    assert!(curvature.unavailable(&a.display.settings).is_some());
    a.display.settings.active.transparency.mode = TransparencyMode::Normal;
    a.display.settings.active.style = Style::Reflection;
    assert!(curvature.unavailable(&a.display.settings).is_some());
    let shown = &mut a.display.settings.drawing.advanced.curvature_display;
    *shown = CurvatureDisplay::Material;
    a.execute("operandi.view3d.showEdgeWeights true");
    a.toggle_analysis();
    assert_eq!(
        a.display.settings.drawing.advanced.curvature_display,
        CurvatureDisplay::Material
    );
}

#[test]
fn weightmaps_cover_distortion_and_checker_only_with_a_map() {
    let (mut a, _ctx) = app();
    for view in AnalysisView::ALL {
        view.set(&mut a.display.settings, true);
    }
    let covered = |map| {
        let settings = &a.display.settings;
        let all = AnalysisView::ALL.into_iter();
        all.filter(|v| v.covered(settings, map)).collect::<Vec<_>>()
    };
    use AnalysisView::{Checker, Distortion};
    assert_eq!(covered(true), [Distortion, Checker]);
    assert!(covered(false).is_empty());
}

#[test]
fn every_entry_shares_its_viewport_properties_row() {
    use crate::viewport_properties::{key as row, row_value_for_tests};
    let (mut a, _ctx) = app();
    for (view, row) in [
        (AnalysisView::Weights, row::WEIGHTS),
        (AnalysisView::EdgeWeights, row::EDGE_WEIGHTS),
        (AnalysisView::Distortion, row::DISTORTION),
        (AnalysisView::Checker, row::CHECKER),
        (AnalysisView::UvBoundaries, row::UV_SEAMS),
    ] {
        a.execute(&view.line(true));
        assert!(view.is_on(&a.display.settings), "{view:?}: {}", a.status);
        assert!(row_value_for_tests(&a, row), "{view:?}");
        a.execute(&view.line(false));
        assert!(!view.is_on(&a.display.settings), "{view:?}: {}", a.status);
    }
    // Settings saved before a toggle existed load it off.
    let json = serde_json::to_string(&Drawing::default()).unwrap();
    for name in ["weights", "edge_weights", "distortion", "checker"] {
        let old = json.replace(&format!(",\"{name}\":false"), "");
        assert_ne!(old, json, "{name}");
        assert_eq!(
            serde_json::from_str::<Drawing>(&old).unwrap(),
            Drawing::default()
        );
    }
}
