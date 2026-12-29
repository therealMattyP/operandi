//! Make Polygon's types and Close Curve (MTS-01 and MTS-05, measured
//! 2026-12-22): what each makes from picked points, and that edges ignore
//! them.
use glam::DVec3;
use operandi_core::curves::CurveKind;
use operandi_core::*;
use serde_json::{Map, Value, json};

const CURVE: CurveKind = CurveKind::Curve {
    start_control: false,
    end_control: false,
};

fn line(curve: CurveKind, closed: bool) -> PolygonRepresentation {
    PolygonRepresentation::Polyline { closed, curve }
}

/// An editor in Vertex mode with `n` loose points round a circle, all picked
/// in order.
fn picked(n: u32) -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh {
        vertices: (0..n)
            .map(|i| {
                let angle = f64::from(i) * std::f64::consts::TAU / f64::from(n);
                DVec3::new(angle.cos(), angle.sin(), 0.)
            })
            .collect(),
        ..Default::default()
    }
    .into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = (0..n).collect::<Vec<_>>().into();
    e
}

/// A 3 x 3 grid of quads (points 0-15, row by row) in Edge mode.
fn grid(edges: &[(u32, u32)]) -> Editor {
    let mut mesh = Mesh::default();
    for y in 0..4 {
        for x in 0..4 {
            mesh.vertices
                .push(DVec3::new(f64::from(x), f64::from(y), 0.));
        }
    }
    for y in 0..3u32 {
        for x in 0..3 {
            let a = y * 4 + x;
            // The middle quad is left out: a four-sided hole.
            if (x, y) != (1, 1) {
                mesh.faces.push(Face {
                    vertices: vec![a, a + 1, a + 5, a + 4],
                    uv: None,
                    material: Default::default(),
                    smooth: false,
                    part: None,
                    material_label: None,
                });
            }
        }
    }
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = edges.to_vec().into();
    e
}

fn make(e: &mut Editor, kind: MakeType, close: bool) -> Result<()> {
    e.dispatch(Command::MakePolygonAs { kind, close })
}

/// The last polygon's points and type.
fn made(e: &Editor) -> (Vec<u32>, PolygonRepresentation) {
    let mesh = &e.scene.active().unwrap().mesh;
    let f = mesh.faces.len() - 1;
    let kind = mesh.attributes.representations.get(f).copied();
    (mesh.faces[f].vertices.clone(), kind.unwrap_or_default())
}

#[test]
fn each_type_makes_its_polygon_from_four_points() {
    use PolygonRepresentation as P;
    for (kind, close, want) in [
        (MakeType::Auto, false, P::Face),
        (MakeType::Auto, true, P::Face),
        (MakeType::Face, false, P::Face),
        (MakeType::Face, true, P::Face),
        (MakeType::Subdivs, false, P::Subdivs),
        (MakeType::Subdivs, true, P::Subdivs),
        (MakeType::CatmullClark, false, P::CatmullClark),
        (MakeType::CatmullClark, true, P::CatmullClark),
        (MakeType::Curve, false, line(CURVE, false)),
        (MakeType::Curve, true, line(CURVE, true)),
        (MakeType::Bezier, false, line(CurveKind::Bezier, false)),
        (MakeType::Polyline, false, line(CurveKind::Line, false)),
        (MakeType::Polyline, true, line(CurveKind::Line, true)),
    ] {
        let mut e = picked(4);
        let before = e.scene.clone();
        make(&mut e, kind, close).unwrap();
        assert_eq!(made(&e), (vec![0, 1, 2, 3], want), "{kind:?} {close}");
        // The new polygon is selected, the points aren't, the mode stays.
        assert_eq!(e.scene.selection.faces, vec![0], "{kind:?}");
        assert!(e.scene.selection.vertices.is_empty(), "{kind:?}");
        assert_eq!(e.scene.selection.mode, Mode::Vertex);
        // One undo step, and redo makes the same thing.
        let after = e.scene.clone();
        assert_eq!(e.history.undo.last().unwrap().label, "Make Polygon");
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(
            e.scene.active().unwrap().mesh,
            before.active().unwrap().mesh
        );
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(e.scene.active().unwrap().mesh, after.active().unwrap().mesh);
        // Save and reopen keep it.
        let saved = persistence::encode(&e.scene).unwrap();
        let reopened = persistence::decode(&saved).unwrap();
        assert_eq!(
            reopened.active().unwrap().mesh,
            after.active().unwrap().mesh
        );
    }
}

#[test]
fn one_and_two_points_make_a_point_or_a_line_whatever_the_type() {
    for kind in MakeType::ALL {
        for close in [false, true] {
            if kind == MakeType::Bezier && close {
                continue;
            }
            let mut e = picked(1);
            make(&mut e, kind, close).unwrap();
            assert_eq!(made(&e).0, vec![0], "{kind:?}");

            let mut e = picked(2);
            make(&mut e, kind, close).unwrap();
            // Only a closed Curve stays a Curve.
            let want = if kind == MakeType::Curve && close {
                line(CURVE, true)
            } else {
                line(CurveKind::Line, false)
            };
            assert_eq!(made(&e), (vec![0, 1], want), "{kind:?} {close}");
        }
    }
}

#[test]
fn a_bezier_takes_the_last_points_that_make_whole_spans() {
    for (n, want) in [(4, 0..4), (5, 1..5), (6, 2..6), (7, 0..7)] {
        let mut e = picked(n);
        make(&mut e, MakeType::Bezier, false).unwrap();
        assert_eq!(made(&e).0, want.collect::<Vec<u32>>(), "{n} points");
        // The points it leaves out stay in the mesh.
        assert_eq!(e.scene.active().unwrap().mesh.vertices.len(), n as usize);
    }
}

#[test]
fn a_refused_bezier_changes_nothing() {
    for (n, close) in [(3, false), (2, true), (4, true)] {
        let mut e = picked(n);
        let before = e.scene.clone();
        let steps = e.history.undo.len();
        assert!(make(&mut e, MakeType::Bezier, close).is_err());
        assert_eq!(e.scene, before);
        assert_eq!(e.history.undo.len(), steps);
    }
}

#[test]
fn edges_make_a_plain_face_whatever_the_type() {
    for edges in [
        // A chain along the border, the hole's rim, two edges at a corner.
        vec![(0, 1), (1, 2), (2, 3)],
        vec![(5, 6), (6, 10), (9, 10), (5, 9)],
        vec![(5, 6), (6, 10)],
    ] {
        let mut auto = grid(&edges);
        auto.dispatch(Command::MakePolygon).unwrap();
        assert_eq!(made(&auto).1, PolygonRepresentation::Face);
        for kind in MakeType::ALL {
            for close in [false, true] {
                let mut e = grid(&edges);
                make(&mut e, kind, close).unwrap();
                assert_eq!(e.scene, auto.scene, "{kind:?} {close} {edges:?}");
            }
        }
    }
}

#[test]
fn the_command_takes_type_and_close() {
    let run = |args: Value| {
        let mut e = picked(4);
        let args: Map<String, Value> = args.as_object().unwrap().clone();
        command_exec::run(&mut e, "poly.make", &args).map(|_| made(&e).1)
    };
    assert_eq!(run(json!({})), Ok(PolygonRepresentation::Face));
    assert_eq!(
        run(json!({"type": "psubdiv"})),
        Ok(PolygonRepresentation::CatmullClark)
    );
    assert_eq!(
        run(json!({"type": "curve", "close": true})),
        Ok(line(CURVE, true))
    );
    for refused in [
        json!({"type": "text"}),
        json!({"close": true}),
        json!({"type": "bezier", "close": true}),
    ] {
        assert!(run(refused.clone()).is_err(), "{refused}");
    }
}
