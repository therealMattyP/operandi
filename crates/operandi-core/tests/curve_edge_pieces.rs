//! #1442 (CDE-11..13): which piece of the drawn curve each curve edge is.
use glam::DVec3;
use operandi_core::curve_edge_pieces::{EdgePiece, edge_pieces};
use operandi_core::curves::{CurveKind, point_at};

fn line_of(n: usize) -> Vec<DVec3> {
    (0..n)
        .map(|i| DVec3::new(i as f64, (i % 2) as f64, 0.))
        .collect()
}

fn ends(piece: &EdgePiece) -> (DVec3, DVec3) {
    match piece {
        EdgePiece::Curve(p) => (p[0], *p.last().unwrap()),
        other => panic!("not a curve piece: {other:?}"),
    }
}

#[test]
fn a_curve_edge_runs_between_its_two_points() {
    let points = line_of(4);
    let kind = CurveKind::Curve {
        start_control: false,
        end_control: false,
    };
    let pieces = edge_pieces(&points, kind, false).unwrap();
    assert_eq!(pieces.len(), 3);
    for (i, piece) in pieces.iter().enumerate() {
        let (a, b) = ends(piece);
        assert!(a.distance(points[i]) < 1e-9 && b.distance(points[i + 1]) < 1e-9);
    }
}

#[test]
fn a_b_spline_splits_into_equal_parameter_steps() {
    let points = line_of(5);
    let pieces = edge_pieces(&points, CurveKind::BSpline, false).unwrap();
    assert_eq!(pieces.len(), 4, "N-1 edges");
    let at = |u: f64| point_at(&points, CurveKind::BSpline, false, u).unwrap();
    // Two spans, four edges: each edge is half a span.
    for (i, piece) in pieces.iter().enumerate() {
        let (a, b) = ends(piece);
        assert!(a.distance(at(i as f64 * 0.5)) < 1e-9, "edge {i} start");
        assert!(b.distance(at((i + 1) as f64 * 0.5)) < 1e-9, "edge {i} end");
    }
    assert!(
        ends(&pieces[0]).0.distance(points[0]) < 1e-9,
        "clamped start"
    );
}

#[test]
fn a_bezier_segment_is_its_middle_span_and_handles_hide() {
    // a0 out0 in1 a1 out1 in2 a2
    let points = line_of(7);
    let pieces = edge_pieces(&points, CurveKind::Bezier, false).unwrap();
    assert_eq!(pieces.len(), 6);
    for i in [0, 2, 3, 5] {
        assert_eq!(pieces[i], EdgePiece::Hidden, "span {i}");
    }
    let (a, b) = ends(&pieces[1]);
    assert!(a.distance(points[0]) < 1e-9 && b.distance(points[3]) < 1e-9);
    let (a, b) = ends(&pieces[4]);
    assert!(a.distance(points[3]) < 1e-9 && b.distance(points[6]) < 1e-9);
}

#[test]
fn lines_and_short_curves_have_no_pieces() {
    assert!(edge_pieces(&line_of(3), CurveKind::Line, false).is_none());
    assert!(edge_pieces(&line_of(3), CurveKind::BSpline, false).is_none());
}
