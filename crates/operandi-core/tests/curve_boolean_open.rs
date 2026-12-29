//! Curve Boolean with open straight curves (booleans/BOOLEAN-TYPES.md,
//! BTY-30..32, 34 and 60..76): a 2 m square round the origin in XZ and a line
//! through it, or two lines.
use crate::mesh_stack_tools::{add, ok, only, with_base};
use glam::DVec3;
use operandi_core::curve_boolean::{
    CurveBooleanOp::{self, *},
    CurveBooleanOptions, curve_boolean,
};
use operandi_core::*;
use serde_json::json;

type Flat = (Vec<(f64, f64)>, bool);
const ALL: [CurveBooleanOp; 4] = [Slice, Union, Intersect, Subtract];

fn xz(x: f64, z: f64) -> DVec3 {
    DVec3::new(x, 0., z)
}

fn square() -> Vec<DVec3> {
    vec![xz(-1., -1.), xz(1., -1.), xz(1., 1.), xz(-1., 1.)]
}

/// Enters at x -1, leaves at x 1, with a corner inside.
fn line() -> Vec<DVec3> {
    vec![xz(-2., 0.), xz(0., 0.), xz(2., 0.)]
}

/// The curves in one mesh, each with its own material "0", "1"...
fn mesh(curves: &[(Vec<DVec3>, bool)]) -> Mesh {
    let mut m = Mesh::default();
    for (i, (points, closed)) in curves.iter().enumerate() {
        let first = m.vertices.len() as u32;
        m.vertices.extend(points);
        m.faces.push(Face {
            vertices: (first..m.vertices.len() as u32).collect(),
            uv: None,
            material: i.to_string().as_str().into(),
            smooth: false,
            part: None,
            material_label: None,
        });
        let kind = PolygonRepresentation::Polyline {
            closed: *closed,
            curve: CurveKind::Line,
        };
        m.attributes.representations.push(kind);
    }
    m.validate().unwrap();
    m
}

fn square_first() -> Mesh {
    mesh(&[(square(), true), (line(), false)])
}

fn options(op: CurveBooleanOp) -> CurveBooleanOptions {
    CurveBooleanOptions {
        op,
        axis: 2,
        ..Default::default()
    }
}

fn trimmed(op: CurveBooleanOp) -> CurveBooleanOptions {
    CurveBooleanOptions {
        trim: true,
        merge: false,
        ..options(op)
    }
}

fn curves(m: &Mesh) -> Vec<Flat> {
    let round = |v: f64| (v * 1e6).round() / 1e6 + 0.;
    (0..m.faces.len())
        .map(|f| {
            let points = (m.faces[f].vertices.iter())
                .map(|&v| m.vertices[v as usize])
                .map(|p| (round(p.x), round(p.z)));
            let closed = matches!(
                m.attributes.representations[f],
                PolygonRepresentation::Polyline { closed: true, .. }
            );
            (points.collect(), closed)
        })
        .collect()
}

/// The curve that stays (BTY-60) and then the new ones.
fn after(m: &Mesh, selected: u32, o: CurveBooleanOptions) -> Vec<Flat> {
    let out = curve_boolean(m, &[selected], &o).unwrap();
    let other = 1 - selected as usize;
    let got = curves(&out);
    assert_eq!(got[0], curves(m)[other], "the unselected curve stays");
    let ids = |mesh: &Mesh, f: usize| {
        let vertices = &mesh.faces[f].vertices;
        vertices
            .iter()
            .map(|&v| mesh.vertices[v as usize])
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&out, 0), ids(m, other), "with its heights");
    let old = &out.faces[0].vertices;
    for new in &out.faces[1..] {
        let shares = new.vertices.iter().any(|v| old.contains(v));
        assert!(!shares, "BTY-62: never with the old curve");
    }
    got[1..].to_vec()
}

fn open(points: &[(f64, f64)]) -> Flat {
    (points.to_vec(), false)
}

fn new_square() -> Flat {
    let points = [
        (-1., -1.),
        (1., -1.),
        (1., 0.),
        (1., 1.),
        (-1., 1.),
        (-1., 0.),
    ];
    (points.to_vec(), true)
}

fn inside() -> Flat {
    open(&[(-1., 0.), (0., 0.), (1., 0.)])
}

fn outside() -> [Flat; 2] {
    [open(&[(-2., 0.), (-1., 0.)]), open(&[(1., 0.), (2., 0.)])]
}

#[test]
fn a_selected_square_against_a_line() {
    let m = square_first();
    let [left, right] = outside();
    assert_eq!(after(&m, 0, options(Slice)), [new_square()]);
    assert_eq!(after(&m, 0, options(Union)), [new_square(), left, right]);
    assert_eq!(after(&m, 0, options(Intersect)), [inside()]);
    assert_eq!(after(&m, 0, options(Subtract)), [new_square(), inside()]);
}

#[test]
fn a_selected_line_against_a_square() {
    let m = square_first();
    let [left, right] = outside();
    let sliced = open(&[(-2., 0.), (-1., 0.), (0., 0.), (1., 0.), (2., 0.)]);
    assert_eq!(after(&m, 1, options(Slice)), [sliced]);
    let union = after(&m, 1, options(Union));
    assert_eq!(union, [new_square(), left.clone(), right.clone()]);
    assert_eq!(after(&m, 1, options(Intersect)), [inside()]);
    assert_eq!(after(&m, 1, options(Subtract)), [left, right]);
}

#[test]
fn parts_keep_their_material_and_share_points() {
    // BTY-62/63, and BTY-64: Merge Curves makes no difference.
    let m = square_first();
    let out = curve_boolean(&m, &[1], &options(Union)).unwrap();
    let names: Vec<String> = out.faces.iter().map(|f| f.material.to_string()).collect();
    assert_eq!(names, ["0", "0", "1", "1"]);
    let ring = &out.faces[1].vertices;
    assert_eq!(ring[5], out.faces[2].vertices[1]);
    assert_eq!(ring[2], out.faces[3].vertices[0]);
    for (selected, op) in [0, 1].into_iter().flat_map(|s| ALL.map(|op| (s, op))) {
        let apart = CurveBooleanOptions {
            merge: false,
            ..options(op)
        };
        assert_eq!(
            curve_boolean(&m, &[selected], &apart).unwrap(),
            curve_boolean(&m, &[selected], &options(op)).unwrap()
        );
    }
}

#[test]
fn a_line_that_ends_inside_has_one_crossing() {
    // BTY-67, and Trim's half of BTY-32.
    let m = mesh(&[(square(), true), (vec![xz(-2., 0.), xz(0., 0.)], false)]);
    let [left, within] = [open(&[(-2., 0.), (-1., 0.)]), open(&[(-1., 0.), (0., 0.)])];
    let ring = (
        vec![(-1., -1.), (1., -1.), (1., 1.), (-1., 1.), (-1., 0.)],
        true,
    );
    assert_eq!(after(&m, 0, options(Union)), [ring.clone(), left.clone()]);
    assert_eq!(
        after(&m, 0, options(Subtract)),
        [ring.clone(), within.clone()]
    );
    assert_eq!(after(&m, 1, options(Intersect)), [within]);
    assert_eq!(after(&m, 1, options(Subtract)), [left]);
    assert_eq!(after(&m, 1, trimmed(Slice)), []);
    assert_eq!(after(&m, 1, trimmed(Union)), [ring]);
}

#[test]
fn a_line_that_ends_on_the_square_is_in_or_out_as_a_whole() {
    // BTY-68/69.
    let rest_inside = vec![xz(-1., 0.), xz(0., 0.), xz(0., 0.5)];
    let m = mesh(&[(square(), true), (rest_inside, false)]);
    let ring = (
        vec![(-1., -1.), (1., -1.), (1., 1.), (-1., 1.), (-1., 0.)],
        true,
    );
    let whole = open(&[(-1., 0.), (0., 0.), (0., 0.5)]);
    assert_eq!(after(&m, 0, options(Slice)), std::slice::from_ref(&ring));
    assert_eq!(
        after(&m, 0, options(Subtract)),
        [ring.clone(), whole.clone()]
    );
    assert_eq!(after(&m, 1, options(Slice)), std::slice::from_ref(&whole));
    assert_eq!(after(&m, 1, options(Subtract)), []);
    // Both ends on it.
    let across = vec![xz(-1., 0.), xz(0., 0.2), xz(1., 0.)];
    let both = mesh(&[(square(), true), (across, false)]);
    assert_eq!(after(&both, 1, options(Subtract)), []);
    assert_eq!(after(&both, 0, options(Slice)), [new_square()]);
    // On a corner, from outside: no new point.
    let corner = mesh(&[(square(), true), (vec![xz(1., 1.), xz(2., 1.5)], false)]);
    assert_eq!(
        after(&corner, 0, options(Slice)),
        [curves(&corner)[0].clone()]
    );
    let kept = open(&[(1., 1.), (2., 1.5)]);
    assert_eq!(after(&corner, 1, options(Subtract)), [kept]);
}

#[test]
fn trim_cuts_the_loose_ends_off() {
    // BTY-32, 73, 74.
    let m = square_first();
    assert_eq!(after(&m, 1, trimmed(Slice)), [inside()]);
    assert_eq!(after(&m, 1, trimmed(Union)), [new_square()]);
    assert_eq!(after(&m, 1, trimmed(Intersect)), []);
    assert_eq!(after(&m, 1, trimmed(Subtract)), []);
    let merged = CurveBooleanOptions {
        merge: true,
        ..trimmed(Subtract)
    };
    assert_eq!(after(&m, 1, merged), []);
    assert_eq!(after(&m, 0, trimmed(Slice)), [new_square()]);
    assert_eq!(after(&m, 0, trimmed(Union)), [new_square()]);
    assert_eq!(after(&m, 0, trimmed(Intersect)), []);
    assert_eq!(after(&m, 0, trimmed(Subtract)), [new_square()]);
}

#[test]
fn two_open_lines() {
    // BTY-31 and 75.
    let up = vec![xz(0.5, -1.), xz(0.5, 1.)];
    let once = mesh(&[(line(), false), (up, false)]);
    let first = open(&[(-2., 0.), (0., 0.), (0.5, 0.), (2., 0.)]);
    let second = open(&[(0.5, -1.), (0.5, 0.), (0.5, 1.)]);
    assert_eq!(
        after(&once, 0, options(Slice)),
        std::slice::from_ref(&first)
    );
    assert_eq!(
        after(&once, 0, options(Subtract)),
        std::slice::from_ref(&first)
    );
    assert_eq!(after(&once, 0, options(Union)), [first, second]);
    assert_eq!(after(&once, 0, options(Intersect)), []);
    for op in ALL {
        assert_eq!(after(&once, 0, trimmed(op)), [], "{op:?}");
    }
    // BTY-76: a U that crosses the line twice.
    let u = vec![xz(-1., 1.), xz(-1., -1.), xz(1., -1.), xz(1., 1.)];
    let twice = mesh(&[(line(), false), (u, false)]);
    let middle = open(&[(-1., 0.), (-1., -1.), (1., -1.), (1., 0.)]);
    assert_eq!(after(&twice, 0, trimmed(Slice)), [inside()]);
    assert_eq!(after(&twice, 0, trimmed(Subtract)), [inside()]);
    assert_eq!(after(&twice, 0, trimmed(Union)), [inside(), middle]);
    assert_eq!(after(&twice, 0, trimmed(Intersect)), []);
    let out = curve_boolean(&twice, &[0], &trimmed(Union)).unwrap();
    let (a, b) = (&out.faces[1].vertices, &out.faces[2].vertices);
    assert_eq!((a[0], a[2]), (b[0], b[3]), "they share both end points");
}

#[test]
fn heights_follow_the_first_curve_and_auto_lays_it_flat() {
    let raised: Vec<DVec3> = line().into_iter().map(|p| p + DVec3::Y).collect();
    let square_first = mesh(&[(square(), true), (raised.clone(), false)]);
    let line_first = mesh(&[(raised, false), (square(), true)]);
    let heights = |m: &Mesh, selected: u32, o| -> Vec<f64> {
        let out = curve_boolean(m, &[selected], &o).unwrap();
        let new = &out.faces[1].vertices;
        new.iter().map(|&v| out.vertices[v as usize].y).collect()
    };
    // BTY-71: the crossings are the inside part's ends.
    assert_eq!(heights(&square_first, 0, options(Intersect)), [0., 1., 0.]);
    assert_eq!(heights(&square_first, 1, options(Intersect)), [0., 1., 0.]);
    assert_eq!(heights(&line_first, 0, options(Intersect)), [1., 1., 1.]);
    assert_eq!(heights(&line_first, 1, options(Intersect)), [1., 1., 1.]);
    // BTY-72.
    let auto = CurveBooleanOptions {
        axis: 0,
        ..options(Intersect)
    };
    for m in [&square_first, &line_first] {
        for selected in 0..2 {
            let y = m.vertices[m.faces[selected].vertices[0] as usize].y;
            let got = heights(m, selected as u32, auto);
            assert!(got.iter().all(|h| (h - y).abs() < 1e-12), "{got:?}");
        }
    }
}

#[test]
fn every_axis_and_a_tilted_plane_give_the_same() {
    // BTY-70: X and Z like Y; Auto finds the curves' own plane.
    let flat = square_first();
    let tilt = glam::DQuat::from_axis_angle(DVec3::new(1., 0.4, 0.2).normalize(), 0.7);
    let onto_x = glam::DQuat::from_rotation_z(-std::f64::consts::FRAC_PI_2);
    let onto_z = glam::DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2);
    for (axis, turn) in [(0, tilt), (1, onto_x), (3, onto_z), (0, onto_z)] {
        let mut turned = flat.clone();
        for p in &mut turned.vertices {
            *p = turn * *p;
        }
        for (selected, op) in [0, 1].into_iter().flat_map(|s| ALL.map(|op| (s, op))) {
            let o = CurveBooleanOptions {
                axis,
                ..options(op)
            };
            let mut got = curve_boolean(&turned, &[selected], &o).unwrap();
            for p in &mut got.vertices {
                *p = turn.inverse() * *p;
            }
            let want = curve_boolean(&flat, &[selected], &options(op)).unwrap();
            assert_eq!(curves(&got), curves(&want), "{axis} {op:?}");
        }
    }
}

#[test]
fn self_intersection_adds_points_where_a_curve_crosses_itself() {
    // BTY-34: also a single curve.
    let bow = vec![xz(-1., -1.), xz(1., 1.), xz(1., -1.), xz(-1., 1.)];
    let o = CurveBooleanOptions {
        self_intersection: true,
        ..options(Slice)
    };
    for closed in [false, true] {
        let m = mesh(&[(bow.clone(), closed)]);
        let got = curves(&curve_boolean(&m, &[0], &o).unwrap());
        let want = [
            (-1., -1.),
            (0., 0.),
            (1., 1.),
            (1., -1.),
            (0., 0.),
            (-1., 1.),
        ];
        assert_eq!(got, [(want.to_vec(), closed)]);
    }
    // With another curve it gets those points too.
    let m = mesh(&[
        (square(), true),
        (bow.iter().map(|p| *p * 2.).collect(), false),
    ]);
    let got = after(&m, 1, o);
    assert_eq!(got[0].0.len(), 4 + 2 + 4);
    for op in [Union, Intersect, Subtract] {
        let o = CurveBooleanOptions { op, ..o };
        assert!(curve_boolean(&m, &[1], &o).is_err());
    }
}

#[test]
fn what_is_not_measured_is_refused() {
    let m = square_first();
    let fails = |m: &Mesh, selected: &[u32], o: CurveBooleanOptions, why: &str| {
        let e = curve_boolean(m, selected, &o).unwrap_err();
        assert!(e.contains(why), "{e}");
    };
    let clip = CurveBooleanOptions {
        clip: true,
        ..options(Union)
    };
    fails(&m, &[0], clip, "Clip");
    let merged = CurveBooleanOptions {
        merge: true,
        ..trimmed(Slice)
    };
    fails(&m, &[1], merged, "Merge Curves");
    fails(&m, &[0, 1], options(Slice), "no unselected curve");
    let mut smooth = m.clone();
    smooth.attributes.representations[1] = PolygonRepresentation::Polyline {
        closed: false,
        curve: CurveKind::Bezier,
    };
    fails(&smooth, &[0], options(Slice), "straight");
    let three = mesh(&[(square(), true), (line(), false), (line(), false)]);
    fails(&three, &[1], options(Slice), "just one other");
    let along = mesh(&[(square(), true), (vec![xz(-2., 1.), xz(2., 1.)], false)]);
    fails(&along, &[0], options(Slice), "run along each other");
    let apart = mesh(&[(line(), false), (vec![xz(5., 0.), xz(5., 1.)], false)]);
    fails(&apart, &[0], options(Slice), "don't cross");
    let mut bent = m.clone();
    bent.vertices[5].y = 0.5;
    bent.vertices[6].z = 0.3;
    let auto = CurveBooleanOptions {
        axis: 0,
        ..options(Slice)
    };
    fails(&bent, &[0], auto, "Set Axis");
}

#[test]
fn an_open_curve_beside_closed_ones_is_left_alone() {
    // As before: closed curves cut with closed curves.
    let other = square().into_iter().map(|p| p + xz(1., 1.)).collect();
    let m = mesh(&[(square(), true), (other, true), (line(), false)]);
    let got = curves(&curve_boolean(&m, &[0], &options(Union)).unwrap());
    assert_eq!(got.len(), 3);
    assert_eq!(got[..2], curves(&m)[1..]);
    assert_eq!(got[2].0.len(), 8);
}

#[test]
fn the_command_is_one_undo_step_and_the_step_matches_it() {
    let m = square_first();
    let (mut e, _) = with_base(m.clone());
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![1].into();
    let steps = e.history.undo.len();
    e.dispatch(Command::CurveBoolean(options(Union))).unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
    assert!(e.scene.selection.faces.is_empty());
    let done = e.scene.active().unwrap().mesh.clone();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, m);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, done);
    // BTY-35.
    for (mode, op) in ALL.into_iter().enumerate() {
        for trim in [false, true] {
            let (mut e, id) = with_base(m.clone());
            let values = json!({ "mode": mode, "axis": 2, "trim": trim });
            let step = add(&mut e, id, "curveBoolean.meshop.item", values);
            only(&mut e, step, "1");
            let o = if trim { trimmed(op) } else { options(op) };
            assert_eq!(ok(&e, id), curve_boolean(&m, &[1], &o).unwrap());
        }
    }
}
