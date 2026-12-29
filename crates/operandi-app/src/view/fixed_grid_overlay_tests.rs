//! SN2-24 Show Grid (GitHub #1856): the fixed snap grid overlay.
use crate::fixed_grid_overlay::fixed_grid_segments;
use crate::*;

fn view() -> (Operandi, Rect) {
    let app = Operandi::empty();
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(1200., 800.));
    (app, rect)
}

/// Every line runs through crossings Grid Size apart, counted from the
/// world origin: the origin's crossing and its neighbours are line ends.
#[test]
fn lines_meet_at_crossings_from_the_world_origin() {
    let (app, rect) = view();
    let segments = fixed_grid_segments(&app.camera, rect, 0, DVec3::ZERO, 0.5);
    assert!(!segments.is_empty());
    for crossing in [
        DVec3::ZERO,
        DVec3::new(0.5, 0., 0.),
        DVec3::new(0.5, 0., -1.),
    ] {
        let (at, _) = app.camera.project(crossing, rect).unwrap();
        assert!(
            segments.iter().flatten().any(|p| p.distance(at) < 0.01),
            "no line ends at {crossing}"
        );
    }
    // Halfway between crossings is no line end.
    let (half, _) = app
        .camera
        .project(DVec3::new(0.25, 0., 0.25), rect)
        .unwrap();
    assert!(segments.iter().flatten().all(|p| p.distance(half) > 1.));
}

/// The overlay lies on the plane through the work plane's centre, at its
/// height, like the snapped points (SN2-22 keeps the height off the plane).
#[test]
fn the_grid_sits_at_the_work_plane_height() {
    let (app, rect) = view();
    let raised = DVec3::new(0., 0.3, 0.);
    let segments = fixed_grid_segments(&app.camera, rect, 0, raised, 0.5);
    let (at, _) = app.camera.project(raised, rect).unwrap();
    assert!(segments.iter().flatten().any(|p| p.distance(at) < 0.01));
}

/// Squares too small to tell apart, or no usable size: nothing is drawn.
#[test]
fn nothing_is_drawn_when_the_squares_would_merge() {
    let (app, rect) = view();
    assert!(fixed_grid_segments(&app.camera, rect, 0, DVec3::ZERO, 1e-5).is_empty());
    assert!(fixed_grid_segments(&app.camera, rect, 0, DVec3::ZERO, 0.).is_empty());
    assert!(fixed_grid_segments(&app.camera, rect, 0, DVec3::ZERO, f64::NAN).is_empty());
}

/// Show Grid is off on a fresh install (SN2-10 defaults, measured).
#[test]
fn show_grid_starts_off() {
    assert!(!crate::snapping::SnappingPreferences::default().show_grid);
}
