//! Where the Mesh Stack's Freeze step cuts a curve (FREEZE-CURVES,
//! FZC-01..13, measured 2026-12-31).
use crate::mesh_stack_tools::{add, ok, with_base};
use glam::{DVec3, dvec3};
use operandi_core::curves::CurveKind;
use operandi_core::*;
use serde_json::json;

const CURVE: CurveKind = CurveKind::Curve {
    start_control: false,
    end_control: false,
};

/// The Curve Refinement Angle a new step has: 5 degrees.
const FIVE_DEGREES: f64 = 0.087266;

fn curve(points: &[(f64, f64)], kind: CurveKind) -> Mesh {
    let vertices: Vec<DVec3> = points.iter().map(|&(x, y)| dvec3(x, y, 0.)).collect();
    let mut m = Mesh {
        faces: vec![Face {
            vertices: (0..vertices.len() as u32).collect(),
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        }]
        .into(),
        vertices,
        ..Default::default()
    };
    m.attributes.representations = vec![PolygonRepresentation::Polyline {
        closed: false,
        curve: kind,
    }];
    m
}
fn frozen(base: Mesh, angle: f64, fixed: bool) -> Mesh {
    let (mut e, id) = with_base(base);
    let values = json!({ "cangle": angle, "fixed": fixed });
    add(&mut e, id, "freeze.meshop.item", values);
    ok(&e, id)
}

/// A Bezier with a straight span, a gently and a sharply bent one.
const BEZIER: [(f64, f64); 10] = [
    (0., 0.),
    (0.3, 0.),
    (0.7, 0.),
    (1., 0.),
    (1.4, 0.),
    (1.8, 0.05),
    (2.1, 0.2),
    (2.6, 0.45),
    (2.6, 1.3),
    (1.9, 1.4),
];

#[test]
fn fixed_spans_divide_half_a_turn_by_the_angle() {
    // 3 spans: straight ones are cut as well.
    for (angle, steps) in [(FIVE_DEGREES, 36), (0.3, 10), (0.5, 6), (0.79, 3), (1., 3)] {
        let m = frozen(curve(&BEZIER, CurveKind::Bezier), angle, true);
        assert_eq!(m.vertices.len(), 3 * steps + 1, "{angle}");
        assert_eq!(m.faces.len(), 1);
    }
}

#[test]
fn a_wide_angle_cuts_each_bent_span_in_seven() {
    let m = frozen(curve(&BEZIER, CurveKind::Bezier), 0.3, false);
    // The curve's own points come first, then the new ones along it.
    assert_eq!(m.vertices.len(), 1 + 1 + 7 + 7);
    let own = [(0., 0.), (1., 0.), (2.1, 0.2), (1.9, 1.4)];
    for (p, (x, y)) in m.vertices.iter().zip(own) {
        assert!(p.distance(dvec3(x, y, 0.)) < 1e-9, "{p}");
    }
    let expected: Vec<u32> = [0, 1]
        .into_iter()
        .chain(4..10)
        .chain([2])
        .chain(10..16)
        .chain([3])
        .collect();
    assert_eq!(m.faces[0].vertices, expected);

    // A B-Spline keeps its two ends and drops the rest of its points.
    let points = [(0., 0.), (1., 0.), (2., 0.15), (3., 0.5)];
    let m = frozen(curve(&points, CurveKind::BSpline), 0.3, false);
    let expected = [
        (0., 0.),
        (3., 0.5),
        (0.42857, 0.00933),
        (0.85714, 0.0379),
        (1.28571, 0.08659),
        (1.71429, 0.15627),
        (2.14286, 0.24781),
        (2.57143, 0.3621),
    ];
    assert_eq!(m.vertices.len(), expected.len());
    for (p, (x, y)) in m.vertices.iter().zip(expected) {
        assert!(p.distance(dvec3(x, y, 0.)) < 1e-4, "{p}");
    }
    assert_eq!(m.faces[0].vertices, [0, 2, 3, 4, 5, 6, 7, 1]);
}

/// Close, not exact: the measured number of points, or one fewer (FZC-10).
#[test]
fn a_small_angle_follows_the_bends() {
    for (angle, measured) in [(FIVE_DEGREES, 24), (0.05, 28)] {
        let m = frozen(curve(&BEZIER, CurveKind::Bezier), angle, false);
        let points = m.vertices.len();
        assert!(points.abs_diff(measured) <= 1, "{angle}: {points}");
        // Every point lies on the curve.
        let own: Vec<DVec3> = BEZIER.iter().map(|&(x, y)| dvec3(x, y, 0.)).collect();
        let fine = curves::sample(&own, CurveKind::Bezier, false, 4000);
        for p in &m.vertices {
            let off = fine.iter().map(|q| q.distance(*p)).fold(f64::MAX, f64::min);
            assert!(off < 1e-3, "{p} is {off} off the curve");
        }
        // Size makes no difference.
        let big: Vec<(f64, f64)> = BEZIER
            .iter()
            .map(|&(x, y)| (x * 1000., y * 1000.))
            .collect();
        let big = frozen(curve(&big, CurveKind::Bezier), angle, false);
        assert_eq!(big.vertices.len(), points);
    }
}

#[test]
fn a_straight_curve_gets_no_points_inside() {
    let points = [(0., 0.), (0.3, 0.), (0.7, 0.), (1., 0.)];
    for kind in [CurveKind::Bezier, CurveKind::BSpline] {
        let m = frozen(curve(&points, kind), FIVE_DEGREES, false);
        assert_eq!(m.vertices, [DVec3::ZERO, DVec3::X], "{kind:?}");
        assert_eq!(m.faces[0].vertices, [0, 1]);
    }
    // A Curve of two points leaves just the points.
    let m = frozen(curve(&[(0., 0.), (1., 0.)], CURVE), FIVE_DEGREES, false);
    assert_eq!(m.vertices, [DVec3::ZERO, DVec3::X]);
    assert!(m.faces.is_empty());
}

/// Ours: an S whose ends point the same way still gets its points (FZC-13).
#[test]
fn an_s_shaped_span_is_not_straight() {
    let points = [(0., 0.), (1., 1.), (0., -1.), (1., 0.)];
    let m = frozen(curve(&points, CurveKind::Bezier), FIVE_DEGREES, false);
    assert!(m.vertices.len() > 8, "{}", m.vertices.len());
}

#[test]
fn the_freeze_command_cuts_as_before() {
    let options = freeze::FreezeOptions::default();
    let scope = freeze::FreezeScope::All;
    let base = curve(&BEZIER, CurveKind::Bezier);
    let m = freeze::freeze(&base, &Default::default(), &options, &scope).unwrap();
    assert_eq!(m.vertices.len(), 3 * 36 + 1);
}
