//! Curves in Vertex, Edge and Polygon mode (#1443, #1444): Delete takes a
//! selected control point out of its curve, a short curve goes, a Bezier
//! anchor goes with its handles, a selected curve element deletes in
//! Polygon mode, and an Edge-mode double-click on a span selects the whole
//! curve.
use glam::DVec3;
use operandi_core::*;

fn curve_edit(points: Vec<DVec3>, kind: CurveKind) -> Command {
    Command::SetCurve(Box::new(CurveEdit {
        item: None,
        face: None,
        points,
        closed: false,
        kind,
        fill: Default::default(),
        label: "Curve".into(),
    }))
}

const CURVE: CurveKind = CurveKind::Curve {
    start_control: false,
    end_control: false,
};

/// An empty mesh holding one open curve through `count` points on X.
fn with_curve(count: usize, kind: CurveKind) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let points = (0..count).map(|i| DVec3::new(i as f64, 0., 0.)).collect();
    e.dispatch(curve_edit(points, kind)).unwrap();
    e.history.undo.clear();
    e
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

fn delete_points(e: &mut Editor, points: &[u32]) -> Result<()> {
    e.scene.selection.mode = Mode::Vertex;
    e.scene.selection.vertices = points.to_vec().into();
    e.dispatch(Command::DeleteComponents)
}

#[test]
fn delete_takes_a_point_out_of_its_curve_as_one_undo_step() {
    let mut e = with_curve(4, CURVE);
    delete_points(&mut e, &[1]).unwrap();
    let m = mesh(&e);
    assert_eq!(m.faces.len(), 1);
    assert_eq!(m.faces[0].vertices.len(), 3);
    assert_eq!(m.vertices.len(), 3, "the point went");
    assert!(m.is_polyline(0), "still a curve");
    assert!(m.vertices.iter().all(|p| p.x != 1.), "{:?}", m.vertices);
    assert_eq!(e.history.undo.len(), 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e).faces[0].vertices.len(), 4);
}

#[test]
fn a_curve_left_with_one_point_goes() {
    let mut e = with_curve(2, CURVE);
    delete_points(&mut e, &[0]).unwrap();
    let m = mesh(&e);
    assert!(m.faces.is_empty() && m.vertices.is_empty(), "{m:?}");
}

#[test]
fn a_bezier_anchor_goes_with_its_handles() {
    // Open Bezier with three anchors: a0 out0 in1 a1 out1 in2 a2.
    let mut e = with_curve(7, CurveKind::Bezier);
    delete_points(&mut e, &[3]).unwrap();
    let m = mesh(&e);
    assert_eq!(m.faces.len(), 1);
    let xs: Vec<f64> = m.faces[0]
        .vertices
        .iter()
        .map(|&v| m.vertices[v as usize].x)
        .collect();
    assert_eq!(xs, [0., 1., 5., 6.], "a0 out0 in2 a2");
    assert_eq!(m.vertices.len(), 4, "the handles went too");
    // A selected handle takes its anchor.
    let mut e = with_curve(7, CurveKind::Bezier);
    delete_points(&mut e, &[4]).unwrap();
    assert_eq!(mesh(&e).faces[0].vertices.len(), 4);
}

#[test]
fn a_surface_polygon_still_goes_with_its_point() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    e.synchronize_identities().unwrap();
    e.dispatch(curve_edit(
        vec![DVec3::X * 3., DVec3::X * 4., DVec3::X * 5.],
        CURVE,
    ))
    .unwrap();
    delete_points(&mut e, &[0, 9]).unwrap();
    let m = mesh(&e);
    assert_eq!(m.faces.len(), 3 + 1, "three box sides and the curve");
    assert_eq!(m.faces[3].vertices.len(), 2);
    m.validate().unwrap();
}

#[test]
fn a_selected_curve_deletes_in_polygon_mode() {
    let mut e = with_curve(4, CURVE);
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![0].into();
    e.dispatch(Command::DeleteComponents).unwrap();
    let m = mesh(&e);
    assert!(m.faces.is_empty() && m.vertices.is_empty(), "{m:?}");
}

#[test]
fn double_click_on_a_curve_span_selects_the_whole_curve() {
    let mut e = with_curve(4, CURVE);
    let item = e.scene.active().unwrap().id;
    e.scene.selection.mode = Mode::Edge;
    e.dispatch(Command::SelectEdgeLoop {
        item,
        a: 1,
        b: 2,
        add: false,
    })
    .unwrap();
    let mut edges = e.scene.selection.edges.to_vec();
    edges.sort();
    assert_eq!(edges, [(0, 1), (1, 2), (2, 3)]);
}
