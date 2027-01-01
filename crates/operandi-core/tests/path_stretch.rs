//! Extrude along an existing curve, spec v1.1: Start, End and Slide
//! (EC-21), Start at Source (EC-20), Align to Normal (EC-24), closed
//! curves (EC-27) and several curves (EC-26).
use glam::DVec3;
use operandi_core::curve_ops::{CurveExtrudeOp, PathOp};
use operandi_core::path_tools::{self, PathKind, PathStretch, PathTool, sections};
use operandi_core::*;
use serde_json::json;

use crate::mesh_stack_tools::{add, with_base};

/// A straight 2 m path up +Y through three points, of `kind`.
fn straight(kind: PathKind) -> PathTool {
    let mut t = PathTool::default();
    t.curve.kind = kind;
    t.curve.points = vec![DVec3::ZERO, DVec3::Y, DVec3::new(0., 2., 0.)];
    t.curve.by_length = true;
    t.steps.number = 4;
    t
}

fn stretch(start: f64, end: f64, slide: f64) -> PathStretch {
    PathStretch { start, end, slide }
}

fn ys(t: &PathTool, sweep: bool) -> Vec<f64> {
    sections(t, sweep)
        .unwrap()
        .iter()
        .map(|s| s.position.y)
        .collect()
}

fn close(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

#[test]
fn the_whole_stretch_is_the_path_as_before() {
    let t = straight(PathKind::Curve);
    assert_eq!(t.curve.stretch, stretch(0., 1., 0.));
    assert!(close(&ys(&t, true), &[0., 0.5, 1., 1.5, 2.]));
}

#[test]
fn start_and_end_keep_that_part_of_the_path_and_steps_fill_it() {
    let mut t = straight(PathKind::Curve);
    t.curve.stretch = stretch(0.25, 0.75, 0.);
    assert!(close(&ys(&t, true), &[0.5, 0.75, 1., 1.25, 1.5]));
    // A clone's Number copies both ends on, as over the whole path.
    assert!(close(&ys(&t, false), &[0.5, 5. / 6., 7. / 6., 1.5]));
}

#[test]
fn slide_moves_the_stretch_and_stops_at_the_path_end() {
    let mut t = straight(PathKind::Curve);
    t.curve.stretch = stretch(0., 0.5, 0.25);
    assert!(close(&ys(&t, true), &[0.5, 0.75, 1., 1.25, 1.5]));
    // Past the end it shortens rather than wrapping round.
    t.curve.stretch = stretch(0., 0.5, 0.75);
    assert!(close(&ys(&t, true), &[1.5, 1.625, 1.75, 1.875, 2.]));
}

#[test]
fn start_and_end_are_held_to_the_path_and_swap_when_crossed() {
    let mut t = straight(PathKind::Curve);
    t.curve.stretch = stretch(1.5, -0.5, 0.);
    assert!(close(&ys(&t, true), &[0., 0.5, 1., 1.5, 2.]));
    t.curve.stretch = stretch(0.75, 0.25, 0.);
    assert!(close(&ys(&t, true), &[0.5, 0.75, 1., 1.25, 1.5]));
    t.curve.stretch = stretch(f64::NAN, 1., 0.);
    assert!(sections(&t, true).is_err());
}

#[test]
fn slide_past_an_open_paths_end_collapses_every_section_onto_it() {
    let mut t = straight(PathKind::Curve);
    t.curve.stretch = stretch(0., 1., 1.);
    assert!(close(&ys(&t, false), &[2.; 4]));
    t.curve.stretch = stretch(0., 1., -1.);
    assert!(close(&ys(&t, false), &[0.; 4]));
    // A piece with no length is not an error either.
    t.curve.stretch = stretch(0.5, 0.5, 0.);
    assert!(close(&ys(&t, false), &[1.; 4]));
}

#[test]
fn automatic_steps_keep_the_stretch_ends() {
    let mut t = straight(PathKind::Curve);
    t.steps.automatic = true;
    t.curve.stretch = stretch(0.25, 0.75, 0.);
    let y = ys(&t, true);
    assert!((y[0] - 0.5).abs() < 1e-6, "{y:?}");
    assert!((y[y.len() - 1] - 1.5).abs() < 1e-6, "{y:?}");
}

#[test]
fn a_pen_stretch_starts_and_ends_between_points() {
    // An L: 1 m up, then 1 m along +X.
    let mut t = PathTool::default();
    t.curve.kind = PathKind::Pen;
    t.curve.points = vec![DVec3::ZERO, DVec3::Y, DVec3::new(1., 1., 0.)];
    t.curve.stretch = stretch(0.25, 0.75, 0.);
    let s = sections(&t, true).unwrap();
    let p: Vec<DVec3> = s.iter().map(|s| s.position).collect();
    assert_eq!(p.len(), 3, "{p:?}");
    assert!(p[0].distance(DVec3::new(0., 0.5, 0.)) < 1e-9);
    assert!(p[1].distance(DVec3::Y) < 1e-9, "the corner is kept");
    assert!(p[2].distance(DVec3::new(0.5, 1., 0.)) < 1e-9);
    assert!(s[0].tangent.distance(DVec3::Y) < 1e-9);
    assert!(s[2].tangent.distance(DVec3::X) < 1e-9);
}

#[test]
fn a_stretch_of_a_closed_path_is_an_open_run() {
    // A 1 m square, closed: 4 m round.
    let mut t = PathTool::default();
    t.curve.kind = PathKind::Pen;
    t.curve.closed = true;
    t.curve.points = vec![
        DVec3::ZERO,
        DVec3::Y,
        DVec3::new(1., 1., 0.),
        DVec3::new(1., 0., 0.),
    ];
    t.curve.stretch = stretch(0., 0.5, 0.);
    let p: Vec<DVec3> = sections(&t, true)
        .unwrap()
        .iter()
        .map(|s| s.position)
        .collect();
    assert_eq!(p.len(), 3, "{p:?}");
    assert!(p[2].distance(DVec3::new(1., 1., 0.)) < 1e-9);
}

#[test]
fn ops_saved_before_the_stretch_load_as_the_whole_path() {
    let op = CurveExtrudeOp::default().0;
    let mut saved = serde_json::to_value(&op).unwrap();
    for key in ["start", "end", "slide"] {
        saved.as_object_mut().unwrap().remove(key);
    }
    let back: PathOp = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(back, op);
    assert_eq!((back.start, back.end, back.slide), (0., 1., 0.));
    // Align to Normal and Curves came later still: off and all curves.
    for key in ["orient", "curves"] {
        saved.as_object_mut().unwrap().remove(key);
    }
    let back: PathOp = serde_json::from_value(saved).unwrap();
    assert!(!back.align_normal && back.curves.is_empty());
}

/// A 0.2 m quad facing +Y at the origin.
fn quad() -> Mesh {
    let h = 0.1;
    let mut m = Mesh {
        vertices: vec![
            DVec3::new(-h, 0., -h),
            DVec3::new(-h, 0., h),
            DVec3::new(h, 0., h),
            DVec3::new(h, 0., -h),
        ],
        ..Default::default()
    };
    m.faces.push(Face {
        vertices: vec![0, 1, 2, 3],
        uv: None,
        material: "M".into(),
        smooth: false,
        part: None,
        material_label: None,
    });
    m
}

#[test]
fn ec21_the_live_op_sweeps_only_the_stretch_of_its_path_item() {
    let (mut e, id) = with_base(quad());
    e.scene.new_mesh().unwrap();
    let c = e.scene.items.last().unwrap().id;
    let points = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::Y, DVec3::new(0., 2., 0.)],
        ..Default::default()
    };
    let made = curve_commands::make_curve(&points, &[0, 1, 2], false)
        .unwrap()
        .0;
    e.scene.item_mut(c).unwrap().mesh = made.into();
    let op = add(
        &mut e,
        id,
        "curve.extrude.item",
        json!({ "curveItem": c, "number": 4, "auto": false, "byLength": true,
                "start": 0.25, "end": 0.75, "local": true }),
    );
    let shown = |e: &Editor| {
        let s = e.evaluated(evaluate::Purpose::Final);
        s.item(id).unwrap().mesh.open().clone()
    };
    let span = |m: &Mesh| {
        let y = m.vertices.iter().map(|v| v.y);
        (
            y.clone().fold(f64::INFINITY, f64::min),
            y.fold(f64::NEG_INFINITY, f64::max),
        )
    };
    // Start at Source on: the stretch's start sits on the
    // quad, so the sweep runs 1 m up from it, give or take the reference's
    // own error in measuring the path (CES-03: up to 0.65 % of its length).
    const CLOSE: f64 = 2e-3;
    let (lo, hi) = span(&shown(&e));
    assert!(lo.abs() < 1e-6 && (hi - 1.).abs() < CLOSE, "{lo} {hi}");
    // A longer stretch re-runs it; undo puts it back.
    let values = json!({ "end": 1. }).as_object().unwrap().clone();
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    let (_, hi) = span(&shown(&e));
    assert!((hi - 1.5).abs() < CLOSE, "{hi}");
    e.dispatch(Command::Undo).unwrap();
    let (_, hi) = span(&shown(&e));
    assert!((hi - 1.).abs() < CLOSE, "{hi}");
}

/// A closed 1 m square Pen path round the origin's corner: 4 m round.
fn square_loop() -> PathTool {
    let mut t = PathTool::default();
    t.curve.kind = PathKind::Pen;
    t.curve.closed = true;
    t.curve.points = vec![
        DVec3::ZERO,
        DVec3::Y,
        DVec3::new(1., 1., 0.),
        DVec3::new(1., 0., 0.),
    ];
    t
}

fn positions(t: &PathTool, sweep: bool) -> Vec<DVec3> {
    sections(t, sweep)
        .unwrap()
        .iter()
        .map(|s| s.position)
        .collect()
}

#[test]
fn slide_wraps_round_a_closed_path_and_a_piece_crosses_the_seam() {
    let mut t = square_loop();
    // Start 25 %, End 50 %, Slide 87.5 %: 12.5 % .. 37.5 %.
    t.curve.stretch = stretch(0.25, 0.5, 0.875);
    let p = positions(&t, true);
    assert!(p[0].distance(DVec3::new(0., 0.5, 0.)) < 1e-9, "{p:?}");
    assert!(
        p[p.len() - 1].distance(DVec3::new(0.5, 1., 0.)) < 1e-9,
        "{p:?}"
    );
    // 87.5 % .. 112.5 %: across the seam, round the first corner.
    t.curve.stretch = stretch(0., 0.25, 0.875);
    let p = positions(&t, true);
    assert_eq!(p.len(), 3, "{p:?}");
    assert!(p[0].distance(DVec3::new(0.5, 0., 0.)) < 1e-9, "{p:?}");
    assert!(p[1].distance(DVec3::ZERO) < 1e-9, "{p:?}");
    assert!(p[2].distance(DVec3::new(0., 0.5, 0.)) < 1e-9, "{p:?}");
    // The whole loop slid on stays a loop: a clone doesn't double the seam.
    t.curve.stretch = stretch(0., 1., 0.25);
    let p = positions(&t, false);
    assert_eq!(p.len(), 4, "{p:?}");
    assert!(p[0].distance(DVec3::Y) < 1e-9, "{p:?}");
}

#[test]
fn ec27_the_whole_closed_path_sweeps_a_ring_with_no_caps() {
    let mut t = square_loop();
    t.sweep.cap_start = true;
    t.sweep.cap_end = true;
    let r = path_tools::sweep_geometry(&quad(), &[0], &t).unwrap();
    // 4 walls on each of 4 sides, last ring joined to the first.
    assert_eq!(r.mesh.faces.len(), 16, "{}", r.mesh.faces.len());
    assert!(r.end_caps.is_empty());
    assert_eq!(r.mesh.vertices.len(), 16);
    // A piece of it is an open tube with both caps.
    t.curve.stretch = stretch(0., 0.5, 0.);
    let r = path_tools::sweep_geometry(&quad(), &[0], &t).unwrap();
    assert_eq!(r.end_caps.len(), 2);
}

/// A straight Curve path along +X from x 2 to 10, 4 steps.
fn along_x() -> PathTool {
    let mut t = PathTool::default();
    t.curve.points = vec![
        DVec3::new(2., 0., 0.),
        DVec3::new(6., 0., 0.),
        DVec3::new(10., 0., 0.),
    ];
    t.curve.by_length = true;
    t.steps.number = 4;
    t.sweep.cap_start = true;
    t.sweep.cap_end = true;
    t
}

/// A 0.2 m quad centred on `at`, facing +X.
fn quad_facing_x(at: DVec3) -> Mesh {
    let mut m = quad();
    for v in &mut m.vertices {
        *v = DVec3::new(v.y, v.x, v.z) + at;
    }
    m
}

#[test]
fn ec20_start_at_source_off_moves_the_polygons_onto_the_piece() {
    for (start, from) in [(0., 2.), (0.5, 6.)] {
        let mut t = along_x();
        t.steps.start_at_source = false;
        t.curve.stretch = stretch(start, 1., 0.);
        let r =
            path_tools::sweep_geometry(&quad_facing_x(DVec3::new(0., 5., 0.)), &[0], &t).unwrap();
        let m = &r.mesh;
        // Nothing left at the old place, nothing bridging from it.
        assert!(m.vertices.iter().all(|v| v.y.abs() < 0.2), "{start}");
        let lo = m.vertices.iter().map(|v| v.x).fold(f64::INFINITY, f64::min);
        assert!((lo - from).abs() < 1e-6, "{start}: {lo}");
        assert_eq!(m.faces.len(), 4 * 4 + 2, "{start}");
    }
    // On: the path moves so the piece's start sits on the polygons.
    let mut t = along_x();
    t.steps.start_at_source = true;
    t.curve.stretch = stretch(0.5, 1., 0.);
    let r = path_tools::sweep_geometry(&quad_facing_x(DVec3::new(0., 5., 0.)), &[0], &t).unwrap();
    let hi = r
        .mesh
        .vertices
        .iter()
        .map(|v| v.x)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!((hi - 4.).abs() < 1e-6, "{hi}");
    assert!(r.mesh.vertices.iter().all(|v| (v.y - 5.).abs() < 0.2));
}

/// Distinct x values (to 1e-6) among the points.
fn xs(m: &Mesh) -> usize {
    let mut x: Vec<i64> = m
        .vertices
        .iter()
        .map(|v| (v.x * 1e6).round() as i64)
        .collect();
    x.sort_unstable();
    x.dedup();
    x.len()
}

#[test]
fn ec24_align_to_normal_stands_a_flat_quad_up_along_the_path() {
    // Where each Curve Clone copy turns the quad's facing (+Y).
    let facings = |t: &PathTool| -> Vec<DVec3> {
        path_tools::clone_transforms(&quad(), &[0], t)
            .unwrap()
            .iter()
            .map(|m| m.transform_vector3(DVec3::Y).normalize())
            .collect()
    };
    let all = |v: Vec<DVec3>, want: DVec3| v.iter().all(|d| d.distance(want) < 1e-6);
    let mut t = along_x();
    t.steps.start_at_source = true;
    // Off: relative, the quad keeps lying flat on a straight path.
    assert!(all(facings(&t), DVec3::Y));
    // On: every copy stands up, facing along the path.
    t.steps.align_to_normal = true;
    assert!(all(facings(&t), DVec3::X));
    // Align to Path off: copies only move, whatever Align to Normal says.
    t.steps.align_to_path = false;
    assert!(all(facings(&t), DVec3::Y));
    // The sweep stands it up too: one x per section.
    t.steps.align_to_path = true;
    let up = path_tools::sweep_geometry(&quad(), &[0], &t).unwrap();
    assert_eq!(xs(&up.mesh), 5);
}

#[test]
fn ec24_a_source_facing_back_along_the_path_keeps_facing_back() {
    // Facing +X on a path towards -X: no turn.
    let mut t = along_x();
    t.curve.points.reverse();
    t.steps.start_at_source = true;
    t.steps.align_to_normal = true;
    let q = quad_facing_x(DVec3::ZERO);
    let r = path_tools::sweep_geometry(&q, &[0], &t).unwrap();
    assert_eq!(xs(&r.mesh), 5);
    // The start cap is the quad where it was.
    for v in &q.vertices {
        assert!(r.mesh.vertices.iter().any(|w| w.distance(*v) < 1e-9));
    }
}

/// The quad in one item and, in a second, straight curves up +Y from
/// each of `starts`; a Curve Extrude op on the quad follows them.
fn two_curves(values: serde_json::Value, starts: &[DVec3]) -> (Editor, u64, u64) {
    let (mut e, id) = with_base(quad());
    e.scene.new_mesh().unwrap();
    let c = e.scene.items.last().unwrap().id;
    let mut made = Mesh::default();
    for &s in starts {
        let first = made.vertices.len() as u32;
        made.vertices
            .extend([s, s + DVec3::Y, s + DVec3::new(0., 2., 0.)]);
        made = curve_commands::make_curve(&made, &[first, first + 1, first + 2], false)
            .unwrap()
            .0;
    }
    e.scene.item_mut(c).unwrap().mesh = made.into();
    let mut v = json!({ "curveItem": c, "number": 4, "auto": false });
    v.as_object_mut()
        .unwrap()
        .extend(values.as_object().unwrap().clone());
    add(&mut e, id, "curve.extrude.item", v);
    (e, id, c)
}

fn final_mesh(e: &Editor, id: u64) -> Mesh {
    let s = e.evaluated(evaluate::Purpose::Final);
    s.item(id).unwrap().mesh.open().clone()
}

#[test]
fn ec26_every_curve_of_the_path_item_by_default_and_curves_picks_them() {
    let starts = [DVec3::ZERO, DVec3::new(3., 0., 0.)];
    // Cap Start off: 16 walls and an end cap per curve.
    let (e, id, _) = two_curves(json!({ "local": false, "cap0": false }), &starts);
    let m = final_mesh(&e, id);
    assert_eq!(m.faces.len(), 2 * 17, "{}", m.faces.len());
    let hi = m
        .vertices
        .iter()
        .map(|v| v.x)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!((hi - 3.1).abs() < 1e-6, "{hi}");
    for list in ["1", "0,1", "1,0", "0-1", "...", ""] {
        let (e, id, _) = two_curves(
            json!({ "local": false, "cap0": false, "curves": list }),
            &starts,
        );
        let want = if list == "1" { 17 } else { 34 };
        assert_eq!(final_mesh(&e, id).faces.len(), want, "{list}");
    }
    let (e, id, _) = two_curves(
        json!({ "local": false, "cap0": false, "curves": "1" }),
        &starts,
    );
    let lo = final_mesh(&e, id)
        .vertices
        .iter()
        .map(|v| v.x)
        .fold(f64::INFINITY, f64::min);
    assert!((lo - 2.9).abs() < 1e-6, "only the second curve: {lo}");
}

#[test]
fn ec30_hiding_the_curve_mesh_changes_nothing() {
    let (mut e, id, c) = two_curves(json!({}), &[DVec3::ZERO]);
    let before = final_mesh(&e, id);
    e.scene.item_mut(c).unwrap().visible = false;
    assert_eq!(final_mesh(&e, id), before);
}
