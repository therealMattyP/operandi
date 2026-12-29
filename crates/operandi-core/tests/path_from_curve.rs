//! Follow Curve for the path tools (CX-Q-FOLLOW, provisional): the path
//! is copied from a curve already in the scene, in world space, and the
//! tool then works as with a drawn path.
use glam::DVec3;
use operandi_core::path_tools::from_curve::{self as path_from_curve, follows, scene_curves};
use operandi_core::path_tools::{PathKind, PathTool};
use operandi_core::*;

fn face(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: "M".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// A 0.2 × 0.2 quad facing +Y at the origin, plus an open curve of
/// `kind` through `points` (element 1).
fn quad_and_curve(points: &[DVec3], kind: CurveKind, closed: bool) -> Mesh {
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
    m.faces.push(face(vec![0, 1, 2, 3]));
    m.vertices.extend_from_slice(points);
    m.faces.push(face((4..4 + points.len() as u32).collect()));
    m.attributes.representations = vec![
        PolygonRepresentation::Face,
        PolygonRepresentation::Polyline {
            closed,
            curve: kind,
        },
    ];
    m.validate().unwrap();
    m
}

/// The quad alone.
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
    m.faces.push(face(vec![0, 1, 2, 3]));
    m
}

fn smooth() -> CurveKind {
    CurveKind::Curve {
        start_control: false,
        end_control: false,
    }
}

fn path3() -> Vec<DVec3> {
    vec![DVec3::ZERO, DVec3::new(0., 1., 0.), DVec3::new(1., 2., 0.)]
}

/// Four points: enough for a B-Spline.
fn path4() -> Vec<DVec3> {
    let mut p = path3();
    p.push(DVec3::new(2., 2., 0.));
    p
}

fn editor(mesh: Mesh) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e
}

fn run(e: &mut Editor, tool: Tool, set: impl FnOnce(&mut DuplicateParameters)) {
    e.dispatch(Command::Activate(tool)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    set(&mut p.duplicate);
    e.session.tweak_held = true;
    e.dispatch(Command::Preview(p)).unwrap();
    e.end_tweak();
    e.dispatch(Command::Drop).unwrap();
}

#[test]
fn lists_each_curve_with_its_kind_and_world_points() {
    let mut e = editor(quad_and_curve(&path3(), smooth(), false));
    e.scene.active_mut().unwrap().transform.translation = DVec3::new(5., 0., 0.);
    let curves = scene_curves(&e.scene);
    assert_eq!(curves.len(), 1, "the quad is not a curve");
    let c = &curves[0];
    assert_eq!(c.element, 1);
    assert!(c.label.ends_with(": Curve 1"), "{}", c.label);
    assert_eq!(c.path.kind, PathKind::Curve);
    assert!(!c.path.closed);
    assert!(c.path.points[2].distance(DVec3::new(6., 2., 0.)) < 1e-12);
}

#[test]
fn every_curve_kind_maps_to_its_path_kind() {
    let line = [
        DVec3::ZERO,
        DVec3::Y,
        DVec3::new(1., 1., 0.),
        DVec3::new(1., 2., 0.),
    ];
    for (kind, want) in [
        (CurveKind::Line, PathKind::Pen),
        (smooth(), PathKind::Curve),
        (CurveKind::BSpline, PathKind::BSpline),
    ] {
        let e = editor(quad_and_curve(&line, kind, false));
        assert_eq!(scene_curves(&e.scene)[0].path.kind, want, "{kind:?}");
    }
    let bezier = [
        DVec3::ZERO,
        DVec3::new(0., 0.3, 0.),
        DVec3::new(0., 0.7, 0.),
        DVec3::Y,
    ];
    let e = editor(quad_and_curve(&bezier, CurveKind::Bezier, false));
    assert_eq!(scene_curves(&e.scene)[0].path.kind, PathKind::Bezier);
}

#[test]
fn too_short_curves_and_hidden_items_are_left_out() {
    // Three points are too few for a B-Spline.
    let e = editor(quad_and_curve(&path3(), CurveKind::BSpline, false));
    assert!(scene_curves(&e.scene).is_empty());
    let mut e = editor(quad_and_curve(&path3(), smooth(), false));
    e.scene.active_mut().unwrap().visible = false;
    assert!(scene_curves(&e.scene).is_empty());
}

#[test]
fn following_copies_the_shape_and_keeps_the_path_options() {
    let e = editor(quad_and_curve(&path4(), CurveKind::BSpline, true));
    let c = &scene_curves(&e.scene)[0];
    let mut t = PathTool::default();
    t.curve.bank = 15.;
    t.curve.by_length = true;
    assert!(!follows(&t.curve, c));
    path_from_curve::follow(&mut t.curve, c).unwrap();
    assert!(follows(&t.curve, c));
    assert_eq!(t.curve.kind, PathKind::BSpline);
    assert!(t.curve.closed);
    assert_eq!(t.curve.bank, 15.);
    assert!(t.curve.by_length);
    // Editing a point makes it the user's own path again.
    t.curve.points[1].x += 0.5;
    assert!(!follows(&t.curve, c));
}

#[test]
fn curve_extrude_follows_the_existing_curve_and_undoes_in_one_step() {
    let mut e = editor(quad_and_curve(&path3(), smooth(), false));
    let before = e.scene.active().unwrap().mesh.to_owned_value();
    let c = scene_curves(&e.scene)[0].clone();
    e.scene.selection.faces = vec![0].into();
    run(&mut e, Tool::CurveExtrude, |d| {
        let t = &mut d.curve_extrude;
        path_from_curve::follow(&mut t.curve, &c).unwrap();
        t.steps.number = 4;
        t.steps.automatic = false;
    });
    let m = &e.scene.active().unwrap().mesh;
    // The quad, its 16 walls, the end cap and the untouched curve.
    assert_eq!(m.faces.len(), 1 + 16 + 1 + 1, "{}", m.faces.len());
    assert!(m.is_polyline(1), "the curve stays");
    // The end cap (selected) sits on the curve's last point.
    assert!(
        e.scene
            .selection
            .faces
            .iter()
            .any(|&f| m.center(f as usize).distance(DVec3::new(1., 2., 0.)) < 1e-9)
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.to_owned_value(), before);
}

#[test]
fn curve_clone_follows_the_existing_curve() {
    let mut e = editor(quad_and_curve(&path3(), smooth(), false));
    let c = scene_curves(&e.scene)[0].clone();
    e.scene.selection.faces = vec![0].into();
    run(&mut e, Tool::CurveClone, |d| {
        let t = &mut d.curve_clone;
        path_from_curve::follow(&mut t.curve, &c).unwrap();
        t.steps.number = 3;
        t.steps.automatic = false;
    });
    let m = &e.scene.active().unwrap().mesh;
    // The source counts as the first copy; the curve stays.
    assert!(m.faces.len() >= 4, "{}", m.faces.len());
    assert!(m.is_polyline(1));
}

/// The live tool's Curve Extrude path.
fn extrude_path(e: &Editor) -> &PathTool {
    &e.session
        .live
        .as_ref()
        .unwrap()
        .params
        .duplicate
        .curve_extrude
}

#[test]
fn ec01_ec33_a_selected_curve_becomes_the_path_on_the_first_click() {
    let mut e = editor(quad_and_curve(&path4(), CurveKind::BSpline, false));
    e.scene.active_mut().unwrap().transform.translation = DVec3::new(0., 0., 2.);
    // The curve first, then the polygon.
    e.scene.selection.faces = vec![1, 0].into();
    e.dispatch(Command::Activate(Tool::CurveExtrude)).unwrap();
    // EC-33: turning the tool on loads nothing ...
    assert!(extrude_path(&e).curve.points.is_empty());
    // ... the first click in empty space takes it (the view's call).
    let t = path_from_curve::click_curve(&e.session.live.as_ref().unwrap().base).unwrap();
    assert_eq!(t.kind, PathKind::BSpline);
    assert_eq!(t.points.len(), 4);
    assert!(t.points[3].distance(DVec3::new(2., 2., 2.)) < 1e-12);
    // Nothing selected but polygons, and no other mesh: a click starts a
    // drawn path as before.
    e.dispatch(Command::Drop).unwrap();
    e.scene.selection.faces = vec![0].into();
    assert!(path_from_curve::click_curve(&e.scene).is_none());
}

#[test]
fn ec33_the_first_click_takes_a_curve_from_a_background_mesh() {
    let mut e = editor(quad());
    let quad_item = e.scene.active().unwrap().id;
    e.scene.selection.faces = vec![0].into();
    // A second, visible mesh holding a curve, then the quad edited again.
    e.dispatch(Command::NewMesh).unwrap();
    let bg = e.scene.active().unwrap().id;
    e.scene.active_mut().unwrap().mesh = curve_only(&path3()).into();
    e.scene.selection.item = Some(quad_item);
    e.scene.selection.also.clear();
    e.scene.selection.faces = vec![0].into();
    let t = path_from_curve::click_curve(&e.scene).unwrap();
    assert_eq!(t.points, path3());
    // A hidden background mesh gives nothing.
    e.scene.item_mut(bg).unwrap().visible = false;
    assert!(path_from_curve::click_curve(&e.scene).is_none());
    // Nor does a selected one: it isn't in the background.
    e.scene.item_mut(bg).unwrap().visible = true;
    e.scene.selection.also = vec![bg].into();
    assert!(path_from_curve::click_curve(&e.scene).is_none());
}

#[test]
fn cpc01_the_curve_made_first_wins_wherever_it_is_listed() {
    let mut e = editor(quad());
    let quad_item = e.scene.active().unwrap().id;
    let moved = |by: f64| {
        path3()
            .iter()
            .map(|p| *p + DVec3::X * by)
            .collect::<Vec<_>>()
    };
    let mut made = Vec::new();
    for by in [10., 20.] {
        e.dispatch(Command::NewMesh).unwrap();
        made.push(e.scene.active().unwrap().id);
        e.scene.active_mut().unwrap().mesh = curve_only(&moved(by)).into();
    }
    e.scene.selection.item = Some(quad_item);
    e.scene.selection.also.clear();
    e.scene.selection.faces = vec![0].into();
    let taken = |e: &Editor| path_from_curve::click_curve(&e.scene).unwrap().points;
    assert_eq!(taken(&e), moved(10.));
    // The newer one listed above the older: still the older.
    let at = |e: &Editor, id| e.scene.items.iter().position(|i| i.id == id).unwrap();
    let (older, newer) = (at(&e, made[0]), at(&e, made[1]));
    e.scene.items.swap(older, newer);
    assert_eq!(taken(&e), moved(10.));
    // The same after saving and reopening, and a new item still counts as
    // the newest: the file keeps the id counter, so no id comes back.
    let next = e.scene.next_id;
    e.scene = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(taken(&e), moved(10.));
    assert_eq!(e.scene.next_id, next);
    assert!(made.iter().all(|&id| id < next));
    // The older one hidden: the newer.
    e.scene.item_mut(made[0]).unwrap().visible = false;
    assert_eq!(taken(&e), moved(20.));
}

#[test]
fn ec33_an_unselected_curve_in_the_edited_mesh_is_not_taken() {
    let mut e = editor(quad_and_curve(&path3(), smooth(), false));
    e.scene.selection.faces = vec![0].into();
    assert!(path_from_curve::click_curve(&e.scene).is_none());
}

/// A mesh holding just an open smooth curve through `points`.
fn curve_only(points: &[DVec3]) -> Mesh {
    let mut m = Mesh {
        vertices: points.to_vec(),
        ..Default::default()
    };
    m.faces.push(face((0..points.len() as u32).collect()));
    m.attributes.representations = vec![PolygonRepresentation::Polyline {
        closed: false,
        curve: smooth(),
    }];
    m.validate().unwrap();
    m
}

// ---- The live Mesh Stack op (EC-02, EC-30) ----

use crate::mesh_stack_tools::{add, with_base};
use operandi_core::mesh_stack::OpStatus;
use serde_json::json;

/// The quad alone in one item, a smooth curve through `path3()` in a
/// second item, and a Curve Extrude op on the quad following it.
fn live(values: serde_json::Value) -> (Editor, u64, u64) {
    let (mut e, id) = with_base(quad());
    e.scene.new_mesh().unwrap();
    let c = e.scene.items.last().unwrap().id;
    let points = Mesh {
        vertices: path3(),
        ..Default::default()
    };
    let made = curve_commands::make_curve(&points, &[0, 1, 2], false)
        .unwrap()
        .0;
    e.scene.item_mut(c).unwrap().mesh = made.into();
    let mut v = json!({ "curveItem": c, "number": 4, "auto": false });
    v.as_object_mut()
        .unwrap()
        .extend(values.as_object().unwrap().clone());
    add(&mut e, id, "curve.extrude.item", v);
    (e, id, c)
}

fn shown(e: &Editor, item: u64) -> Mesh {
    let s = e.evaluated(evaluate::Purpose::Final);
    s.item(item).unwrap().mesh.open().clone()
}

fn statuses(e: &Editor, item: u64) -> Vec<OpStatus> {
    e.mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap()
        .statuses
}

/// The point furthest along +Y: the end of the sweep.
fn far_end(m: &Mesh) -> DVec3 {
    m.vertices
        .iter()
        .copied()
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap()
}

#[test]
fn ec02_the_op_extrudes_along_another_items_curve() {
    let (e, id, _) = live(json!({}));
    let m = shown(&e, id);
    // 4 sections of 4 walls plus the end cap (Cap Start off keeps no
    // start cap: the quad becomes the open start).
    assert!(m.faces.len() >= 17, "{}", m.faces.len());
    let end = far_end(&m);
    // A corner of the 0.2 m end cap: within half its diagonal.
    assert!(end.distance(DVec3::new(1., 2., 0.)) < 0.15, "{end}");
    assert_eq!(statuses(&e, id), vec![OpStatus::Ok]);
}

#[test]
fn ec30_moving_the_curve_item_re_runs_the_op() {
    // Start at Source off: the sweep runs where the curve sits.
    let (mut e, id, c) = live(json!({ "local": false }));
    let before = far_end(&shown(&e, id));
    e.scene.item_mut(c).unwrap().transform.translation = DVec3::new(3., 0., 0.);
    let after = far_end(&shown(&e, id));
    assert!((after - before).distance(DVec3::new(3., 0., 0.)) < 1e-9);
}

#[test]
fn a_gone_path_item_passes_the_mesh_through_with_a_note() {
    let (mut e, id, c) = live(json!({}));
    e.scene.items.retain(|i| i.id != c);
    assert_eq!(shown(&e, id).faces.len(), 1);
    assert!(
        matches!(&statuses(&e, id)[0], OpStatus::Noted(n) if n[0].problem),
        "{:?}",
        statuses(&e, id)
    );
}

#[test]
fn ec26_curve_index_has_no_effect_and_a_curves_list_with_no_curve_passes_through() {
    let (e, id, _) = live(json!({ "index": 3 }));
    assert_eq!(statuses(&e, id), vec![OpStatus::Ok]);
    for list in ["5", "0 1", "all"] {
        let (e, id, _) = live(json!({ "curves": list }));
        assert_eq!(shown(&e, id).faces.len(), 1, "{list}: the source as it was");
        assert!(
            matches!(&statuses(&e, id)[0], OpStatus::Noted(n) if n[0].problem),
            "{list}: {:?}",
            statuses(&e, id)
        );
    }
}

#[test]
fn curve_clone_op_follows_a_path_item_too() {
    let (mut e, id) = with_base(quad());
    e.scene.new_mesh().unwrap();
    let c = e.scene.items.last().unwrap().id;
    let points = Mesh {
        vertices: path3(),
        ..Default::default()
    };
    let made = curve_commands::make_curve(&points, &[0, 1, 2], false)
        .unwrap()
        .0;
    e.scene.item_mut(c).unwrap().mesh = made.into();
    add(
        &mut e,
        id,
        "curve.clone.item",
        json!({ "curveItem": c, "number": 3, "auto": false }),
    );
    // Start at Source off (the op's value): the original stays and all 3
    // copies sit on the curve (EC-20, EC-23).
    assert_eq!(shown(&e, id).faces.len(), 4, "the source plus 3 copies");
}
