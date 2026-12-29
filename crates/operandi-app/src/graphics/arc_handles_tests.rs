//! #2170: the drawn Arc's Start and End handles.
use crate::tests::box_app;
use crate::*;
use operandi_core::shapes::{ArcParameters, ShapeParameters};

const START: usize = 3;
const END: usize = 5;

fn rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))
}

/// An open, drawn quarter arc of radius 3 with the given plane normal.
fn drawn(normal: DVec3, start: DVec3) -> Operandi {
    let mut a = box_app();
    a.run(Command::ArmShape(ShapeKind::Arc));
    a.run(Command::ConfigureShape(ShapeParameters::Arc(
        ArcParameters {
            normal: normal.normalize(),
            start_direction: start.normalize(),
            radius: 3.,
            ..Default::default()
        },
    )));
    assert!(a.session_shape().is_some(), "{}", a.status);
    a
}

fn arc(a: &Operandi) -> ArcParameters {
    match &a.editor.session.shape.as_ref().unwrap().requested {
        ShapeParameters::Arc(arc) => arc.clone(),
        other => panic!("not an Arc: {other:?}"),
    }
}

/// Presses handle `id` a little off its middle and drags it by as much as
/// takes its middle to `to`.
fn drag_to(a: &mut Operandi, id: usize, to: DVec3) {
    let r = rect();
    let at = a.handles(r).into_iter().find(|h| h.0 == id).unwrap().2;
    let press = at + vec2(2., 1.);
    let Some(input::GestureKind::SessionHandle { id: hit, base }) =
        a.begin_session_handle(press, r)
    else {
        panic!("handle {id} didn't grab: {}", a.status);
    };
    assert_eq!(hit, id);
    let target = a.camera.project(to, r).unwrap().0;
    a.session_handle_drag(id, base, press, press + (target - at), r);
}

/// The point at `degrees` from +X towards +Z, `radius` out.
fn around(degrees: f64, radius: f64) -> DVec3 {
    let (s, c) = degrees.to_radians().sin_cos();
    DVec3::new(c, 0., s) * radius
}

/// A flat arc on the ground from +X to +Z.
fn flat() -> Operandi {
    let a = drawn(-DVec3::Y, DVec3::X);
    assert!((arc(&a).end() - around(90., 3.)).length() < 1e-9);
    a
}

/// Screen pixels are single precision; a pixel is about 0.02 here.
const NEAR: f64 = 0.05;

#[test]
fn the_end_handle_sets_the_angle_and_keeps_the_radius() {
    let mut a = flat();
    // Half again as far out as the radius: only the direction counts.
    drag_to(&mut a, END, around(45., 4.5));
    let after = arc(&a);
    assert!((after.angle - 45.).abs() < 1., "{after:?} {}", a.status);
    assert_eq!(after.radius, 3.);
    assert!((after.start() - around(0., 3.)).length() < 1e-9);
}

#[test]
fn the_start_handle_turns_the_whole_arc_and_sets_the_radius() {
    let mut a = flat();
    let side = arc(&a).normal;
    drag_to(&mut a, START, around(30., 2.));
    let after = arc(&a);
    assert_eq!(after.angle, 90., "{}", a.status);
    assert!((after.radius - 2.).abs() < NEAR, "{after:?}");
    assert!((after.start() - around(30., 2.)).length() < NEAR);
    assert!((after.end() - around(120., 2.)).length() < NEAR);
    // One big jump never changes sides.
    drag_to(&mut a, START, around(200., 3.));
    let after = arc(&a);
    assert_eq!((after.angle, after.normal), (90., side));
    assert!((after.end() - around(290., 3.)).length() < NEAR);
}

#[test]
fn an_arc_on_a_slant_has_both_handles_and_stays_in_its_plane() {
    let normal = DVec3::new(1., 2., 0.5);
    let mut a = drawn(normal, normal.any_orthogonal_vector());
    let before = arc(&a);
    let to = before.center + (before.start_direction * 2. + (before.end() - before.center)) * 0.8;
    drag_to(&mut a, END, to);
    let after = arc(&a);
    assert!(after.angle < 80. && after.angle > 10., "{after:?}");
    assert!((after.normal.dot(before.normal) - 1.).abs() < 1e-9);
    assert_eq!(after.radius, before.radius);
}

/// ARC-04: as with a typed End, the arc runs the short way round.
#[test]
fn past_half_a_circle_the_arc_runs_the_short_way_round() {
    let mut a = flat();
    drag_to(&mut a, END, around(240., 3.));
    let after = arc(&a);
    assert!((after.angle - 120.).abs() < 1., "{after:?} {}", a.status);
    assert!((after.end() - around(240., 3.)).length() < NEAR);
}

#[test]
fn reverse_keeps_the_handles_on_the_same_ends() {
    let mut a = flat();
    let before: Vec<_> = a.handles(rect()).into_iter().map(|h| (h.0, h.2)).collect();
    assert_eq!(arc(&a).drawn_angle(), 90.);
    let mut p = arc(&a);
    p.reverse = true;
    // The readout shows what is drawn: the rest of the circle.
    assert_eq!(p.drawn_angle(), 270.);
    assert!((p.middle() - around(225., 3.)).length() < 1e-9);
    a.run(Command::ConfigureShape(ShapeParameters::Arc(p)));
    let after: Vec<_> = a.handles(rect()).into_iter().map(|h| (h.0, h.2)).collect();
    assert_eq!(before, after);
    drag_to(&mut a, END, around(60., 3.));
    assert!(arc(&a).reverse);
    assert!((arc(&a).angle - 60.).abs() < 1.);
}

#[test]
fn a_dropped_arc_keeps_the_dragged_angle_and_undoes() {
    let mut a = flat();
    drag_to(&mut a, END, around(45., 3.));
    let end = arc(&a).end();
    a.run(Command::Drop);
    let has_end = |a: &Operandi| {
        let items = &a.editor.scene.items;
        items
            .iter()
            .flat_map(|i| i.mesh.vertices.iter())
            .any(|v| (*v - end).length() < 1e-6)
    };
    assert!(has_end(&a), "{}", a.status);
    a.run(Command::Undo);
    assert!(!has_end(&a));
}

#[test]
fn the_view_writes_the_angle_and_the_radius() {
    fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Vec(list) => list.iter().for_each(|s| texts(s, out)),
            egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
            _ => {}
        }
    }
    let mut a = flat();
    drag_to(&mut a, END, around(45., 3.));
    let ctx = Context::default();
    let frame = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.draw_arc_readout(ui.painter(), rect()));
    });
    let mut found = Vec::new();
    frame
        .shapes
        .iter()
        .for_each(|s| texts(&s.shape, &mut found));
    let angle = format!("{:.1}°", arc(&a).angle);
    let radius = operandi_core::units::format_distance(3.);
    assert_eq!(found, vec![angle, radius]);
}
