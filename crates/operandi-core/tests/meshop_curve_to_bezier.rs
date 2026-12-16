//! Curve To Bezier as a Mesh Stack op, checked against the measured spec
//! meshops-weight-poly-bezier-2026-12-16 (WPB-CB-01..07).
use crate::mesh_stack_tools::{add, ok, with_base};
use glam::DVec3;
use operandi_core::*;
use serde_json::{Value, json};

fn smooth_curve() -> CurveKind {
    CurveKind::Curve {
        start_control: false,
        end_control: false,
    }
}

fn curve_rep(closed: bool, curve: CurveKind) -> PolygonRepresentation {
    PolygonRepresentation::Polyline { closed, curve }
}

/// A mesh with one element per entry, each through its own new points.
fn mesh_of(elements: &[(Vec<DVec3>, PolygonRepresentation)]) -> Mesh {
    let mut m = Mesh::default();
    for (points, rep) in elements {
        let start = m.vertices.len() as u32;
        m.vertices.extend(points);
        m.faces.push(Face {
            vertices: (start..start + points.len() as u32).collect(),
            uv: None,
            material: "M".into(),
            smooth: false,
            part: None,
            material_label: None,
        });
        m.attributes.representations.push(*rep);
    }
    m.validate().unwrap();
    m
}

fn p(x: f64, z: f64) -> DVec3 {
    DVec3::new(x, 0., z)
}

fn convert(base: Mesh, values: Value) -> Mesh {
    let (mut e, id) = with_base(base);
    add(&mut e, id, "curveToBezier", values);
    ok(&e, id)
}

/// Element `f`'s anchors (in handle, knot, out handle).
fn anchors(m: &Mesh, f: usize, closed: bool) -> Vec<[DVec3; 3]> {
    let pts: Vec<DVec3> = m.faces[f]
        .vertices
        .iter()
        .map(|&v| m.vertices[v as usize])
        .collect();
    curves::bezier_anchors(&pts, closed)
}

fn near(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 1e-4
}

#[test]
fn curve_to_bezier_inner_handles_follow_the_unit_chords() {
    let pts = vec![p(0., 0.), p(1., 1.), p(2., 1.)];
    let m = convert(
        mesh_of(&[(pts.clone(), curve_rep(false, smooth_curve()))]),
        json!({}),
    );
    assert_eq!(
        m.attributes.representations[0],
        curve_rep(false, CurveKind::Bezier)
    );
    let a = anchors(&m, 0, false);
    assert_eq!(a.len(), 3);
    for (k, at) in a.iter().zip(&pts) {
        assert_eq!(k[1], *at, "a knot on every point");
    }
    // Chords at 45 and 0 degrees: the handle points at 22.5 degrees.
    let t = 22.5_f64.to_radians();
    let dir = DVec3::new(t.cos(), 0., t.sin());
    assert!(near(a[1][2], pts[1] + dir * 0.1), "{:?}", a[1]);
    assert!(near(a[1][0], pts[1] - dir * 0.1), "{:?}", a[1]);
    // In 200%, Out 50%.
    let m = convert(
        mesh_of(&[(pts.clone(), curve_rep(false, smooth_curve()))]),
        json!({ "inTanScale": 2.0, "outTanScale": 0.5 }),
    );
    let a = anchors(&m, 0, false);
    assert!(((a[1][0] - pts[1]).length() - 0.2).abs() < 1e-12);
    assert!(((a[1][2] - pts[1]).length() - 0.05).abs() < 1e-12);
    // Tangent Length 0 puts every handle on its knot.
    let m = convert(
        mesh_of(&[(pts, curve_rep(false, smooth_curve()))]),
        json!({ "length": 0.0 }),
    );
    assert!(
        anchors(&m, 0, false)
            .iter()
            .all(|k| k[0] == k[1] && k[2] == k[1])
    );
}

#[test]
fn curve_to_bezier_straight_rows_closed_curves_and_lines() {
    // A straight row: handles along the line.
    let row = vec![p(0., 0.), p(1., 0.), p(2., 0.)];
    let m = convert(
        mesh_of(&[(row.clone(), curve_rep(false, smooth_curve()))]),
        json!({ "length": 0.25 }),
    );
    let got: Vec<DVec3> = m.faces[0]
        .vertices
        .iter()
        .map(|&v| m.vertices[v as usize])
        .collect();
    let x = |v: f64| p(v, 0.);
    assert_eq!(
        got,
        vec![x(0.), x(0.25), x(0.75), x(1.), x(1.25), x(1.75), x(2.)]
    );
    assert_eq!(m.faces[0].material, "M");
    // A closed zigzag wraps round: knot 0 points at (-.526, .851).
    let zig = vec![p(0., 0.), p(1., 1.), p(2., 0.), p(3., 1.)];
    let m = convert(
        mesh_of(&[(zig, curve_rep(true, smooth_curve()))]),
        json!({}),
    );
    assert_eq!(
        m.attributes.representations[0],
        curve_rep(true, CurveKind::Bezier)
    );
    let a = anchors(&m, 0, true);
    assert_eq!(a.len(), 4);
    assert!(near(a[0][2], p(-0.0526, 0.0851)), "{:?}", a[0]);
    // A Line keeps every handle on its knot, whatever the length.
    let m = convert(
        mesh_of(&[(row, curve_rep(false, CurveKind::Line))]),
        json!({ "length": 0.5 }),
    );
    assert_eq!(
        m.attributes.representations[0],
        curve_rep(false, CurveKind::Bezier)
    );
    assert!(
        anchors(&m, 0, false)
            .iter()
            .all(|k| k[0] == k[1] && k[2] == k[1])
    );
}

#[test]
fn curve_to_bezier_index_counts_curves_and_the_bezier_goes_last() {
    let face = (
        vec![p(0., 5.), p(1., 5.), p(1., 6.)],
        PolygonRepresentation::Face,
    );
    let first = (
        vec![p(0., 0.), p(1., 0.)],
        curve_rep(false, CurveKind::Line),
    );
    let second = (
        vec![p(0., 2.), p(1., 3.), p(2., 2.)],
        curve_rep(false, smooth_curve()),
    );
    let third = (
        vec![p(0., 8.), p(1., 8.)],
        curve_rep(false, CurveKind::Line),
    );
    let base = mesh_of(&[face, first, second, third]);
    let m = convert(base.clone(), json!({ "index": 1 }));
    assert_eq!(m.faces.len(), 4);
    let reps = &m.attributes.representations;
    assert_eq!(
        reps[0],
        PolygonRepresentation::Face,
        "faces are never converted"
    );
    assert_eq!(reps[1], curve_rep(false, CurveKind::Line));
    assert_eq!(
        reps[2],
        curve_rep(false, CurveKind::Line),
        "the other curves keep their order"
    );
    assert_eq!(reps[3], curve_rep(false, CurveKind::Bezier));
    assert_eq!(
        anchors(&m, 3, false)[1][1],
        p(1., 3.),
        "curve 1 was the second curve"
    );
    // Out of range: nothing changes.
    assert_eq!(convert(base.clone(), json!({ "index": 3 })), base);
}

#[test]
fn curve_to_bezier_open_end_handles_match_the_measured_table() {
    // WPB-CB-05: start knot (0,0,0), out handle at length 0.1.
    for (pts, want) in [
        (
            [p(0., 0.), p(1., 1.), p(2., 0.), p(3., 1.)],
            p(0.0526, 0.0851),
        ),
        (
            [p(0., 0.), p(1., 1.), p(2., 1.), p(3., 1.)],
            p(0.0585, 0.0811),
        ),
        (
            [p(0., 0.), p(2., 0.), p(2., 2.), p(4., 2.)],
            p(0.0973, -0.023),
        ),
        (
            [p(0., 0.), p(1., 0.), p(1., 1.), p(3., 1.)],
            p(0.0973, -0.023),
        ),
    ] {
        let m = convert(
            mesh_of(&[(pts.to_vec(), curve_rep(false, smooth_curve()))]),
            json!({}),
        );
        let a = anchors(&m, 0, false);
        assert!(near(a[0][2], want), "{:?} vs {want:?}", a[0][2]);
        // The last knot mirrors it: reverse the curve and compare.
        let back: Vec<DVec3> = pts.iter().rev().copied().collect();
        let r = convert(
            mesh_of(&[(back, curve_rep(false, smooth_curve()))]),
            json!({}),
        );
        let ra = anchors(&r, 0, false);
        assert!(near(a[3][0] - a[3][1], ra[0][2] - ra[0][1]), "mirror");
    }
}
