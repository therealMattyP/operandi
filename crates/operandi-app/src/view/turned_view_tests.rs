//! Flat views turned onto a fixed work plane (WP-90..100).
use super::turned_view::PlaneFrame;
use crate::camera::{Camera, View};
use crate::tests::{box_app, draw, draw_held, pointer};
use crate::*;
use glam::{DVec3, dvec3};
use operandi_core::workplane_edit::from_edit_values;

const SIZE: Vec2 = vec2(1440., 900.);
/// The spec's plane T; plane M has the same centre and no turn.
const CENTER: DVec3 = dvec3(1.5, 0.7, -2.2);
const TILT: DVec3 = dvec3(25., 40., -15.);
/// The measured numbers have three decimals.
const MEASURED: f64 = 1e-3;
const FLAT: [View; 6] = [
    View::Top,
    View::Bottom,
    View::Front,
    View::Back,
    View::Left,
    View::Right,
];

fn flat(view: View, target: DVec3) -> Camera {
    Camera {
        view,
        target,
        ..Camera::default()
    }
}

/// The app with one view, `camera`, and the default cube.
fn app(camera: Camera) -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = box_app();
    a.camera = camera;
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

fn set_plane(a: &mut Operandi, ctx: &Context, center: DVec3, degrees: DVec3) {
    let plane = from_edit_values(center, degrees).unwrap();
    a.set_workplane(plane, "Work plane set");
    draw(a, ctx, SIZE, vec![]);
}

fn turned(a: &Operandi) -> PlaneFrame {
    a.camera.turned().expect("turned onto the plane")
}

#[track_caller]
fn close(a: DVec3, b: DVec3, within: f64) {
    assert!(a.abs_diff_eq(b, within), "{a} is not {b}");
}

/// WP-90: every flat view keeps its directions, along the plane's axes.
#[test]
fn all_six_flat_views_look_along_the_planes_axes() {
    let directions = [
        (View::Top, DVec3::X, -DVec3::Z),
        (View::Bottom, -DVec3::X, -DVec3::Z),
        (View::Front, DVec3::X, DVec3::Y),
        (View::Back, -DVec3::X, DVec3::Y),
        (View::Left, DVec3::Z, DVec3::Y),
        (View::Right, -DVec3::Z, DVec3::Y),
    ];
    for (view, right, up) in directions {
        let (mut a, ctx) = app(flat(view, DVec3::ZERO));
        let usual = a.camera.basis();
        assert_eq!((usual.1, usual.2), (right, up), "{view:?}");
        set_plane(&mut a, &ctx, CENTER, TILT);
        let axes = a.editor.scene.workplane.frame();
        let (_, r, u, _) = a.camera.basis();
        close(r, axes * right, 1e-12);
        close(u, axes * up, 1e-12);
        // The corner widget keeps the usual axes (WP-96).
        let badge = a.camera.unturned().basis();
        assert_eq!((badge.1, badge.2), (usual.1, usual.2), "{view:?}");
        assert_eq!(a.camera.view_label(), format!("{view:?}"));
    }
}

/// WP-91, WP-93: the pan and zoom numbers stay, counted on the plane, and
/// off again in the world.
#[test]
fn pan_and_zoom_keep_their_numbers() {
    let at = dvec3(3., 0., 1.);
    let (mut a, ctx) = app(flat(View::Top, at));
    let distance = a.camera.distance;
    set_plane(&mut a, &ctx, CENTER, DVec3::ZERO);
    close(a.camera.target, dvec3(4.5, 0.7, -1.2), 1e-12);
    // From plane to plane too, not only from the world.
    set_plane(&mut a, &ctx, CENTER, TILT);
    close(a.camera.target, dvec3(4.468, 0.413, -3.253), MEASURED);
    assert_eq!(a.camera.distance, distance);
    // The plane's centre is where the scene's origin was.
    let mut usual = flat(View::Top, at);
    usual.distance = distance;
    let r = a.viewport_rect;
    let was = usual.project(DVec3::ZERO, r).unwrap().0;
    assert!(a.camera.project(CENTER, r).unwrap().0.distance(was) < 0.01);
    // Reset without a pan in between: the earlier view.
    a.reset_workplane();
    close(a.camera.target, at, 1e-12);
    // A pan on the plane stays after the reset, as numbers.
    set_plane(&mut a, &ctx, CENTER, TILT);
    let axes = turned(&a).axes;
    a.camera.target += axes * dvec3(0.5, 0., -2.);
    a.reset_workplane();
    close(a.camera.target, dvec3(3.5, 0., -1.), 1e-12);
}

/// WP-92: Undo and Redo turn the views like any other change.
#[test]
fn undo_and_redo_turn_every_open_flat_view() {
    let (mut a, ctx) = app(flat(View::Front, dvec3(1., 2., 0.)));
    a.toggle_maximized(a.active_view);
    draw(&mut a, &ctx, SIZE, vec![]);
    let keys = a.views.viewports();
    assert!(keys.len() > 1, "a quad");
    for (&key, view) in keys.iter().zip(FLAT) {
        a.activate_view(key);
        a.camera = flat(view, dvec3(1., 2., 3.));
    }
    draw(&mut a, &ctx, SIZE, vec![]);
    let before: Vec<_> = keys.iter().map(|k| a.cameras[k].basis()).collect();
    set_plane(&mut a, &ctx, CENTER, TILT);
    let on: Vec<_> = keys.iter().map(|k| a.cameras[k].basis()).collect();
    assert!(before.iter().zip(&on).all(|(b, o)| b.1 != o.1));
    a.run(Command::Undo);
    draw(&mut a, &ctx, SIZE, vec![]);
    for (key, b) in keys.iter().zip(&before) {
        close(a.cameras[key].basis().1, b.1, 1e-12);
        close(a.cameras[key].target, dvec3(1., 2., 3.), 1e-12);
    }
    a.run(Command::Redo);
    draw(&mut a, &ctx, SIZE, vec![]);
    for (key, o) in keys.iter().zip(&on) {
        close(a.cameras[key].basis().1, o.1, 1e-12);
        close(a.cameras[key].basis().0, o.0, 1e-12);
    }
}

/// WP-94: Perspective never moves, and switching a view's type keeps the
/// scene point in its middle, both ways.
#[test]
fn perspective_stays_and_a_switched_view_keeps_its_middle() {
    let (mut a, ctx) = app(Camera {
        target: dvec3(1., 2., 3.),
        ..Camera::default()
    });
    let before = a.camera.basis();
    set_plane(&mut a, &ctx, CENTER, TILT);
    assert_eq!(a.camera.basis(), before);
    a.camera.view = View::Top;
    draw(&mut a, &ctx, SIZE, vec![]);
    close(a.camera.target, dvec3(1., 2., 3.), 1e-12);
    close(-a.camera.basis().3, turned(&a).axes.y_axis, 1e-12);
    a.camera.view = View::Perspective;
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.camera.basis(), before);
    a.reset_workplane();
    assert_eq!(a.camera.basis(), before);
}

/// WP-95: a held automatic plane isn't a fixed one.
#[test]
fn lock_preferred_plane_alone_turns_nothing() {
    let (mut a, ctx) = app(flat(View::Front, dvec3(1., 2., 3.)));
    let before = a.camera.basis();
    a.units_preferences.lock_preferred = true;
    a.units_preferences.preferred_plane = 1;
    a.units_preferences.locked_offset = 2.;
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.camera.basis(), before);
}

/// WP-96: one grid, the plane's, with its centre lines; no ground grid
/// whatever Show Grid says.
#[test]
fn a_turned_view_draws_only_the_planes_grid() {
    let (mut a, ctx) = app(flat(View::Front, DVec3::ZERO));
    let grids = |a: &Operandi| {
        let (plane, center) = (a.actual_plane(), a.workplane_center());
        a.view_grids(&ctx, a.viewport_rect, plane, center)
    };
    assert!(grids(&a).1.starts_with("Grid XY"), "{}", grids(&a).1);
    set_plane(&mut a, &ctx, CENTER, TILT);
    let (layers, label) = grids(&a);
    assert!(label.starts_with("Work plane"), "{label}");
    assert_eq!(layers.len(), 2, "the lattice and its centre lines");
    let axes = turned(&a).axes;
    for layer in layers {
        // grid.rs: the lattice's two directions are the 5th and 6th rows.
        let row = |i: usize| {
            let v = &layer.data[i * 4..i * 4 + 3];
            dvec3(v[0].into(), v[1].into(), v[2].into())
        };
        close(row(4), axes.x_axis, 1e-6);
        close(row(5), axes.y_axis, 1e-6);
    }
}

/// WP-97: Move's handles lie along the plane, and what they move snaps to
/// the plane's own grid.
#[test]
fn moving_in_a_turned_view_follows_the_plane() {
    let (mut a, ctx) = app(flat(View::Top, DVec3::ZERO));
    set_plane(&mut a, &ctx, CENTER, TILT);
    a.activate(Tool::Move);
    draw(&mut a, &ctx, SIZE, vec![]);
    let frame = a.transform_handle_frame().unwrap();
    let axes = turned(&a).axes;
    close(frame.basis.x_axis, axes.x_axis, 1e-9);
    close(axes.x_axis * 0.89, dvec3(0.721, 0.057, -0.519), MEASURED);

    a.snapping.enabled = true;
    a.snapping.global = crate::snapping::Targets {
        grid: true,
        ..crate::snapping::Targets::NONE
    };
    a.snapping.use_fixed_grid = true;
    a.snapping.grid_size = 1.;
    let r = a.viewport_rect;
    for view in [View::Top, View::Perspective] {
        a.camera.view = view;
        // The fixed grid counts from the world's origin outside flat views.
        a.snapping.use_fixed_grid = view == View::Top;
        let from = turned_or_plane(&a).to_world(dvec3(3.2, 0., -1.3));
        let to = a.snap_point(from, None, r).expect("a crossing");
        let own = turned_or_plane(&a).numbers_of(to);
        close(DVec3::new(0., own.y, 0.), DVec3::ZERO, 1e-9);
        if view == View::Top {
            close(to, dvec3(3.394, 1.371, -4.642), MEASURED);
        } else {
            let step = crate::grid::spacing_along(&a.camera, r, axes.y_axis, CENTER);
            let steps = own / step;
            close(steps, steps.round(), 1e-6);
        }
    }
}

fn turned_or_plane(a: &Operandi) -> PlaneFrame {
    a.camera.work_plane.expect("a fixed plane")
}

/// WP-98: a placed point lies on the plane through the work plane's centre
/// that faces the view, under the pointer.
#[test]
fn points_land_square_to_a_turned_view() {
    let off = [1, 1, 2, 2, 0, 0];
    for (view, depth) in FLAT.into_iter().zip(off) {
        let (mut a, ctx) = app(flat(view, DVec3::ZERO));
        set_plane(&mut a, &ctx, CENTER, TILT);
        let r = a.viewport_rect;
        let pos = r.center() + vec2(130., -70.);
        let center = a.workplane_center();
        let placed = [
            a.drawing_point(pos, r, center),
            a.work_point(pos, r, a.actual_plane(), center),
            a.center_press_point(center, pos, r),
            a.camera.plane_point(pos, r, a.actual_plane(), center),
        ];
        for point in placed {
            let point = point.unwrap_or_else(|| panic!("{view:?}: edge-on"));
            let own = turned(&a).numbers_of(point);
            assert!(own[depth].abs() < 1e-9, "{view:?}: {own}");
            let shown = a.camera.project(point, r).unwrap().0;
            // Coordinate Rounding moves it by less than a grid line.
            assert!(shown.distance(pos) < 3., "{view:?}: {shown} {pos}");
        }
    }
}

/// A cube dragged out in Front lies in the plane's X and Y.
#[test]
fn a_cube_drawn_in_a_turned_front_faces_it() {
    let (mut a, ctx) = app(flat(View::Front, DVec3::ZERO));
    set_plane(&mut a, &ctx, CENTER, TILT);
    a.activate(Tool::Box);
    draw(&mut a, &ctx, SIZE, vec![]);
    let (from, to) = (dvec3(-0.5, -0.25, 0.), dvec3(1., 0.75, 0.));
    let [p, q] = [from, to].map(|own| {
        let world = turned(&a).to_world(own);
        a.camera.project(world, a.viewport_rect).unwrap().0
    });
    for events in [
        vec![Event::PointerMoved(p)],
        vec![pointer(p, true, Modifiers::NONE)],
        vec![Event::PointerMoved(p + (q - p) / 2.)],
        vec![Event::PointerMoved(q)],
        vec![pointer(q, false, Modifiers::NONE)],
    ] {
        draw_held(&mut a, &ctx, SIZE, events, Modifiers::NONE);
    }
    let params = a.editor.session.live.as_ref().unwrap().params.clone();
    let near = 0.02;
    close(params.size.with_z(0.), to - from, near);
    close(params.position.with_z(0.), (from + to) / 2., near);
}

/// WP-100: the layout keeps the view's own numbers, so it opens at them
/// whatever plane the scene has.
#[test]
fn a_view_opens_at_its_own_numbers() {
    let at = dvec3(3., 0., 1.);
    let (mut a, ctx) = app(flat(View::Top, at));
    set_plane(&mut a, &ctx, CENTER, TILT);
    close(a.camera.own_target(), at, 1e-12);
    // A view fresh from the layout file has never met a plane.
    let slot = a.view_slot(operandi_layout::Pane::Viewport(a.active_view));
    let saved = crate::layouts::camera_from_slot(&slot);
    close(saved.target, at, 1e-12);
    let was = a.camera.target;
    a.camera = saved;
    draw(&mut a, &ctx, SIZE, vec![]);
    close(a.camera.target, was, 1e-12);
}

/// A plane change isn't a pan, so locked views don't follow it twice.
#[test]
fn locked_views_turn_together() {
    let (mut a, ctx) = app(flat(View::Top, DVec3::ZERO));
    a.toggle_maximized(a.active_view);
    draw(&mut a, &ctx, SIZE, vec![]);
    let keys = a.views.viewports();
    for (&key, view) in keys.iter().zip([View::Top, View::Front]) {
        a.activate_view(key);
        a.camera = flat(view, dvec3(1., 2., 3.));
        draw(&mut a, &ctx, SIZE, vec![]);
        a.execute(&format!("{} true jump:false", super::view_lock::COMMAND));
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    set_plane(&mut a, &ctx, CENTER, TILT);
    draw(&mut a, &ctx, SIZE, vec![]);
    for key in &keys[..2] {
        close(a.cameras[key].own_target(), dvec3(1., 2., 3.), 1e-9);
    }
    // Panning Front along the plane's X takes Top with it.
    a.activate_view(keys[1]);
    let x = turned(&a).axes.x_axis;
    a.camera.target += x * 0.5;
    draw(&mut a, &ctx, SIZE, vec![]);
    close(a.cameras[&keys[0]].own_target(), dvec3(1.5, 2., 3.), 1e-9);
}

/// WP-88, WP-95: a plane that isn't turned only moves the views, also when
/// it faces sideways. One aligned to an upright face does turn them.
#[test]
fn an_unturned_upright_plane_moves_the_views_without_turning_them() {
    for (index, view) in [(1, View::Right), (2, View::Front), (2, View::Top)] {
        let (mut a, ctx) = app(flat(view, DVec3::ZERO));
        let before = a.camera.basis();
        let plane = operandi_core::Workplane::unturned(CENTER, index);
        a.set_workplane(plane.clone(), "Work plane set");
        draw(&mut a, &ctx, SIZE, vec![]);
        let after = a.camera.basis();
        assert_eq!((after.1, after.2, after.3), (before.1, before.2, before.3));
        close(a.camera.target, CENTER, 1e-9);

        let aligned = operandi_core::Workplane::fixed_with_frame(CENTER, plane.frame());
        a.set_workplane(aligned, "Work plane set");
        draw(&mut a, &ctx, SIZE, vec![]);
        let forward = a.camera.basis().3;
        assert!(!forward.abs_diff_eq(before.3, 1e-9), "{view:?}: {forward}");
    }
}
