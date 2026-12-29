//! Curve, B-Spline, Bezier, Sketch and the Pen on a tilted work plane
//! (#2306, WPT-17 to WPT-17d), clicked and typed. Real frames, the way the
//! pointer does it.
use crate::draw_tools::{DrawFields, DrawKind};
use crate::pen_interactive_ui::PenFields;
use crate::tests::{draw, pointer};
use crate::tool_form::ToolFields;
use crate::*;
use operandi_core::workplane_edit::from_edit_values;

const SIZE: Vec2 = vec2(1440., 900.);
/// The measured test plane.
const CENTER: DVec3 = DVec3::new(1.5, 0.7, -2.2);
const TILT: DVec3 = DVec3::new(25., 40., -15.);
/// Measured clicks: along the plane, and in the world (WPT-17b).
const CLICKED: [(DVec3, DVec3); 3] = [
    (
        DVec3::new(0.82, 0., 1.96),
        DVec3::new(3.2171, -0.1864, -1.3169),
    ),
    (
        DVec3::new(-1.49, 0., 2.67),
        DVec3::new(1.7268, -0.6747, 0.5217),
    ),
    (
        DVec3::new(-3.70, 0., 1.19),
        DVec3::new(-0.8588, -0.1074, 0.7817),
    ),
];
/// The measured places are written to four decimals.
const MEASURED: f64 = 1e-4;
/// Our rounding step at this zoom.
const ROUNDED: f64 = 0.05;
const ON_PLANE: f64 = 1e-9;

fn setup(start: impl Fn(&mut Operandi)) -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::Workplane(from_edit_values(CENTER, TILT).unwrap()));
    a.units_preferences.rounding = units_preferences::Rounding::Normal;
    a.camera.distance = 14.;
    start(&mut a);
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) {
    for events in [
        vec![Event::PointerMoved(from)],
        vec![pointer(from, true, Modifiers::NONE)],
        vec![Event::PointerMoved(from + (to - from) / 2.)],
        vec![Event::PointerMoved(to)],
        vec![pointer(to, false, Modifiers::NONE)],
        vec![],
    ] {
        draw(a, ctx, SIZE, events);
    }
}

fn screen(a: &Operandi, world: DVec3) -> Pos2 {
    a.camera.project(world, a.viewport_rect).unwrap().0
}

fn click_measured(a: &mut Operandi, ctx: &Context) {
    for (_, world) in CLICKED {
        let at = screen(a, world);
        drag(a, ctx, at, at);
    }
}

/// `p` lies on the plane, a whole number of rounding steps from its centre,
/// and no more than a step from `wanted` (along the plane).
#[track_caller]
fn check_click(a: &Operandi, p: DVec3, wanted: DVec3) {
    let own = a.shape_from_world(p);
    assert!(own.y.abs() < ON_PLANE, "off the plane: {own}");
    let step = a.rounding_step_at(p, a.viewport_rect).unwrap();
    assert!((own - wanted).length() < step, "{own} is not {wanted}");
    for steps in [own.x / step, own.z / step] {
        assert!((steps - steps.round()).abs() < 1e-6, "{own} at {step}");
    }
}

#[test]
fn the_measured_numbers_agree_with_the_plane() {
    let (a, _) = setup(|_| {});
    for (own, world) in CLICKED {
        assert!(a.shape_to_world(own).abs_diff_eq(world, MEASURED));
    }
}

/// WPT-17b, WPT-17c, WPT-17d.
#[test]
fn clicked_curve_points_land_on_the_tilted_plane() {
    for kind in [DrawKind::Curve, DrawKind::BSpline, DrawKind::Bezier] {
        let (mut a, ctx) = setup(|a| a.activate_draw(kind));
        click_measured(&mut a, &ctx);
        let tool = a.draw.clone().unwrap();
        let points = a.curve_points(&tool);
        let every = if kind == DrawKind::Bezier { 3 } else { 1 };
        assert_eq!(points.len().div_ceil(every), 3, "{kind:?}");
        for (p, (own, _)) in points.iter().step_by(every).zip(CLICKED) {
            check_click(&a, *p, own);
        }
        // The last point's fields read along the plane, the handles too.
        let shown = DrawFields::params(&a).unwrap().points;
        for p in &shown[shown.len() - every..] {
            assert!((*p - CLICKED[2].0).length() < ROUNDED, "{kind:?} {p}");
        }
    }
}

#[test]
fn a_typed_curve_point_runs_along_the_plane() {
    let (mut a, ctx) = setup(|a| a.activate_draw(DrawKind::Curve));
    click_measured(&mut a, &ctx);
    let tool = a.draw.clone().unwrap();
    let before = a.curve_points(&tool);
    let mut p = DrawFields::params(&a).unwrap();
    p.points[2] = DVec3::new(1., 0.2, 0.1);
    DrawFields::publish(&mut a, p).unwrap();
    let tool = a.draw.clone().unwrap();
    let after = a.curve_points(&tool);
    assert_eq!(after[..2], before[..2], "the others stay exactly");
    let typed = DVec3::new(2.4109, 0.8913, -2.6286);
    assert!(after[2].abs_diff_eq(typed, MEASURED), "{}", after[2]);
}

#[test]
fn a_dragged_curve_point_stays_on_the_plane() {
    let (mut a, ctx) = setup(|a| a.activate_draw(DrawKind::Curve));
    click_measured(&mut a, &ctx);
    let wanted = DVec3::new(1.5, 0., 1.);
    let from = screen(&a, CLICKED[0].1);
    let to = screen(&a, a.shape_to_world(wanted));
    drag(&mut a, &ctx, from, to);
    let tool = a.draw.clone().unwrap();
    let own = a.shape_from_world(a.curve_points(&tool)[0]);
    assert!(own.y.abs() < ON_PLANE, "{own}");
    assert!((own - wanted).length() < ROUNDED, "{own}");
}

#[test]
fn the_pen_draws_along_the_tilted_plane() {
    let (mut a, ctx) = setup(|a| {
        a.run(Command::Mode(Mode::Polygon));
        a.start_interactive_pen();
    });
    click_measured(&mut a, &ctx);
    let points = a
        .editor
        .session
        .pen_draft
        .as_ref()
        .unwrap()
        .points()
        .to_vec();
    assert_eq!(points.len(), 3);
    for (p, (own, _)) in points.iter().zip(CLICKED) {
        check_click(&a, *p, own);
    }
    let up = a.editor.scene.workplane_origin_frame().y_axis.truncate();
    assert!(a.pen_plane_normal().abs_diff_eq(up, ON_PLANE));

    // Typed, along the plane (WPT-17).
    a.fields.clear();
    let mut p = PenFields::params(&a).unwrap();
    assert!((p.point.unwrap() - CLICKED[2].0).length() < ROUNDED);
    p.point = Some(DVec3::new(1., 0.2, 0.1));
    PenFields::publish(&mut a, p).unwrap();
    let last = a.editor.session.pen_draft.as_ref().unwrap().points()[2];
    let typed = DVec3::new(2.4109, 0.8913, -2.6286);
    assert!(last.abs_diff_eq(typed, MEASURED), "{last}");
}

/// WPT-17e: dragging moves a point parallel to the plane, at its height.
#[test]
fn a_point_off_the_plane_keeps_its_height_when_dragged() {
    const HEIGHT: f64 = 0.5;
    let raised = DVec3::new(0.8, HEIGHT, 1.9);
    let wanted = DVec3::new(1.5, HEIGHT, 1.);
    let check = |a: &Operandi, p: DVec3| {
        let own = a.shape_from_world(p);
        assert!((own.y - HEIGHT).abs() < ON_PLANE, "{own}");
        assert!((own - wanted).length() < ROUNDED, "{own}");
    };

    let (mut a, ctx) = setup(|a| a.activate_draw(DrawKind::Curve));
    click_measured(&mut a, &ctx);
    let mut p = DrawFields::params(&a).unwrap();
    p.points[0] = raised;
    DrawFields::publish(&mut a, p).unwrap();
    let ends = [raised, wanted].map(|p| screen(&a, a.shape_to_world(p)));
    drag(&mut a, &ctx, ends[0], ends[1]);
    let tool = a.draw.clone().unwrap();
    check(&a, a.curve_points(&tool)[0]);

    let (mut a, ctx) = setup(|a| {
        a.run(Command::Mode(Mode::Polygon));
        a.start_interactive_pen();
    });
    click_measured(&mut a, &ctx);
    let mut p = PenFields::params(&a).unwrap();
    p.point = Some(raised);
    PenFields::publish(&mut a, p).unwrap();
    drag(&mut a, &ctx, ends[0], ends[1]);
    check(&a, a.editor.session.pen_draft.as_ref().unwrap().points()[2]);
}

/// WPT-17b; the stroke's later points aren't rounded (WPT-17d).
#[test]
fn a_sketched_stroke_lies_on_the_tilted_plane() {
    let (mut a, ctx) = setup(|a| a.activate_draw(DrawKind::Sketch));
    let ends = [CLICKED[0].1, CLICKED[2].1].map(|p| screen(&a, p));
    drag(&mut a, &ctx, ends[0], ends[1]);
    let stroke = a.draw.as_ref().unwrap().last_stroke.clone().unwrap();
    let end = a.shape_from_world(*stroke.samples.last().unwrap());
    assert!((end - CLICKED[2].0).length() < 2. * stroke.spacing, "{end}");
    let points = &a.editor.scene.active().unwrap().mesh.vertices;
    assert!(points.len() >= 2);
    for &p in points.iter() {
        assert!(a.shape_from_world(p).y.abs() < ON_PLANE);
    }
}
