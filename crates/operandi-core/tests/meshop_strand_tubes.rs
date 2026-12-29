//! Strand Tubes as a Mesh Stack op (`strand.tubes`): a thin tube round
//! each polyline, as thick as its "widths", with UVs root to tip.
use crate::mesh_stack_tools::{add, cube, ok, with_base};
use operandi_core::CurveKind;
use serde_json::json;

fn tubed(grow: serde_json::Value, tubes: serde_json::Value) -> operandi_core::Mesh {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "strand.grow", grow);
    add(&mut e, id, "strand.tubes", tubes);
    ok(&e, id)
}

#[test]
fn each_strand_becomes_a_tube_and_the_lines_go() {
    let m = tubed(
        json!({ "count": 5, "segments": 6, "keepSurface": false, "material": "Hair" }),
        json!({ "sides": 4 }),
    );
    assert!(
        (0..m.faces.len()).all(|f| !m.is_polyline(f)),
        "no lines left"
    );
    assert_eq!(m.faces.len(), 5 * 6 * 4, "spans × sides quads");
    assert_eq!(m.vertices.len(), 5 * 7 * 4, "a ring per point");
    assert!(m.faces.iter().all(|f| f.material == "Hair" && f.smooth));
    let kept = tubed(
        json!({ "count": 5, "segments": 6, "keepSurface": false }),
        json!({ "keepStrands": true }),
    );
    let lines = (0..kept.faces.len())
        .filter(|&f| kept.is_polyline(f))
        .count();
    assert_eq!(lines, 5, "Keep Strands keeps them");
}

#[test]
fn the_tube_is_as_thick_as_the_widths_root_to_tip() {
    let m = tubed(
        json!({ "count": 1, "segments": 4, "keepSurface": false, "lengthRandom": 0.0,
                "width": 0.004, "tipWidth": 0.5, "length": 0.2 }),
        json!({ "sides": 6, "widthScale": 2.0 }),
    );
    let ring = |i: usize| &m.vertices[i * 6..i * 6 + 6];
    let radius = |i: usize| {
        let r = ring(i);
        let centre = r.iter().copied().sum::<glam::DVec3>() / 6.0;
        r.iter().map(|p| p.distance(centre)).sum::<f64>() / 6.0
    };
    // Width 4 mm at the root, 2 mm at the tip, doubled, halved to a radius.
    assert!((radius(0) - 0.004).abs() < 1e-9, "root: {}", radius(0));
    assert!((radius(4) - 0.002).abs() < 1e-9, "tip: {}", radius(4));
}

#[test]
fn uvs_run_round_the_tube_and_from_root_to_tip() {
    let m = tubed(
        json!({ "count": 2, "segments": 3, "keepSurface": false }),
        json!({ "sides": 4, "uvMap": "Hair UV" }),
    );
    let rows = &m.uv_maps["Hair UV"];
    let vs: Vec<f64> = rows.iter().flatten().flatten().map(|uv| uv.y).collect();
    let us: Vec<f64> = rows.iter().flatten().flatten().map(|uv| uv.x).collect();
    assert_eq!(vs.iter().copied().fold(f64::MAX, f64::min), 0.0);
    assert_eq!(vs.iter().copied().fold(f64::MIN, f64::max), 1.0);
    assert!(us.iter().all(|&u| (0.0..=1.0).contains(&u)));
}

#[test]
fn a_mesh_without_lines_passes_through() {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "strand.tubes", json!({}));
    assert_eq!(ok(&e, id), cube());
}

/// `points` as one line element, tubed with four sides, 10 mm thick.
fn tubed_line(points: &[[f64; 3]], closed: bool, curve: CurveKind) -> operandi_core::Mesh {
    let mut mesh = operandi_core::Mesh {
        vertices: points.iter().map(|p| glam::DVec3::from(*p)).collect(),
        ..Default::default()
    };
    mesh.faces.push(operandi_core::Face {
        vertices: (0..points.len() as u32).collect(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    });
    let line = operandi_core::PolygonRepresentation::Polyline { closed, curve };
    mesh.attributes.representations.push(line);
    let (mut e, id) = with_base(mesh);
    add(
        &mut e,
        id,
        "strand.tubes",
        json!({ "sides": 4, "width": 0.01 }),
    );
    ok(&e, id)
}

const SQUARE: [[f64; 3]; 4] = [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]];

#[test]
fn a_closed_lines_tube_has_no_gap() {
    let m = tubed_line(&SQUARE, true, CurveKind::Line);
    assert_eq!(m.vertices.len(), 4 * 4);
    assert_eq!(m.faces.len(), 4 * 4, "a span back to the first point");
    // Every edge has a polygon on both sides.
    let mut sides = std::collections::BTreeMap::new();
    for f in &m.faces {
        let v = &f.vertices;
        for k in 0..v.len() {
            let (a, b) = (v[k], v[(k + 1) % v.len()]);
            *sides.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    assert!(sides.values().all(|n| *n == 2), "no open edge");
    let open = tubed_line(&SQUARE, false, CurveKind::Line);
    assert_eq!(open.faces.len(), 3 * 4, "an open line stays open");
}

#[test]
fn a_curves_tube_follows_the_curve_not_its_control_points() {
    // One Bezier span: its control points are 1 m up, the curve 0.75 m.
    let bezier = [[0., 0., 0.], [0., 1., 0.], [1., 1., 0.], [1., 0., 0.]];
    let m = tubed_line(&bezier, false, CurveKind::Bezier);
    let top = m.vertices.iter().map(|p| p.y).fold(0.0, f64::max);
    assert!((top - 0.755).abs() < 2e-3, "the tube tops out at {top}");
    // A closed two-point Bezier draws nothing.
    let none = tubed_line(&bezier[..2], true, CurveKind::Bezier);
    assert!(none.faces.iter().all(|f| f.vertices.len() == 4));
}
