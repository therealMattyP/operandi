//! AFS-16 / AFS-Q15 seen from the app: on one polygon under Local the Move
//! and Transform arrows are drawn in the frame typed values use (red =
//! typed X, green = Y, blue = Z), and dragging an arrow moves along that
//! same axis. Jason's hand check (2026-12-14): the thin box's top cap,
//! Local, Move: blue along the normal, red and green in the cap. The
//! frames themselves are tested in core (`afs_single_elements.rs`).
use crate::*;

fn points(app: &Operandi) -> Vec<DVec3> {
    app.editor.scene.active().unwrap().mesh.vertices.clone()
}

/// The spec's thin box, 0.2 × 2 × 0.3 standing on y = 0, its top cap
/// selected under Local, seen from the Right view (Z and Y on screen).
fn top_cap(tool: Tool) -> (Operandi, Rect, u32) {
    let mut app = Operandi::empty();
    app.run(Command::NewMesh);
    let mesh =
        operandi_core::cube_geometry(DVec3::new(0., 1., 0.), DVec3::new(0.2, 2., 0.3)).unwrap();
    let top = (0..mesh.faces.len())
        .find(|&f| mesh.normal(f).normalize().distance(DVec3::Y) < 1e-9)
        .unwrap() as u32;
    app.editor.scene.active_mut().unwrap().mesh = mesh.into();
    app.run(Command::Mode(Mode::Polygon));
    app.editor.scene.selection.faces = vec![top].into();
    app.run(Command::ActionContext(ActionContext::LOCAL));
    let rect = Rect::from_min_size(pos2(0., 0.), vec2(1600., 900.));
    app.camera.view = View::Right;
    app.camera.target = DVec3::new(0., 1.5, 0.);
    app.camera.distance = 6.;
    app.activate(tool);
    (app, rect, top)
}

/// The top cap's Local frame (AFS-16): X along its longer side (item Z),
/// Y = Z × X (item X), Z its normal (item Y).
const FRAME: [DVec3; 3] = [DVec3::Z, DVec3::X, DVec3::Y];

#[test]
fn single_polygon_arrows_are_the_typed_frame() {
    for tool in [Tool::Move, Tool::Transform] {
        let (app, _, _) = top_cap(tool);
        for (axis, want) in FRAME.into_iter().enumerate() {
            let got = app.handle_axis(axis);
            assert!(
                got.distance(want) < 1e-9,
                "{tool:?} arrow {axis}: {got} != {want}"
            );
        }
    }
}

/// Typed X and a drag of the red arrow (handle 0) both move the cap along
/// item Z, in its plane, never along its normal.
#[test]
fn the_red_arrow_drags_where_typed_x_goes() {
    let (mut app, rect, top) = top_cap(Tool::Move);
    let corners = app.editor.scene.active().unwrap().mesh.faces[top as usize]
        .vertices
        .clone();
    let before = points(&app);
    let start = app
        .camera
        .project(app.transform_handle_center(), rect)
        .unwrap()
        .0;
    let target = app
        .camera
        .project(app.transform_handle_center() + DVec3::Z * 0.5, rect)
        .unwrap()
        .0;
    let base = app.editor.session.live.as_ref().unwrap().params.clone();
    app.update_handle(0, base.clone(), start, target, Tool::Move, rect);
    let dragged = points(&app);
    let mut typed = base;
    typed.delta = DVec3::new(0.5, 0., 0.);
    app.run(Command::Preview(typed));
    let after = points(&app);
    for &v in &corners {
        let (d, t) = (
            dragged[v as usize] - before[v as usize],
            after[v as usize] - before[v as usize],
        );
        assert!(t.distance(DVec3::Z * 0.5) < 1e-9, "typed X: {t}");
        assert!(d.distance(t) < 1e-3, "drag {d} != typed {t}");
    }
}
