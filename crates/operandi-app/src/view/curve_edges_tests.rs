//! #1442 (CDE-11..14): Edge mode picks and lights a curve's edges along the
//! drawn curve, never on the straight lines between its control points.
use crate::*;
use operandi_core::curves::point_at;
use operandi_core::{CurveEdit, CurveKind};

/// A zig-zag B-Spline in the Front view (XY plane): its control lines run
/// far from the curve. Returns the app, the view rect and the points.
fn zig_zag() -> (Operandi, Rect, Vec<DVec3>) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let points = vec![
        DVec3::new(-2., 0., 0.),
        DVec3::new(-1., 2., 0.),
        DVec3::new(0., -2., 0.),
        DVec3::new(1., 2., 0.),
        DVec3::new(2., 0., 0.),
    ];
    a.run(Command::SetCurve(Box::new(CurveEdit {
        item: None,
        face: None,
        points: points.clone(),
        closed: false,
        kind: CurveKind::BSpline,
        fill: Default::default(),
        label: "B-Spline".into(),
    })));
    assert!(a.editor.scene.active().unwrap().mesh.is_polyline(0));
    a.editor.scene.selection.mode = Mode::Edge;
    a.camera.view = View::Front;
    a.camera.distance = 12.;
    (a, Rect::from_min_size(Pos2::ZERO, vec2(700., 700.)), points)
}

#[test]
fn an_edge_picks_on_its_piece_of_the_drawn_curve() {
    let (a, r, points) = zig_zag();
    // 5 points: 4 edges over 4 equal parameter steps of the 2 spans.
    let on_curve = |u: f64| point_at(&points, CurveKind::BSpline, false, u).unwrap();
    for (edge, u) in [
        ((0, 1), 0.25),
        ((1, 2), 0.75),
        ((2, 3), 1.25),
        ((3, 4), 1.75),
    ] {
        let p = a.camera.project(on_curve(u), r).unwrap().0;
        let picked = a.pick_component(p, r);
        assert!(
            matches!(picked, Some((_, Component::Edge(x, y))) if (x.min(y), x.max(y)) == edge),
            "u {u}: {picked:?}"
        );
    }
}

#[test]
fn a_control_line_away_from_the_curve_picks_nothing() {
    let (a, r, points) = zig_zag();
    let near_corner = points[0].lerp(points[1], 0.9);
    let p = a.camera.project(near_corner, r).unwrap().0;
    assert_eq!(a.pick_component(p, r), None);
}

#[test]
fn a_selected_edge_lights_its_piece_of_curve() {
    let (a, _, points) = zig_zag();
    let item = a.editor.scene.active().unwrap();
    let segments = crate::subdivision_view::edge_segments(
        &a.subdivision_cache,
        item,
        glam::DMat4::IDENTITY,
        &[(0, 1)].into(),
    );
    let (_, pieces) = &segments[0];
    assert!(pieces.len() > 2, "follows the curve: {pieces:?}");
    let end = point_at(&points, CurveKind::BSpline, false, 0.5).unwrap();
    assert!(pieces[0].0.distance(points[0]) < 1e-9);
    assert!(pieces.last().unwrap().1.distance(end) < 1e-9);
}
