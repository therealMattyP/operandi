//! The Work Plane button (WP-10..12) and its command lines: grey aligns
//! the plane to the selection (`operandi.workPlane.alignToSelection`), lit
//! resets it (`operandi.workPlane.reset`). On shows the work plane's own
//! grid, off hides it; the ground grid stays (Jason, 2026-12-25).
use crate::*;
use operandi_core::workplane_fit::ALIGN_TO_SELECTION;

// MWP-20/50/52, UIC-160/210: exercise the shipped Setup form and the
// same command lines a user can map or type.
#[test]
fn setup_set_matches_a_locator_to_the_selection_work_plane() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = cube_app();
    a.execute(ALIGN_TO_SELECTION);
    let plane = a.editor.scene.workplane.clone();
    a.execute("Add Locator");
    a.run(Command::Mode(Mode::Item));
    a.execute("operandi.toolbox.set Setup");
    let id = a.editor.scene.selection.item.unwrap();
    assert!(a.editor.scene.item(id).unwrap().locator.is_some());

    let history = a.editor.history.undo.len();
    for line in [
        "operandi.workPlane.matchPosition",
        "operandi.workPlane.matchRotation",
    ] {
        crate::tests::draw(&mut a, &ctx, vec2(1440., 1400.), vec![]);
        crate::toolbox_form_tests::click_line(&mut a, &ctx, line, Modifiers::NONE);
    }
    let world = a.editor.scene.world_matrix(id).unwrap();
    assert!(
        world.w_axis.truncate().abs_diff_eq(plane.center, 1e-9),
        "{}",
        a.status
    );
    assert!(
        glam::DMat3::from_mat4(world).abs_diff_eq(plane.frame(), 1e-9),
        "{}",
        a.status
    );
    assert_eq!(a.editor.history.undo.len(), history + 2);
}

/// A 2 m cube around the origin with its +X face selected.
fn cube_app() -> Operandi {
    let mut a = Operandi::empty();
    a.editor.scene.new_mesh().unwrap();
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::splat(2.))
            .unwrap()
            .into();
    a.editor.synchronize_identities().unwrap();
    a.editor.scene.selection.mode = Mode::Polygon;
    let mesh = &a.editor.scene.active().unwrap().mesh;
    let side = (0..mesh.faces.len())
        .find(|&f| mesh.normal(f).dot(DVec3::X) > 0.99)
        .unwrap() as u32;
    a.editor.scene.selection.faces = vec![side].into();
    a
}

#[test]
fn the_align_line_fits_the_work_plane() {
    let mut a = cube_app();
    a.execute(ALIGN_TO_SELECTION);
    let w = &a.editor.scene.workplane;
    assert!(w.fixed, "{}", a.status);
    assert_eq!(w.plane, 1);
    assert!(w.center.distance(DVec3::X) < 1e-9);

    // WP-13, WP-27: nothing selected still fixes a plane, through the
    // visible polygons.
    a.editor.scene.selection.faces.clear();
    a.execute(ALIGN_TO_SELECTION);
    let w = &a.editor.scene.workplane;
    assert!(w.fixed);
    assert!(w.center.length() < 1e-9);
}

#[test]
fn the_button_shows_the_plane_when_on_and_hides_it_when_off() {
    let mut a = cube_app();
    a.display.settings.drawing.work_plane = crate::view::view_display::WorkPlaneShow::Never;
    a.toggle_workplane();
    assert!(a.editor.scene.workplane.fixed, "grey click aligns: lit");
    assert_ne!(
        a.display.settings.drawing.work_plane,
        crate::view::view_display::WorkPlaneShow::Never,
        "the click shows the plane"
    );
    let drawing = |a: &Operandi| a.display.settings.drawing;
    assert!(
        drawing(&a).floor_grid(true, true),
        "the ground grid stays while the work plane is on"
    );
    // However it got there, no view keeps the grid once the plane is off.
    a.display.settings.drawing.work_plane = crate::view::view_display::WorkPlaneShow::Always;
    let history = a.editor.history.undo.len();
    a.toggle_workplane();
    assert_eq!(
        a.editor.scene.workplane,
        operandi_core::Workplane::default(),
        "lit click resets: grey"
    );
    assert!(!drawing(&a).work_plane_grid(false), "off hides the grid");
    assert!(
        drawing(&a).floor_grid(false, false),
        "the ground grid stays"
    );
    assert_eq!(a.editor.history.undo.len(), history + 1, "an undo step");
}

#[test]
fn the_align_line_is_a_registered_ui_command() {
    let (entry, rest) = operandi_core::command_registry::find_line(ALIGN_TO_SELECTION).unwrap();
    assert!(rest.is_empty());
    assert_eq!(entry.name, ALIGN_TO_SELECTION);
    assert_eq!(
        operandi_core::command_record::class_of_line(ALIGN_TO_SELECTION),
        operandi_core::CommandClass::Ui
    );
}

/// The Setup toolset's Work Plane row: `operandi.workPlane.reset` puts a
/// fixed work plane back to automatic, as Reset Work Plane in the
/// settings, and is a UI command that dispatches a Work Plane edit.
#[test]
fn the_reset_line_puts_the_work_plane_back_to_automatic() {
    let mut a = Operandi::empty();
    a.run(Command::Workplane(operandi_core::Workplane {
        rotation: None,
        fixed: true,
        plane: 2,
        center: DVec3::new(1., 2., 3.),
    }));
    a.execute("operandi.workPlane.reset");
    assert_eq!(
        a.editor.scene.workplane,
        operandi_core::Workplane::default(),
        "{}",
        a.status
    );
    assert_eq!(
        operandi_core::command_record::class_of_line("operandi.workPlane.reset"),
        operandi_core::CommandClass::Ui
    );
}

/// Camera and pointer aimed at the front face of the box, in a view the
/// work plane doesn't turn (Front would, WP-90).
fn surface_app() -> Operandi {
    let mut app = cube_app();
    app.camera.view = View::Orthographic;
    (app.camera.yaw, app.camera.pitch) = (0., 0.);
    app.viewport_rect = app.nav_rect();
    app.nav_pointer = Some(app.viewport_rect.center());
    app.corner.areas.insert(app.active_view, app.viewport_rect);
    app.bindings = input::default_bindings();
    app
}

#[test]
fn work_plane_cursor_commands_hit_the_surface_and_miss_safely() {
    let mut app = surface_app();
    let point = DVec3::Z;
    app.execute("operandi.workPlane.alignToGeometry");
    let aligned = app.editor.scene.workplane.clone();
    assert!(aligned.fixed);
    assert!(aligned.center.abs_diff_eq(point, 1e-9));
    assert!(aligned.normal().abs_diff_eq(DVec3::Z, 1e-9));

    app.execute("operandi.workPlane.edit 3 4 5 30 40 50");
    // WP-88: the old turn goes, and only the depth comes from the surface.
    app.execute("operandi.workPlane.offsetToSurface");
    let moved = app.editor.scene.workplane.clone();
    assert!(moved.center.abs_diff_eq(point, 1e-9));
    assert_eq!((moved.plane, moved.rotation), (2, None));

    app.nav_pointer = Some(app.viewport_rect.right_top());
    for line in [
        "operandi.workPlane.alignToGeometry",
        "operandi.workPlane.offsetToSurface",
    ] {
        let count = app.editor.history.undo.len();
        app.execute(line);
        assert_eq!(app.editor.scene.workplane, moved);
        assert_eq!(app.editor.history.undo.len(), count);
        assert!(app.status.contains("point at a surface"), "{}", app.status);
    }
}

#[test]
fn work_plane_view_alignment_uses_the_camera_target_and_screen_axes() {
    let mut app = surface_app();
    app.camera.view = View::Perspective;
    app.camera.roll = 0.2;
    app.camera.target = DVec3::new(1., 2., 3.);
    let (_, right, up, _) = app.camera.basis();
    app.execute("operandi.workPlane.alignToView");
    let plane = &app.editor.scene.workplane;
    assert!(plane.fixed);
    assert_eq!(plane.center, app.camera.target);
    assert!(plane.frame().x_axis.abs_diff_eq(right, 1e-9));
    assert!(plane.frame().z_axis.abs_diff_eq(up, 1e-9));
}

#[test]
fn work_plane_relative_commands_use_local_axes_and_grid_spacing() {
    let mut app = surface_app();
    app.execute("operandi.workPlane.edit 0 0 0 0 0 0");
    app.camera.view = View::Top;
    app.execute("operandi.workPlane.rotate x 90");
    assert!(
        app.editor
            .scene
            .workplane
            .normal()
            .abs_diff_eq(-DVec3::Z, 1e-9)
    );
    app.execute("operandi.workPlane.offset y 2.5");
    let plane = app.editor.scene.workplane.clone();
    assert!(plane.center.abs_diff_eq(-DVec3::Z * 2.5, 1e-9));
    for (direction, sign) in [("out", 1.), ("in", -1.)] {
        let before = app.editor.scene.workplane.clone();
        let step = grid::spacing_along(&app.camera, app.nav_rect(), before.normal(), before.center);
        app.execute(&format!("operandi.workPlane.walk {direction}"));
        let expected = before.center + before.normal() * step * sign;
        assert!(
            app.editor
                .scene
                .workplane
                .center
                .abs_diff_eq(expected, 1e-9)
        );
    }
}

#[test]
fn a_placed_work_plane_shows_its_grid_and_automatic_hides_it() {
    use crate::view::view_display::WorkPlaneShow;
    let mut app = surface_app();
    for line in [
        "operandi.workPlane.edit 1 2 3 30 40 50",
        "operandi.workPlane.edit 0 0 0 0 0 0",
        "operandi.workPlane.alignToSelection",
        "operandi.workPlane.reset",
    ] {
        let fixes = !line.ends_with("0 0 0 0 0 0") && !line.ends_with(".reset");
        app.display.settings.drawing.work_plane = if fixes {
            WorkPlaneShow::Never
        } else {
            WorkPlaneShow::Always
        };
        let count = app.editor.history.undo.len();
        app.execute(line);
        let plane = &app.editor.scene.workplane;
        assert_eq!(plane.fixed, fixes);
        assert_eq!(
            app.display.settings.drawing.work_plane_grid(plane.fixed),
            fixes
        );
        assert_eq!(app.editor.history.undo.len(), count + 1);
        assert_eq!(app.editor.history.undo.last().unwrap().label, "Work Plane");
    }
}

#[test]
fn invalid_work_plane_arguments_leave_the_scene_alone() {
    let mut app = surface_app();
    let before = app.editor.scene.clone();
    let count = app.editor.history.undo.len();
    for line in [
        "operandi.workPlane.walk",
        "operandi.workPlane.walk sideways",
        "operandi.workPlane.rotate no 90",
        "operandi.workPlane.offset z inf",
        "operandi.workPlane.edit 1 2 3 4 5",
        "operandi.workPlane.edit 1 2 3 4 5 6 extra",
        "operandi.workPlane.edit 1 2 3 4 5 NaN",
    ] {
        let result = app.execute_reporting(operandi_core::Source::Typed, line);
        assert!(result.is_err(), "{line}");
        assert_eq!(app.editor.scene, before, "{line}");
        assert_eq!(app.editor.history.undo.len(), count, "{line}");
    }
}

#[test]
fn work_plane_default_keys_match_their_commands_without_clashes() {
    use egui::{Event, RawInput};
    for (chord, action, line) in [
        (
            "Home",
            "Align Work Plane to Geometry",
            "operandi.workPlane.alignToGeometry",
        ),
        (
            "Shift+Home",
            "Align Work Plane to Selection",
            "operandi.workPlane.alignToSelection",
        ),
        (
            "Ctrl+Home",
            "Align Work Plane to View",
            "operandi.workPlane.alignToView",
        ),
        ("End", "Reset Work Plane", "operandi.workPlane.reset"),
        (
            "PageUp",
            "Walk Work Plane Out",
            "operandi.workPlane.walk out",
        ),
        (
            "PageDown",
            "Walk Work Plane In",
            "operandi.workPlane.walk in",
        ),
        (
            "Shift+PageUp",
            "Rotate Work Plane X",
            "operandi.workPlane.rotate x 90",
        ),
        (
            "Shift+PageDown",
            "Rotate Work Plane Z",
            "operandi.workPlane.rotate z 90",
        ),
        (
            "Alt+O",
            "Offset Work Plane to Surface",
            "operandi.workPlane.offsetToSurface",
        ),
    ] {
        let mut app = surface_app();
        app.execute("operandi.workPlane.edit 1 2 3 30 40 50");
        let before = app.editor.scene.workplane.clone();
        let mut by_line = surface_app();
        by_line.execute("operandi.workPlane.edit 1 2 3 30 40 50");
        by_line.execute(line);

        assert_eq!(app.bindings[action], chord);
        let (modifiers, key) = input::chord(chord).unwrap();
        for (other, binding) in &app.bindings {
            assert!(
                other == action || !input::matches_chord(binding, key, modifiers),
                "{chord} is also assigned to {other}"
            );
        }
        let events = vec![
            Event::PointerMoved(app.viewport_rect.center()),
            Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            },
        ];
        let _ = Context::default().run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                app.tick_view_motion(ctx);
                app.keyboard(ctx);
            },
        );

        assert_ne!(
            app.editor.scene.workplane, before,
            "{chord}: {}",
            app.status
        );
        assert_eq!(
            app.editor.scene.workplane, by_line.editor.scene.workplane,
            "{chord}"
        );
        assert_eq!(
            operandi_core::command_record::class_of_line(line),
            operandi_core::CommandClass::Ui
        );
        assert_eq!(
            operandi_core::command_record::class_of_line(action),
            operandi_core::CommandClass::Ui
        );
    }
}

/// SC-073: the keypad's * hides the grid in this view only, and shows it
/// again; the plane stays as it is.
#[test]
fn toggle_work_plane_display_changes_only_this_view() {
    use crate::view::view_display::WorkPlaneShow;
    let mut app = surface_app();
    app.display.settings.drawing.work_plane = WorkPlaneShow::Always;
    let before = app.editor.scene.clone();
    app.execute(crate::input::WORK_PLANE_ACTION);
    assert!(!app.display.settings.drawing.work_plane_grid(true));
    app.execute(crate::input::WORK_PLANE_ACTION);
    assert!(app.display.settings.drawing.work_plane_grid(false));
    assert_eq!(app.editor.scene, before);
}

#[test]
fn work_plane_toggle_preserves_active_visibility() {
    use crate::view::view_display::WorkPlaneShow;
    let mut app = cube_app();
    app.display.settings.drawing.work_plane = WorkPlaneShow::Active;
    app.toggle_workplane();
    assert!(app.display.settings.drawing.work_plane_grid(true));
    app.toggle_workplane();
    assert_eq!(
        app.display.settings.drawing.work_plane,
        WorkPlaneShow::Active
    );
}

/// GS-30: what each Show Work Plane and Show Grid pair draws with the work
/// plane off and on, as (ground, plane).
#[test]
fn every_show_grid_and_show_work_plane_pair_draws_its_grids() {
    use crate::view::view_display::WorkPlaneShow::{self, *};
    // Show Grid as (`grid`, `grid_follows_work_plane`).
    const NO_GRID: (bool, bool) = (false, false);
    const ALWAYS: (bool, bool) = (true, false);
    const INACTIVE: (bool, bool) = (true, true);
    let pairs: [(WorkPlaneShow, _, _, _); 9] = [
        (Never, NO_GRID, (false, false), (false, false)),
        (Never, ALWAYS, (true, false), (true, false)),
        // Ours keeps the ground grid when no plane grid replaces it.
        (Never, INACTIVE, (true, false), (true, false)),
        (Always, NO_GRID, (false, true), (false, true)),
        (Always, ALWAYS, (true, true), (true, true)),
        (Always, INACTIVE, (true, true), (false, true)),
        (Active, NO_GRID, (false, false), (false, true)),
        (Active, ALWAYS, (true, false), (true, true)),
        (Active, INACTIVE, (true, false), (false, true)),
    ];
    for (work_plane, (grid, follows), off, on) in pairs {
        let mut drawing = cube_app().display.settings.drawing;
        drawing.work_plane = work_plane;
        drawing.grid = grid;
        drawing.grid_follows_work_plane = follows;
        for (moved, expected) in [(false, off), (true, on)] {
            let plane = drawing.work_plane_grid(moved);
            let drawn = (drawing.floor_grid(moved, plane), plane);
            assert_eq!(drawn, expected, "{work_plane:?} {grid} {follows} {moved}");
        }
    }
}

/// GS-31/32: the ground axes are coloured only with both Faded Grid Color
/// Axes and Draw Faded Grid on; otherwise grey. They hide with the ground grid.
#[test]
fn ground_axes_turn_grey_instead_of_going_away() {
    let axis_color = |color_axes: bool, fade: bool, grid: bool| {
        let mut a = Operandi::empty();
        a.camera.view = View::Perspective;
        let drawing = &mut a.display.settings.drawing;
        drawing.grid_axes = color_axes;
        drawing.faded_grid = fade;
        drawing.grid = grid;
        let r = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
        let (grids, _) = a.view_grids(&Context::default(), r, 0, DVec3::ZERO);
        // `PlaneGrid::data`: whether axes draw, then the first one's colour.
        let axes = grids.iter().find(|g| g.data[27] > 0.5)?;
        Some([axes.data[28], axes.data[29], axes.data[30]])
    };
    let shader = |c: Color32| [c.r(), c.g(), c.b()].map(|v| (f64::from(v) / 255.) as f32);
    let grey = Some(shader(theme::viewport::grid()));
    let red = Some(shader(theme::viewport::grid_axes()[0]));
    assert_eq!(axis_color(true, true, true), red);
    assert_eq!(axis_color(false, true, true), grey);
    assert_eq!(axis_color(true, false, true), grey);
    assert_eq!(axis_color(false, false, true), grey);
    assert_eq!(axis_color(false, true, false), None);
    assert_eq!(axis_color(true, true, false), None, "GS-31a");
}
