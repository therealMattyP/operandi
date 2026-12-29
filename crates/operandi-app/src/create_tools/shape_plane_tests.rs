//! Shapes drawn with the mouse on a tilted work plane (#2306, WPT-13): they
//! lie along the plane, and their handles and later drags follow it. Real
//! frames, the way the pointer does it.
use crate::tests::{draw, pointer};
use crate::*;
use operandi_core::workplane_edit::from_edit_values;

const SIZE: Vec2 = vec2(1440., 900.);
const CENTER: DVec3 = DVec3::new(0.5, 0.3, -0.4);
const TILT: DVec3 = DVec3::new(25., 40., -15.);
/// Pointer positions are whole-precision `f32` pixels.
const DRAWN: f64 = 1e-4;

fn setup(start: impl Fn(&mut Operandi)) -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::Workplane(from_edit_values(CENTER, TILT).unwrap()));
    a.camera.distance = 12.;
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

/// Where `p`, in the plane's axes, is on screen.
fn screen(a: &Operandi, p: DVec3) -> Pos2 {
    let world = a.editor.scene.workplane_origin_frame().transform_point3(p);
    a.camera.project(world, a.viewport_rect).unwrap().0
}

/// The box round the shape's points, in the plane's axes.
fn own_bounds(scene: &Scene) -> (DVec3, DVec3) {
    let back = scene.workplane_origin_frame().inverse();
    let points = scene.active().unwrap().mesh.vertices.iter();
    points
        .map(|&v| back.transform_point3(v))
        .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        })
}

#[track_caller]
fn close(a: DVec3, b: DVec3, what: &str) {
    assert!(a.abs_diff_eq(b, DRAWN), "{what}: {a} is not {b}");
}

fn params(a: &Operandi) -> Parameters {
    a.editor.session.live.as_ref().unwrap().params.clone()
}

#[test]
fn a_drawn_cube_lies_along_the_tilted_plane() {
    let (mut a, ctx) = setup(|a| a.activate(Tool::Box));
    let (from, to) = (DVec3::new(-0.5, 0., -1.), DVec3::new(1.5, 0., 0.5));
    let ends = (screen(&a, from), screen(&a, to));
    drag(&mut a, &ctx, ends.0, ends.1);
    let (lo, hi) = own_bounds(&a.editor.scene);
    close(lo, from, "near corner");
    close(hi, to, "far corner");
    let item = a.editor.scene.active().unwrap();
    assert_eq!(item.transform, operandi_core::Transform::default());

    // Its height: the square at the base's middle, up the plane's normal.
    let r = a.viewport_rect;
    let square = a.handles(r).into_iter().find(|h| h.0 == 6).unwrap().2;
    let middle = DVec3::new(0.5, 0., -0.25);
    assert!(square.distance(screen(&a, middle)) < 0.01, "on the base");
    let raised = screen(&a, middle + DVec3::Y);
    drag(&mut a, &ctx, square, raised);
    let (lo, hi) = own_bounds(&a.editor.scene);
    close(DVec3::new(lo.x, 0., lo.z), from, "the base stays");
    close(DVec3::new(hi.x, 0., hi.z), to, "the base stays");
    assert!(lo.y.abs() < DRAWN && hi.y > 0.5, "raised: {lo} {hi}");

    // Its X arrow moves it along the plane's X only.
    let arrow = a.handles(r).into_iter().find(|h| h.0 == 0).unwrap().2;
    let before = params(&a).position;
    let step = screen(&a, before + DVec3::X) - screen(&a, before);
    drag(&mut a, &ctx, arrow, arrow + step * 0.5);
    let moved = params(&a).position - before;
    assert!(moved.x > 0.2, "{moved}");
    close(
        DVec3::new(0., moved.y, moved.z),
        DVec3::ZERO,
        "only along X",
    );
}

#[test]
fn a_drawn_cylinder_stands_on_the_tilted_plane() {
    let (mut a, ctx) = setup(|a| a.activate(Tool::Cylinder));
    let ends = (
        screen(&a, DVec3::ZERO),
        screen(&a, DVec3::new(1., 0., 0.75)),
    );
    drag(&mut a, &ctx, ends.0, ends.1);
    let p = params(&a);
    close(p.position, DVec3::ZERO, "centred on the press");
    assert_eq!(p.radial_axis, 1, "along the plane's normal");
    let (lo, hi) = own_bounds(&a.editor.scene);
    close(hi - lo, DVec3::new(2., 0., 1.5), "size");
    // The +X square sits on the disc's edge and drags along the plane's X.
    let square = a
        .handles(a.viewport_rect)
        .into_iter()
        .find(|h| h.0 == 4)
        .unwrap()
        .2;
    assert!(square.distance(screen(&a, DVec3::X)) < 0.01);
}

#[test]
fn numeric_shapes_draw_and_move_on_the_tilted_plane() {
    type Start = (&'static str, fn(&mut Operandi));
    let starts: [Start; 4] = [
        ("Cone", |a| a.run(Command::ArmCone)),
        ("Ellipsoid", |a| a.run(Command::ArmEllipsoid)),
        ("Capsule", |a| a.run(Command::ArmShape(ShapeKind::Capsule))),
        ("Torus", |a| a.run(Command::ArmShape(ShapeKind::Torus))),
    ];
    for (what, start) in starts {
        let (mut a, ctx) = setup(start);
        let press = DVec3::new(0.25, 0., -0.5);
        let ends = (
            screen(&a, press),
            screen(&a, press + DVec3::new(0.8, 0., 0.8)),
        );
        drag(&mut a, &ctx, ends.0, ends.1);
        let (at, axis) = a.session_flat_base().expect(what);
        close(at, press, what);
        assert_eq!(axis, 1, "{what} stands on the plane");
        let preview = a.editor.tool_preview_display().expect(what);
        let (lo, hi) = own_bounds(&preview);
        assert!(lo.y.abs() < DRAWN && hi.y.abs() < DRAWN, "{what}: flat");
        // Its height handle is at the middle; up the screen raises it.
        let handle = a.session_height_handle(a.viewport_rect).expect(what);
        assert!(handle.distance(screen(&a, press)) < 0.01, "{what}");
        drag(&mut a, &ctx, handle, handle - vec2(0., 80.));
        let shape = a.session_shape().expect(what);
        assert!(shape.position.y > 0.01, "{what}");
        close(
            DVec3::new(shape.position.x, 0., shape.position.z),
            press,
            what,
        );
        // An arrow keeps to the plane's own X.
        let r = a.viewport_rect;
        let arrow = a.handles(r).into_iter().find(|h| h.0 == 0).unwrap();
        drag(&mut a, &ctx, arrow.2, arrow.2 + (arrow.2 - arrow.1) * 0.5);
        let moved = a.session_shape().expect(what).position - shape.position;
        assert!(moved.x > 0.01, "{what}: {moved}");
        close(DVec3::new(0., moved.y, moved.z), DVec3::ZERO, what);
    }
}

#[test]
fn a_placed_point_lands_under_the_pointer() {
    let (mut a, _) = setup(|a| {
        a.run(Command::Mode(Mode::Vertex));
        a.activate(Tool::VertexCreate);
    });
    let at = DVec3::new(0.75, 0., -0.5);
    let pos = screen(&a, at);
    assert!(a.vertex_click_at(pos, a.viewport_rect));
    close(params(&a).sketch_path[0], at, "typed along the plane");
    let world = a.editor.scene.active().unwrap().mesh.vertices[0];
    close(a.shape_from_world(world), at, "on the plane");
}

/// The snap target is in the world; the shape's corner lands on it in the
/// plane's own numbers.
#[test]
fn a_drawn_corner_snaps_to_a_point_on_the_plane() {
    let (mut a, ctx) = setup(|a| a.run(Command::Mode(Mode::Vertex)));
    let target = DVec3::new(1., 0., 0.75);
    a.run(Command::Activate(Tool::VertexCreate));
    let mut p = params(&a);
    p.sketch_path = vec![target];
    a.run(Command::Preview(p));
    a.run(Command::Drop);
    a.activate(Tool::Box);
    a.snapping.enabled = true;
    a.snapping.global = crate::snapping::Targets {
        vertex: true,
        ..crate::snapping::Targets::NONE
    };
    draw(&mut a, &ctx, SIZE, vec![]);
    let near = screen(&a, target) + vec2(4., 3.);
    let from = screen(&a, DVec3::new(-0.5, 0., -0.5));
    drag(&mut a, &ctx, from, near);
    let p = params(&a);
    let corner = p.position + p.size / 2.;
    assert!(corner.abs_diff_eq(target, 1e-9), "{corner} ({})", a.status);
}
