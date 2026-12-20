//! Curve Filled and Make UVs (spec pen-curves-2026-12-02, PC-04, PC-05).
use glam::{DVec2, DVec3};
use operandi_core::curve_edit::{CANT_FILL_OPEN, CurveFill};
use operandi_core::*;
use operandi_core::{curve_commands, curves};

const SQUARE: [DVec3; 4] = [
    DVec3::new(0., 0., 0.),
    DVec3::new(1., 0., 0.),
    DVec3::new(1., 1., 0.),
    DVec3::new(0., 1., 0.),
];

const CURVE: CurveKind = CurveKind::Curve {
    start_control: false,
    end_control: false,
};

fn edit(face: Option<u32>, closed: bool, fill: CurveFill) -> Command {
    Command::SetCurve(Box::new(CurveEdit {
        item: None,
        face,
        points: SQUARE.to_vec(),
        closed,
        kind: CURVE,
        fill,
        label: "Curve Options".into(),
    }))
}

fn filled(fill_face: Option<u32>) -> CurveFill {
    CurveFill {
        filled: true,
        make_uvs: false,
        fill_face,
    }
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

#[test]
fn filled_needs_closed_and_changes_nothing_when_refused() {
    let mut e = Editor::default();
    let err = e.dispatch(edit(None, false, filled(None))).unwrap_err();
    assert_eq!(err.to_string(), CANT_FILL_OPEN);
    assert!(e.scene.active().is_none_or(|i| i.mesh.faces.is_empty()));
}

#[test]
fn a_closed_filled_curve_gets_one_polygon_over_its_points() {
    let mut e = Editor::default();
    e.dispatch(edit(None, true, filled(None))).unwrap();
    let m = mesh(&e);
    // 4 points, 2 polygons: the fill, then the curve (still last).
    assert_eq!((m.vertices.len(), m.faces.len()), (4, 2));
    assert!(!m.is_polyline(0) && m.is_polyline(1));
    assert_eq!(m.faces[0].vertices, m.faces[1].vertices);
    assert_eq!(m.faces[0].vertices, vec![0, 1, 2, 3]);
}

#[test]
fn editing_a_filled_curve_replaces_its_fill_and_undo_brings_it_back() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::new(5., 0., 0.), DVec3::ONE, 0)
        .unwrap()
        .into();
    e.synchronize_identities().unwrap();
    e.dispatch(edit(None, true, filled(None))).unwrap();
    assert_eq!(mesh(&e).faces.len(), 8);
    // Edit again, replacing curve 7 and fill 6.
    e.dispatch(edit(Some(7), true, filled(Some(6)))).unwrap();
    assert_eq!((mesh(&e).vertices.len(), mesh(&e).faces.len()), (12, 8));
    // Filled off: the fill goes and the curve stays.
    let off = CurveFill {
        fill_face: Some(6),
        ..Default::default()
    };
    e.dispatch(edit(Some(7), true, off)).unwrap();
    let m = mesh(&e);
    assert_eq!((m.vertices.len(), m.faces.len()), (12, 7));
    assert!(m.is_polyline(6));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e).faces.len(), 8);
    // A polygon that isn't the fill (here a box side) is never removed.
    e.dispatch(edit(
        Some(7),
        true,
        CurveFill {
            fill_face: Some(0),
            ..Default::default()
        },
    ))
    .unwrap();
    assert_eq!(mesh(&e).faces.len(), 8);
}

fn uvs(m: &Mesh, face: usize) -> Vec<DVec2> {
    m.uv_maps["Texture"][face]
        .iter()
        .map(|uv| uv.unwrap())
        .collect()
}

#[test]
fn make_uvs_runs_v_along_the_curve() {
    let on = CurveFill {
        make_uvs: true,
        ..Default::default()
    };
    // Open: v = i / (n - 1).
    let mut e = Editor::default();
    e.dispatch(edit(None, false, on)).unwrap();
    let v: Vec<f64> = uvs(mesh(&e), 0).iter().map(|uv| uv.y).collect();
    assert_eq!(v, [0., 1. / 3., 2. / 3., 1.]);
    assert!(uvs(mesh(&e), 0).iter().all(|uv| uv.x == 0.));
    // Closed: v = i / n.
    let mut e = Editor::default();
    e.dispatch(edit(None, true, on)).unwrap();
    let v: Vec<f64> = uvs(mesh(&e), 0).iter().map(|uv| uv.y).collect();
    assert_eq!(v, [0., 0.25, 0.5, 0.75]);
    // Filled: the fill polygon is planar, the curve keeps its layout.
    let mut e = Editor::default();
    e.dispatch(edit(None, true, CurveFill { filled: true, ..on }))
        .unwrap();
    let m = mesh(&e);
    assert_eq!(uvs(m, 0), SQUARE.map(|p| p.truncate()).to_vec());
    assert_eq!(uvs(m, 1)[3].y, 0.75);
    // Off: no map.
    let mut e = Editor::default();
    e.dispatch(edit(None, false, CurveFill::default())).unwrap();
    assert!(!mesh(&e).uv_maps.contains_key("Texture"));
}

#[test]
fn filled_curves_save_and_load() {
    let mut e = Editor::default();
    e.dispatch(edit(
        None,
        true,
        CurveFill {
            filled: true,
            make_uvs: true,
            fill_face: None,
        },
    ))
    .unwrap();
    let json = serde_json::to_string(&e.scene).unwrap();
    let back: Scene = serde_json::from_str(&json).unwrap();
    assert_eq!(back, e.scene);
}

/// A closed Bezier over SQUARE's corners, stored as knot, in, out per point
/// with handles pulled out so the drawn curve bulges past the knots.
fn bezier_square() -> Vec<DVec3> {
    SQUARE
        .iter()
        .enumerate()
        .flat_map(|(i, &k)| {
            let next = SQUARE[(i + 1) % 4];
            let prev = SQUARE[(i + 3) % 4];
            let tangent = (next - prev) * 0.25;
            [k - tangent, k, k + tangent]
        })
        .collect()
}

fn bezier_edit(face: Option<u32>, fill: CurveFill) -> Command {
    Command::SetCurve(Box::new(CurveEdit {
        item: None,
        face,
        points: bezier_square(),
        closed: true,
        kind: CurveKind::Bezier,
        fill,
        label: "Bezier".into(),
    }))
}

#[test]
fn a_filled_bezier_fills_along_its_drawn_outline_not_its_handles() {
    // #1789 / CC-10: the fill follows the curve's shape.
    let mut e = Editor::default();
    e.dispatch(bezier_edit(None, filled(None))).unwrap();
    let m = mesh(&e);
    assert!(!m.is_polyline(0) && m.is_polyline(1), "fill, then curve");
    let stored = m.faces[1].vertices.len();
    let outline = curves::sample(
        &bezier_square(),
        CurveKind::Bezier,
        true,
        curve_commands::FILL_STEPS,
    );
    let corners: Vec<DVec3> = m.faces[0]
        .vertices
        .iter()
        .map(|&v| m.vertices[v as usize])
        .collect();
    assert_eq!(corners, outline);
    // The fill uses none of the curve's stored points (handles included).
    let curve: Vec<u32> = m.faces[1].vertices.clone();
    assert!(m.faces[0].vertices.iter().all(|v| !curve.contains(v)));
    assert_eq!(m.vertices.len(), stored + outline.len());
    m.validate().unwrap();
}

#[test]
fn editing_a_filled_bezier_replaces_its_outline_fill() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::new(5., 0., 0.), DVec3::ONE, 0)
        .unwrap()
        .into();
    e.synchronize_identities().unwrap();
    e.dispatch(bezier_edit(None, filled(None))).unwrap();
    let (points, faces) = (mesh(&e).vertices.len(), mesh(&e).faces.len());
    assert_eq!(faces, 8);
    // Edit again: the old fill and its outline points go, not doubled.
    e.dispatch(bezier_edit(Some(7), filled(Some(6)))).unwrap();
    assert_eq!(
        (mesh(&e).vertices.len(), mesh(&e).faces.len()),
        (points, faces)
    );
    // Filled off: only the fill and its own points go.
    let off = CurveFill {
        fill_face: Some(6),
        ..Default::default()
    };
    e.dispatch(bezier_edit(Some(7), off)).unwrap();
    assert_eq!((mesh(&e).vertices.len(), mesh(&e).faces.len()), (8 + 12, 7));
    // A box side is never taken for the fill.
    e.dispatch(bezier_edit(
        Some(6),
        CurveFill {
            fill_face: Some(0),
            ..Default::default()
        },
    ))
    .unwrap();
    assert_eq!(mesh(&e).faces.len(), 7);
}

#[test]
fn a_filled_bezier_gets_planar_uvs_on_its_outline() {
    let mut e = Editor::default();
    e.dispatch(bezier_edit(
        None,
        CurveFill {
            filled: true,
            make_uvs: true,
            fill_face: None,
        },
    ))
    .unwrap();
    let m = mesh(&e);
    let fill: Vec<DVec2> = m.faces[0]
        .vertices
        .iter()
        .map(|&v| m.vertices[v as usize].truncate())
        .collect();
    assert_eq!(uvs(m, 0), fill);
    assert_eq!(uvs(m, 1).len(), m.faces[1].vertices.len());
}
