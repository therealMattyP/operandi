//! Pan, zoom and Fit of the shared node canvas (SC-65, SC-66, SC-68).
use super::style::{FitMargin, FitStyle, PanAnchor, ZoomLimits};
use super::view::{CanvasView, Transform};
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

const LIMITS: ZoomLimits = ZoomLimits { min: 0.1, max: 3. };
const INSET: PanAnchor = PanAnchor::Panel { inset: [20., 20.] };

/// A panel away from the window's corner, as a docked one usually is.
fn panel() -> Rect {
    Rect::from_min_size(pos2(300., 120.), vec2(800., 600.))
}

fn view(pan: [f32; 2], zoom: f32) -> CanvasView {
    CanvasView {
        pan: vec2(pan[0], pan[1]),
        zoom,
        fitted: true,
    }
}

fn close(a: Pos2, b: Pos2) -> bool {
    a.distance(b) < 1e-3
}

#[test]
fn page_points_round_trip_through_the_screen_for_both_anchors() {
    for anchor in [INSET, PanAnchor::Screen] {
        for (pan, zoom) in [([0., 0.], 1.), ([-35.5, 410.], 0.37), ([12., -8.], 2.6)] {
            let t = view(pan, zoom).transform(panel(), anchor);
            for p in [pos2(0., 0.), pos2(-140., 75.5), pos2(1e4, -3e3)] {
                let back = t.to_page(t.to_screen(p));
                assert!(
                    p.distance(back) < 1e-4 * p.to_vec2().length().max(1.),
                    "{p:?} {back:?}"
                );
            }
        }
    }
}

#[test]
fn a_panel_anchored_page_is_placed_from_the_panel_corner_and_inset() {
    let t = view([10., 5.], 2.).transform(panel(), INSET);
    // 300 + 20 + 10 + 4 * 2, 120 + 20 + 5 + 6 * 2.
    assert!(close(t.to_screen(pos2(4., 6.)), pos2(338., 157.)));
    let t = view([10., 5.], 2.).transform(panel(), PanAnchor::Screen);
    assert!(close(t.to_screen(pos2(4., 6.)), pos2(18., 17.)));
}

#[test]
fn moving_the_panel_keeps_a_panel_anchored_view_and_shifts_a_screen_anchored_one() {
    let v = view([40., -20.], 0.8);
    let moved = panel().translate(vec2(200., 0.));
    let p = pos2(55., 90.);

    let inside = |anchor, at: Rect| v.transform(at, anchor).to_screen(p) - at.min;
    assert!((inside(INSET, panel()) - inside(INSET, moved)).length() < 1e-4);
    // Today's Node View: the picture stays on the screen, so inside the
    // moved panel it sits 200 points further left.
    let shift = inside(PanAnchor::Screen, moved) - inside(PanAnchor::Screen, panel());
    assert!((shift - vec2(-200., 0.)).length() < 1e-4);
}

#[test]
fn two_views_are_independent() {
    let mut a = CanvasView::default();
    let b = CanvasView::default();
    a.zoom_about(panel(), INSET, pos2(500., 400.), 2., LIMITS);
    a.pan += vec2(30., 0.);
    assert_eq!(b, CanvasView::default());
    assert_ne!(a, b);
}

#[test]
fn zoom_about_a_point_keeps_the_page_point_under_it() {
    for anchor in [INSET, PanAnchor::Screen] {
        let mut v = view([33., -12.], 0.9);
        let at = pos2(640., 333.);
        let before = v.transform(panel(), anchor).to_page(at);
        v.zoom_about(panel(), anchor, at, 1.7, LIMITS);
        assert!((v.zoom - 1.53).abs() < 1e-5);
        let after = v.transform(panel(), anchor).to_page(at);
        assert!(close(before, after), "{before:?} {after:?}");
    }
}

#[test]
fn zoom_stays_inside_its_limits() {
    let mut v = view([0., 0.], 1.);
    v.zoom_about(panel(), INSET, pos2(400., 300.), 100., LIMITS);
    assert_eq!(v.zoom, LIMITS.max);
    v.zoom_about(panel(), INSET, pos2(400., 300.), 1e-6, LIMITS);
    assert_eq!(v.zoom, LIMITS.min);
    // A factor that isn't a zoom changes nothing.
    let was = v;
    for bad in [0., -1., f32::NAN, f32::INFINITY] {
        v.zoom_about(panel(), INSET, pos2(400., 300.), bad, LIMITS);
        assert_eq!(v, was);
    }
}

const PAD_FIT: FitStyle = FitStyle {
    margin: FitMargin::PadBounds(80.),
    zoom: ZoomLimits { min: 0.2, max: 1.3 },
};
const SHRINK_FIT: FitStyle = FitStyle {
    margin: FitMargin::ShrinkPanel(30.),
    zoom: ZoomLimits { min: 0.1, max: 1.5 },
};

/// The bounds' centre lands on the panel's centre.
fn centred(v: &CanvasView, anchor: PanAnchor, bounds: Rect) -> bool {
    close(
        v.transform(panel(), anchor).to_screen(bounds.center()),
        panel().center(),
    )
}

#[test]
fn fit_frames_the_bounds_in_the_middle_with_the_margin() {
    let bounds = Rect::from_min_size(pos2(-100., 50.), vec2(1520., 400.));
    let mut v = CanvasView::default();
    assert!(v.fit(panel(), PanAnchor::Screen, bounds, PAD_FIT));
    // min(800 / (1520 + 80), 600 / (400 + 80)) = 0.5.
    assert!((v.zoom - 0.5).abs() < 1e-6);
    assert!(v.fitted);
    assert!(centred(&v, PanAnchor::Screen, bounds));

    let mut v = CanvasView::default();
    assert!(v.fit(panel(), INSET, bounds, SHRINK_FIT));
    // min((800 - 60) / 1520, (600 - 60) / 400).
    assert!((v.zoom - 740. / 1520.).abs() < 1e-6);
    assert!(centred(&v, INSET, bounds));
}

#[test]
fn fit_keeps_to_its_own_zoom_limits() {
    let tiny = Rect::from_min_size(pos2(0., 0.), vec2(10., 10.));
    let mut v = CanvasView::default();
    assert!(v.fit(panel(), INSET, tiny, SHRINK_FIT));
    assert_eq!(v.zoom, SHRINK_FIT.zoom.max);
    let huge = Rect::from_min_size(pos2(0., 0.), vec2(1e6, 1e6));
    assert!(v.fit(panel(), INSET, huge, PAD_FIT));
    assert_eq!(v.zoom, PAD_FIT.zoom.min);
}

#[test]
fn fit_of_a_single_point_centres_it_at_the_largest_fit_zoom_when_padded() {
    let point = Rect::from_min_max(pos2(70., 70.), pos2(70., 70.));
    let mut v = CanvasView::default();
    assert!(v.fit(panel(), PanAnchor::Screen, point, PAD_FIT));
    assert_eq!(v.zoom, PAD_FIT.zoom.max);
    assert!(centred(&v, PanAnchor::Screen, point));
}

#[test]
fn fit_leaves_the_view_alone_when_there_is_nothing_to_frame() {
    let start = view([5., 6.], 0.7);
    let line = Rect::from_min_max(pos2(0., 10.), pos2(200., 10.));
    let cases = [
        (Rect::NOTHING, PAD_FIT),
        (Rect::NOTHING, SHRINK_FIT),
        (line, SHRINK_FIT),
        (
            Rect::from_min_max(pos2(0., 0.), pos2(f32::NAN, 1.)),
            PAD_FIT,
        ),
        (
            Rect::from_min_max(pos2(0., 0.), pos2(f32::INFINITY, 1.)),
            PAD_FIT,
        ),
    ];
    for (bounds, style) in cases {
        let mut v = start;
        v.fitted = false;
        assert!(!v.fit(panel(), INSET, bounds, style), "{bounds:?}");
        assert_eq!(v.pan, start.pan);
        assert_eq!(v.zoom, start.zoom);
        assert!(!v.fitted);
    }
}

#[test]
fn fit_in_a_panel_with_no_room_still_gives_a_finite_view() {
    let bounds = Rect::from_min_size(pos2(0., 0.), vec2(100., 50.));
    let line = Rect::from_min_max(pos2(0., 10.), pos2(200., 10.));
    for empty in [
        Rect::from_min_size(pos2(300., 120.), vec2(0., 0.)),
        Rect::from_min_size(pos2(300., 120.), vec2(40., 20.)),
    ] {
        for (b, style) in [(bounds, PAD_FIT), (bounds, SHRINK_FIT), (line, PAD_FIT)] {
            let mut v = CanvasView::default();
            assert!(v.fit(empty, INSET, b, style));
            assert!(v.zoom.is_finite() && v.pan.is_finite());
            assert_eq!(v.zoom, style.zoom.min);
        }
    }
}

#[test]
fn a_drawn_transform_scrolls_in_whole_points() {
    // Sylvain's QA, 2026-12-21: shapes egui snaps to pixels and shapes it
    // doesn't keep their places on each other while the page scrolls.
    let t = |pan: Vec2| {
        Transform {
            origin: vec2(10.3, 20.6),
            pan,
            zoom: 1.37,
        }
        .snapped()
    };
    let p = pos2(12.34, 56.78);
    let phase = |t: Transform| {
        let s = t.to_screen(p);
        (s.x - s.x.floor(), s.y - s.y.floor())
    };
    let first = phase(t(vec2(0.2, 0.7)));
    for pan in [vec2(3.45, -1.2), vec2(-7.77, 9.31), vec2(100.49, 0.51)] {
        let (x, y) = phase(t(pan));
        assert!(
            (x - first.0).abs() < 1e-3 && (y - first.1).abs() < 1e-3,
            "{pan:?}"
        );
    }
}

#[test]
fn fit_refuses_a_pan_too_large_to_hold_and_leaves_the_view_alone() {
    // Bounds with a finite centre that, times even the smallest fit zoom,
    // lands past the float limit cannot be framed: the view stays as it was.
    let bounds = Rect::from_min_max(pos2(1e38, 0.), pos2(1.0001e38, 10.));
    assert!(bounds.center().is_finite());
    let wide = FitStyle {
        zoom: ZoomLimits { min: 5., max: 10. },
        ..SHRINK_FIT
    };
    let mut v = view([3., 4.], 1.5);
    let before = v;
    assert!(!v.fit(panel(), INSET, bounds, wide));
    assert_eq!(v, before);
}
