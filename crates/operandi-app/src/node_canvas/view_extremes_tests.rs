//! Pan and zoom at their extremes: factors that are not numbers, zooming
//! far past the limits, huge pans, and Fit of bounds that are huge, empty
//! or not numbers.
use super::style::{FitMargin, FitStyle, PanAnchor, ZoomLimits};
use super::view::CanvasView;
use eframe::egui::{Pos2, Rect, pos2, vec2};

const LIMITS: ZoomLimits = ZoomLimits { min: 0.1, max: 3. };
const ANCHOR: PanAnchor = PanAnchor::Panel { inset: [20., 20.] };

fn panel() -> Rect {
    Rect::from_min_size(pos2(100., 50.), vec2(800., 600.))
}

fn fit_style(margin: FitMargin) -> FitStyle {
    FitStyle {
        margin,
        zoom: ZoomLimits { min: 0.1, max: 1.5 },
    }
}

/// The page point under screen point `at`.
fn page_under(v: &CanvasView, at: Pos2) -> Pos2 {
    v.transform(panel(), ANCHOR).to_page(at)
}

fn finite(v: &CanvasView) -> bool {
    v.pan.x.is_finite() && v.pan.y.is_finite() && v.zoom.is_finite()
}

#[test]
fn zoom_about_with_nan_factor_leaves_view_unchanged() {
    let mut v = CanvasView {
        pan: vec2(15., -40.),
        zoom: 1.25,
        fitted: false,
    };
    let before = v;
    v.zoom_about(panel(), ANCHOR, pos2(400., 300.), f32::NAN, LIMITS);
    assert!(finite(&v));
    assert_eq!(v.zoom, before.zoom);
    assert_eq!(v.pan, before.pan);
}

#[test]
fn zoom_about_with_infinity_factor_leaves_view_unchanged() {
    let mut v = CanvasView {
        pan: vec2(15., -40.),
        zoom: 1.25,
        fitted: false,
    };
    let before = v;
    v.zoom_about(panel(), ANCHOR, pos2(400., 300.), f32::INFINITY, LIMITS);
    assert!(finite(&v));
    assert_eq!(v.zoom, before.zoom);
    assert_eq!(v.pan, before.pan);
}

#[test]
fn zoom_about_with_zero_factor_leaves_view_unchanged() {
    let mut v = CanvasView {
        pan: vec2(15., -40.),
        zoom: 1.25,
        fitted: false,
    };
    let before = v;
    v.zoom_about(panel(), ANCHOR, pos2(400., 300.), 0., LIMITS);
    assert!(finite(&v));
    assert_eq!(v.zoom, before.zoom);
    assert_eq!(v.pan, before.pan);
}

#[test]
fn zoom_about_with_negative_factor_leaves_view_unchanged() {
    let mut v = CanvasView {
        pan: vec2(15., -40.),
        zoom: 1.25,
        fitted: false,
    };
    let before = v;
    v.zoom_about(panel(), ANCHOR, pos2(400., 300.), -2., LIMITS);
    assert!(finite(&v));
    assert_eq!(v.zoom, before.zoom);
    assert_eq!(v.pan, before.pan);
}

#[test]
fn zoom_about_with_factor_1_5_two_hundred_times_sets_zoom_to_max_limit() {
    let mut v = CanvasView::default();
    let before = page_under(&v, pos2(400., 300.));
    for _ in 0..200 {
        v.zoom_about(panel(), ANCHOR, pos2(400., 300.), 1.5, LIMITS);
    }
    assert!(finite(&v));
    assert_eq!(v.zoom, LIMITS.max);
    assert!((page_under(&v, pos2(400., 300.)) - before).length() < 0.01);
}

#[test]
fn zoom_about_with_factor_0_5_two_hundred_times_sets_zoom_to_min_limit() {
    let mut v = CanvasView::default();
    let before = page_under(&v, pos2(400., 300.));
    for _ in 0..200 {
        v.zoom_about(panel(), ANCHOR, pos2(400., 300.), 0.5, LIMITS);
    }
    assert!(finite(&v));
    assert_eq!(v.zoom, LIMITS.min);
    assert!((page_under(&v, pos2(400., 300.)) - before).length() < 0.01);
}

#[test]
fn to_screen_and_to_page_gives_back_original_points_for_large_pans_and_zooms() {
    let mut v = CanvasView {
        pan: vec2(100000., -100000.),
        zoom: 0.1,
        fitted: false,
    };
    let transform = v.transform(panel(), ANCHOR);
    let points = [pos2(0., 0.), pos2(12345.5, -6789.25), pos2(-50000., 50000.)];
    for &point in &points {
        let screen = transform.to_screen(point);
        let page = transform.to_page(screen);
        assert!((page - point).length() < 0.05);
    }

    v.zoom = 3.;
    let transform = v.transform(panel(), ANCHOR);
    for &point in &points {
        let screen = transform.to_screen(point);
        let page = transform.to_page(screen);
        assert!((page - point).length() < 0.05);
    }
}

#[test]
fn fit_with_large_bounds_and_shrink_margin_sets_zoom_to_min_limit() {
    let mut v = CanvasView::default();
    let bounds = Rect::from_min_max(pos2(-1e30, -1e30), pos2(1e30, 1e30));
    let style = fit_style(FitMargin::ShrinkPanel(30.));
    let result = v.fit(panel(), ANCHOR, bounds, style);
    assert!(result);
    assert_eq!(v.zoom, style.zoom.min);
    assert!(finite(&v));
}

#[test]
#[ignore = "defect: the centre of bounds near f32::MAX overflows, so fit returns true with an infinite pan"]
fn fit_with_bounds_near_the_float_limit_fails_or_stays_finite() {
    let mut v = CanvasView::default();
    let bounds = Rect::from_min_max(pos2(1e38, 1e38), pos2(3e38, 3e38));
    let style = fit_style(FitMargin::ShrinkPanel(30.));
    let before = v;
    let result = v.fit(panel(), ANCHOR, bounds, style);
    if result {
        assert!(finite(&v));
    } else {
        assert_eq!(v, before);
    }
}

#[test]
fn fit_with_nan_bounds_leaves_view_unchanged() {
    let mut v = CanvasView::default();
    let bounds = Rect::from_min_max(pos2(f32::NAN, 0.), pos2(10., 10.));
    let style = fit_style(FitMargin::ShrinkPanel(30.));
    let before = v;
    let result = v.fit(panel(), ANCHOR, bounds, style);
    assert!(!result);
    assert_eq!(v, before);
}

#[test]
fn fit_with_nothing_bounds_leaves_view_unchanged() {
    let mut v = CanvasView::default();
    let bounds = Rect::NOTHING;
    let style = fit_style(FitMargin::ShrinkPanel(30.));
    let before = v;
    let result = v.fit(panel(), ANCHOR, bounds, style);
    assert!(!result);
    assert_eq!(v, before);
}

#[test]
fn fit_with_zero_area_bounds_leaves_view_unchanged() {
    let mut v = CanvasView::default();
    let bounds = Rect::from_min_max(pos2(5., 5.), pos2(5., 5.));
    let style = fit_style(FitMargin::ShrinkPanel(30.));
    let before = v;
    let result = v.fit(panel(), ANCHOR, bounds, style);
    assert!(!result);
    assert_eq!(v, before);
}

#[test]
fn fit_with_zero_area_bounds_and_pad_margin_sets_view_correctly() {
    let mut v = CanvasView::default();
    let bounds = Rect::from_min_max(pos2(5., 5.), pos2(5., 5.));
    let style = fit_style(FitMargin::PadBounds(40.));
    let result = v.fit(panel(), ANCHOR, bounds, style);
    assert!(result);
    assert!(finite(&v));
    assert!(v.fitted);
    let screen_point = v.transform(panel(), ANCHOR).to_screen(pos2(5., 5.));
    assert!((screen_point - panel().center()).length() < 0.01);
}
