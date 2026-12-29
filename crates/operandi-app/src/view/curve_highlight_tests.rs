//! The path tools light up the curve the next click will take as the path
//! (asked for in #2095). Two background curves, so the light has to pick.
use crate::path_tool_panel::PathMode;
use crate::tests::{draw, pointer};
use crate::*;
use operandi_core::CurveKind;
use operandi_core::path_tools::from_curve::path_of;

const SIZE: Vec2 = vec2(1440., 1000.);

/// Two bent curves in the ground plane, the first to the left of the second.
fn bent(x: f64) -> Vec<DVec3> {
    vec![
        DVec3::new(x, 0., -1.),
        DVec3::new(x + 0.4, 0., -0.4),
        DVec3::new(x + 0.4, 0., 0.4),
        DVec3::new(x, 0., 1.),
    ]
}

fn curve_mesh(points: Vec<DVec3>) -> operandi_core::Mesh {
    let mut mesh = operandi_core::Mesh::default();
    let edit = operandi_core::CurveEdit {
        item: None,
        face: None,
        points,
        closed: false,
        kind: CurveKind::BSpline,
        fill: Default::default(),
        label: "B-Spline".into(),
    };
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::SetCurve(Box::new(edit)));
    mesh.clone_from(&a.editor.scene.active().unwrap().mesh);
    mesh
}

/// A selected square being edited and two curves in other visible meshes,
/// seen from the top: the app, and the ids of the two curve items.
fn app(ctx: &Context) -> (Operandi, [u64; 2]) {
    theme::install(ctx);
    let mut a = Operandi::empty();
    let mut add = |name: &str, mesh: operandi_core::Mesh| {
        a.run(Command::NewMesh);
        let item = a.editor.scene.active_mut().unwrap();
        item.name = name.into();
        item.mesh = mesh.into();
        item.id
    };
    let mut square = operandi_core::Mesh::default();
    for (x, z) in [(-0.2, -0.2), (-0.2, 0.2), (0.2, 0.2), (0.2, -0.2)] {
        square.vertices.push(DVec3::new(x, 0., z));
    }
    square.faces.push(crate::tests::face(vec![0, 1, 2, 3]));
    let square = add("Square", square);
    let curves = [("First", -2.), ("Second", 1.5)].map(|(n, x)| add(n, curve_mesh(bent(x))));
    a.editor.scene.select_item(Some(square));
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    a.camera.view = View::Top;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 6.;
    draw(&mut a, ctx, SIZE, vec![]);
    (a, curves)
}

/// The points of the lit line in the frame with the pointer at `at`.
fn lit(a: &mut Operandi, ctx: &Context, at: Pos2) -> Vec<Pos2> {
    fn walk(shape: &egui::Shape, out: &mut Vec<Pos2>) {
        match shape {
            egui::Shape::Vec(list) => list.iter().for_each(|s| walk(s, out)),
            egui::Shape::LineSegment { points, stroke }
                if stroke.width == crate::path_tool_view::LIT_CURVE_WIDTH
                    && stroke.color == theme::viewport::rollover() =>
            {
                out.extend(points);
            }
            _ => {}
        }
    }
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    let frame = draw(a, ctx, SIZE, vec![]);
    let mut out = Vec::new();
    frame.shapes.iter().for_each(|s| walk(&s.shape, &mut out));
    out
}

/// Where item `id`'s curve is drawn in the view.
fn on_screen(a: &Operandi, id: u64) -> Vec<Pos2> {
    let item = a.editor.scene.item(id).unwrap();
    let world = a.editor.scene.world_matrix(id).unwrap();
    let path = path_of(&item.mesh, 0, world).unwrap();
    path.drawn()
        .iter()
        .map(|&p| a.camera.project(p, a.viewport_rect).unwrap().0)
        .collect()
}

fn covers(lit: &[Pos2], curve: &[Pos2]) -> bool {
    !lit.is_empty()
        && curve
            .iter()
            .all(|c| lit.iter().any(|l| l.distance(*c) < 0.5))
}

fn path_points(a: &Operandi, tool: Tool) -> Vec<DVec3> {
    let p = a.slice_params().unwrap();
    (crate::path_tool_panel::lens(tool).0)(&p)
        .curve
        .points
        .clone()
}

/// An empty spot in the view, away from both curves and the square.
fn empty_spot(a: &Operandi) -> Pos2 {
    a.camera
        .project(DVec3::new(0.8, 0., 0.9), a.viewport_rect)
        .unwrap()
        .0
}

#[test]
fn the_lit_curve_is_the_one_the_click_takes_and_goes_out_after_it() {
    for tool in [Tool::CurveExtrude, Tool::CurveClone] {
        let ctx = Context::default();
        let (mut a, [first, second]) = app(&ctx);
        let at = empty_spot(&a);
        assert!(lit(&mut a, &ctx, at).is_empty(), "no tool on");
        a.activate(tool);
        let shown = lit(&mut a, &ctx, at);
        let (one, two) = (on_screen(&a, first), on_screen(&a, second));
        assert!(covers(&shown, &one), "{tool:?}: the first curve lights up");
        assert!(!covers(&shown, &two), "{tool:?}: only that one");
        // Looking changes nothing.
        assert!(path_points(&a, tool).is_empty());

        draw(&mut a, &ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![pointer(at, false, Modifiers::NONE)],
        );
        assert_eq!(path_points(&a, tool), bent(-2.), "{tool:?}");
        assert!(
            lit(&mut a, &ctx, at).is_empty(),
            "{tool:?}: the path is set"
        );
    }
}

#[test]
fn hiding_the_first_curve_lights_the_second() {
    let ctx = Context::default();
    let (mut a, [first, second]) = app(&ctx);
    a.editor.scene.item_mut(first).unwrap().visible = false;
    a.activate(Tool::CurveExtrude);
    let at = empty_spot(&a);
    let shown = lit(&mut a, &ctx, at);
    assert!(covers(&shown, &on_screen(&a, second)));
}

#[test]
fn nothing_lights_when_a_click_would_not_take_a_curve() {
    let ctx = Context::default();
    let (mut a, _) = app(&ctx);
    a.activate(Tool::CurveExtrude);
    let at = empty_spot(&a);
    assert!(!lit(&mut a, &ctx, at).is_empty());
    // The pointer is off the view.
    let outside = a.viewport_rect.right_bottom() + vec2(20., 20.);
    assert!(lit(&mut a, &ctx, outside).is_empty());
    // These modes never load a curve.
    for mode in [PathMode::Edit, PathMode::Delete, PathMode::Sketch] {
        a.point_modes.path = mode;
        assert!(lit(&mut a, &ctx, at).is_empty(), "{mode:?}");
    }
    a.point_modes.path = PathMode::Add;
    // A Pen path is clicked out point by point.
    let mut p = a.slice_params().unwrap();
    p.duplicate.curve_extrude.curve.kind = operandi_core::path_tools::PathKind::Pen;
    a.slice_publish(p);
    assert!(lit(&mut a, &ctx, at).is_empty(), "Pen");
}
