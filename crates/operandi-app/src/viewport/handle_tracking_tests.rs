//! GitHub #40: a dragged handle stays under the pointer. Axis arrows and
//! Free move used one screen-to-world scale taken at the orbit centre, so
//! a handle nearer or farther than that centre, or an arrow running into
//! the view, drifted away from the pointer (about half speed when the
//! handle sat at half the orbit distance).
use crate::tests::box_app;
use crate::*;

fn rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))
}

/// Move on polygon 0 of the box, seen in perspective from an angle with
/// the orbit centre well behind the handle.
fn moving_app() -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    a.activate(Tool::Move);
    a.camera.view = View::Perspective;
    a.camera.yaw = 0.6;
    a.camera.pitch = 0.4;
    a.camera.distance = 6.;
    // Orbit centre 3 units behind the box: the handle is at about half the
    // orbit distance.
    let (_, _, _, forward) = a.camera.basis();
    a.camera.target = forward * 3.;
    a
}

fn handle_screen(a: &Operandi) -> Option<Pos2> {
    let centre = a.transform_handle_center();
    a.camera.project(centre, rect()).map(|(p, _)| p)
}

#[test]
fn move_arrow_tracks_the_pointer_in_perspective() {
    for axis in 0..3 {
        let mut a = moving_app();
        let handles = a.handles(rect());
        let Some(&(_, from, tip, _)) = handles.iter().find(|h| h.0 == axis) else {
            continue;
        };
        let start = handle_screen(&a).expect("handle on screen");
        let along = (tip - from).normalized();
        let to = start + along * 120.;
        let base = a.editor.session.live.as_ref().unwrap().params.clone();
        a.update_handle(axis, base, start, to, Tool::Move, rect());
        let now = handle_screen(&a).expect("handle still on screen");
        assert!(
            now.distance(to) < 1.5,
            "axis {axis}: handle at {now:?}, pointer at {to:?} ({})",
            a.status
        );
    }
}

#[test]
fn free_move_tracks_the_pointer_in_perspective() {
    let mut a = moving_app();
    let _ = a.handles(rect());
    let start = handle_screen(&a).expect("handle on screen");
    let to = start + vec2(90., -60.);
    let base = a.editor.session.live.as_ref().unwrap().params.clone();
    a.update_handle(viewport::FREE_HANDLE, base, start, to, Tool::Move, rect());
    let now = handle_screen(&a).expect("handle still on screen");
    assert!(
        now.distance(to) < 1.5,
        "handle at {now:?}, pointer at {to:?}"
    );
}

#[test]
fn end_on_arrow_falls_back_to_a_screen_drag() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    a.activate(Tool::Move);
    let (_, _, _, forward) = a.camera.basis();
    let start = pos2(400., 300.);
    // A line straight into the view: no exact answer, so no number either.
    assert_eq!(
        a.camera
            .axis_drag(DVec3::ZERO, forward, start, start + vec2(0., 50.), rect()),
        None
    );
}

/// Item scales: even, doubled, uneven along and across the drag.
const SCALES: [DVec3; 4] = [
    DVec3::ONE,
    DVec3::splat(2.),
    DVec3::new(2., 1., 1.),
    DVec3::new(1., 1., 3.),
];

/// The bevel family types mesh distances (DISTANCE-UNITS, 2026-12-22): its
/// normal arrow types what keeps the moved polygon under the pointer.
#[test]
fn bevel_family_arrows_track_the_pointer_on_a_scaled_item() {
    for tool in [Tool::Bevel, Tool::SmoothShift] {
        for scale in SCALES {
            let mut a = moving_app();
            a.run(Command::Drop);
            let item = a.editor.scene.active_mut().unwrap();
            item.transform.scale = scale;
            item.transform.rotation = DVec3::new(20., 30., 10.);
            a.activate(tool);
            let cap = |a: &Operandi| {
                let scene = &a.editor.scene;
                let item = scene.active().unwrap();
                let face = scene.selection.faces[0] as usize;
                let world = scene.world_matrix(item.id).unwrap();
                let at = world.transform_point3(item.mesh.center(face));
                let normal = world.inverse().transpose();
                (at, normal.transform_vector3(item.mesh.normal(face)))
            };
            // Bevel shows its arrows from the start, Smooth Shift once it
            // has a value.
            let mut params = a.editor.session.live.as_ref().unwrap().params.clone();
            params.smooth_shift.offset = 0.01;
            a.run(Command::Preview(params.clone()));
            let _ = a.handles(rect());
            let (from, normal) = cap(&a);
            let start = a.camera.project(from, rect()).unwrap().0;
            let to = from + normal.normalize() * 0.3;
            let to = a.camera.project(to, rect()).unwrap().0;
            a.update_handle(0, params, start, to, tool, rect());
            let moved = (cap(&a).0 - from).dot(normal.normalize());
            assert!(
                (moved - 0.3).abs() < 0.01,
                "{tool:?} at {scale}: moved {moved} ({})",
                a.status
            );
        }
    }
}

/// Off the handles the same drag grows a bevel by the same length in the
/// scene, so half the number on an item scaled by two.
#[test]
fn bevel_family_drags_off_the_handles_allow_for_the_item_scale() {
    let typed = |tool: Tool, mode: Mode, scale: f64| {
        let mut a = moving_app();
        a.run(Command::Drop);
        a.editor.scene.active_mut().unwrap().transform.scale = DVec3::splat(scale);
        a.run(Command::Mode(mode));
        a.editor.scene.selection.vertices = vec![0].into();
        a.editor.scene.selection.edges = vec![(0, 1)].into();
        a.activate(tool);
        let base = a.editor.session.live.as_ref().unwrap().params.clone();
        let start = pos2(100., 100.);
        let to = start + vec2(20., 0.);
        let handle = if tool == Tool::VertexBevel {
            viewport::VERTEX_BEVEL_FREE_HANDLE
        } else {
            viewport::OFF_HANDLE
        };
        a.update_handle(handle, base, start, to, tool, rect());
        let p = &a.editor.session.live.as_ref().unwrap().params;
        if tool == Tool::VertexBevel {
            p.inset
        } else {
            p.chamfer.offset
        }
    };
    for (tool, mode) in [
        (Tool::EdgeBevel, Mode::Edge),
        (Tool::EdgeChamfer, Mode::Edge),
        (Tool::VertexBevel, Mode::Vertex),
    ] {
        let (one, two) = (typed(tool, mode, 1.), typed(tool, mode, 2.));
        assert!(one > 0., "{tool:?}");
        assert!((one - 2. * two).abs() < 1e-9, "{tool:?}: {one} and {two}");
    }
}
