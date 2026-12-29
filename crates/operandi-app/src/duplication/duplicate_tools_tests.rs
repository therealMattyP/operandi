//! The Duplicate tools in the app (specifications/duplicate-tools): the
//! Duplicate tab's rows (DS-60), viewport clicks and drags (MR-30/31,
//! LT-30, CL-20, AR-20..22, RA-20/21), typed fields and the name-map ids.
use crate::tests::{draw, pointer};
use crate::toolbox_form_tests::button_by_line;
use crate::*;

/// A 2 x 2 grid of unit quads in XZ (x, z from 0 to 2), seen from the top.
fn grid_app(ctx: &Context) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let mut mesh = operandi_core::Mesh::default();
    for j in 0..=2u32 {
        for i in 0..=2u32 {
            mesh.vertices.push(DVec3::new(i as f64, 0., j as f64));
        }
    }
    for j in 0..2u32 {
        for i in 0..2u32 {
            let v = j * 3 + i;
            mesh.faces
                .push(crate::tests::face(vec![v, v + 3, v + 4, v + 1]));
        }
    }
    a.editor.scene.active_mut().unwrap().mesh = mesh.into();
    a.camera.view = View::Top;
    a.frame(false);
    a
}

fn mesh(a: &Operandi) -> &operandi_core::Mesh {
    &a.editor.scene.active().unwrap().mesh
}

fn screen(a: &Operandi, p: DVec3) -> Pos2 {
    a.camera.project(p, a.viewport_rect).unwrap().0
}

fn click(a: &mut Operandi, ctx: &Context, size: Vec2, at: Pos2) {
    draw(a, ctx, size, vec![Event::PointerMoved(at)]);
    draw(a, ctx, size, vec![pointer(at, true, Modifiers::NONE)]);
    draw(a, ctx, size, vec![pointer(at, false, Modifiers::NONE)]);
}

fn drag(a: &mut Operandi, ctx: &Context, size: Vec2, from: Pos2, to: Pos2) {
    draw(a, ctx, size, vec![Event::PointerMoved(from)]);
    draw(a, ctx, size, vec![pointer(from, true, Modifiers::NONE)]);
    for k in 1..=4 {
        let at = from + (to - from) * (k as f32 / 4.);
        draw(a, ctx, size, vec![Event::PointerMoved(at)]);
    }
    draw(a, ctx, size, vec![pointer(to, false, Modifiers::NONE)]);
}

fn right_drag(a: &mut Operandi, ctx: &Context, size: Vec2, from: Pos2, to: Pos2) {
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    draw(a, ctx, size, vec![Event::PointerMoved(from)]);
    draw(a, ctx, size, vec![button(from, true)]);
    draw(a, ctx, size, vec![Event::PointerMoved(to)]);
    draw(a, ctx, size, vec![button(to, false)]);
}

fn live_params(a: &Operandi) -> Parameters {
    a.editor.session.live.as_ref().unwrap().params.clone()
}

fn live_tool(a: &Operandi) -> Option<Tool> {
    a.editor.session.live.as_ref().map(|l| l.tool)
}

#[test]
fn duplicate_tab_rows_follow_the_spec_order() {
    let ctx = Context::default();
    let size = vec2(1440., 1400.);
    let mut a = grid_app(&ctx);
    a.category = toolbox::Category::Duplicate;
    draw(&mut a, &ctx, size, vec![]);
    // DS-60: Extend · Clone · Array · Duplicate.
    let order = [
        "Duplicate Extend",
        "Radial Sweep",
        "Duplicate Clone",
        "Clone",
        "Duplicate Array",
        "Array",
        "Radial Array",
        "Duplicate Duplicate",
        "Mirror",
    ];
    let tops: Vec<f32> = order
        .iter()
        .map(|k| {
            a.toolbox_rects
                .get(*k)
                .unwrap_or_else(|| panic!("{k}"))
                .top()
        })
        .collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
    for tool in [
        Tool::Lathe,
        Tool::Clone,
        Tool::Array,
        Tool::RadialArray,
        Tool::Mirror,
    ] {
        // The tab is a form: its rows are found by their command lines,
        // or a pop-up button's by its first line (N23: Clone heads the
        // Clone / Scatter Clone button).
        let row = a
            .form_rects
            .get(tool.label())
            .or_else(|| a.form_rects.get(&format!("flyout:{}", tool.label())))
            .unwrap_or_else(|| panic!("{}", tool.label()))
            .center();
        click(&mut a, &ctx, size, row);
        assert_eq!(live_tool(&a), Some(tool), "{}", a.status);
        // Arming changes nothing (DS-30).
        assert_eq!(mesh(&a).faces.len(), 4);
        draw(&mut a, &ctx, size, vec![]);
        click(&mut a, &ctx, size, row);
        assert_eq!(live_tool(&a), None, "a second click drops it");
    }
    // DS-61 (v1.4): the button is Radial Sweep; "lathe" is an alias.
    assert_eq!(Tool::Lathe.label(), "Radial Sweep");
    assert_eq!(tool_info::by_name("lathe"), Some(Tool::Lathe));
}

#[test]
fn mirror_click_places_the_centre_and_the_grip_follows_the_pointer() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    draw(&mut a, &ctx, size, vec![]);
    a.activate(Tool::Mirror);
    draw(&mut a, &ctx, size, vec![]);
    // MS-01: a click away from the handle shows the result with the
    // centre where the click was, on the work plane.
    let away = screen(&a, DVec3::new(2.5, 0., 1.5));
    click(&mut a, &ctx, size, away);
    assert!(live_params(&a).duplicate.placed, "{}", a.status);
    let centre = live_params(&a).duplicate.mirror.center;
    assert!(
        (centre - DVec3::new(2.5, 0., 1.5)).length() < 0.05,
        "{centre}"
    );
    // MS-02: the centre grip follows the pointer, not only along X.
    draw(&mut a, &ctx, size, vec![]);
    let from = screen(&a, centre);
    let to = screen(&a, DVec3::new(-1., 0., 0.5));
    drag(&mut a, &ctx, size, from, to);
    let centre = live_params(&a).duplicate.mirror.center;
    assert!(
        (centre - DVec3::new(-1., 0., 0.5)).length() < 0.05,
        "{centre}"
    );
    a.run(Command::Drop);
    assert_eq!(a.editor.history.undo.last().unwrap().label, "Mirror");
}

/// MIC-01..04, MIC-06: no handle before the first press, which places the
/// centre and the copy anywhere, the plane's own centre included; only
/// that press counts. Later clicks change nothing.
#[test]
fn mirror_places_once_and_later_clicks_change_nothing() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    draw(&mut a, &ctx, size, vec![]);
    a.activate(Tool::Mirror);
    a.snapping.enabled = false;
    draw(&mut a, &ctx, size, vec![]);
    let before = mesh(&a).faces.len();
    let centre = live_params(&a).duplicate.mirror.center;
    let (at, away) = (screen(&a, centre), screen(&a, DVec3::new(1.5, 0., 1.5)));
    drag(&mut a, &ctx, size, at, away);
    let placed = live_params(&a).duplicate;
    assert!(placed.placed, "{}", a.status);
    assert!(placed.mirror.center.distance(centre) < 0.05, "{placed:?}");
    assert_eq!(mesh(&a).faces.len(), 2 * before);
    for later in [at, away] {
        draw(&mut a, &ctx, size, vec![]);
        click(&mut a, &ctx, size, later);
        assert_eq!(live_params(&a).duplicate, placed);
        assert_eq!(mesh(&a).faces.len(), 2 * before);
    }
}

/// #1917, MS-01..03: Mirror's centre snaps to the mesh being mirrored
/// when it's placed and when its grip is dragged; Layers = Background
/// leaves that mesh out.
#[test]
fn mirror_centre_snaps_to_its_own_mesh_unless_layers_leave_it_out() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    draw(&mut a, &ctx, size, vec![]);
    a.activate(Tool::Mirror);
    a.snapping.enabled = true;
    draw(&mut a, &ctx, size, vec![]);
    let nudge = vec2(6., -5.);
    let corner = DVec3::new(1., 0., 1.);
    let at = screen(&a, corner) + nudge;
    click(&mut a, &ctx, size, at);
    assert_eq!(
        live_params(&a).duplicate.mirror.center,
        corner,
        "{}",
        a.status
    );
    // The grip drag snaps too, onto another of its points.
    draw(&mut a, &ctx, size, vec![]);
    let other = DVec3::new(2., 0., 0.);
    let (from, to) = (screen(&a, corner), screen(&a, other) + nudge);
    drag(&mut a, &ctx, size, from, to);
    assert_eq!(live_params(&a).duplicate.mirror.center, other);
    // MS-03: with Layers = Background the mirrored mesh is no target.
    a.snapping.layers = crate::snapping::Layers::Background;
    draw(&mut a, &ctx, size, vec![]);
    let near_corner = screen(&a, corner) + nudge;
    let from = screen(&a, other);
    drag(&mut a, &ctx, size, from, near_corner);
    let centre = live_params(&a).duplicate.mirror.center;
    assert_ne!(centre, corner);
    assert!((centre - corner).length() < 0.1, "{centre}");
}

#[test]
fn mirror_centre_grip_moves_freely() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    draw(&mut a, &ctx, size, vec![]);
    a.activate(Tool::Mirror);
    a.snapping.enabled = false;
    draw(&mut a, &ctx, size, vec![]);
    let from = screen(&a, DVec3::new(1.5, 0., 1.5));
    click(&mut a, &ctx, size, from);
    draw(&mut a, &ctx, size, vec![]);
    let target = DVec3::new(-0.5, 0., 1.2);
    let to = screen(&a, target);
    drag(&mut a, &ctx, size, from, to);
    let mirror = live_params(&a).duplicate.mirror;
    assert!(mirror.center.distance(target) < 0.05, "{mirror:?}");
    assert_eq!(mirror.axis, 0);
    assert_eq!(mirror.angle, 0.);
}

#[test]
fn mirror_centre_grip_snaps_to_source_vertex() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    draw(&mut a, &ctx, size, vec![]);
    a.activate(Tool::Mirror);
    a.snapping.enabled = true;
    a.snapping.global = crate::snapping::Targets::vertex_only();
    draw(&mut a, &ctx, size, vec![]);
    let from = screen(&a, DVec3::new(1.5, 0., 1.5));
    click(&mut a, &ctx, size, from);
    draw(&mut a, &ctx, size, vec![]);
    let target = DVec3::new(1., 0., 1.);
    let to = screen(&a, target) + vec2(6., -5.);
    drag(&mut a, &ctx, size, from, to);
    let mirror = live_params(&a).duplicate.mirror;
    assert_eq!(mirror.center, target);
    assert_eq!(mirror.axis, 0);
    assert_eq!(mirror.angle, 0.);
}

/// MIC-10: once the centre is placed, a press and drag in empty space
/// changes nothing, like a click there (MIC-04).
#[test]
fn mirror_later_drags_in_empty_space_change_nothing() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    draw(&mut a, &ctx, size, vec![]);
    a.activate(Tool::Mirror);
    a.snapping.enabled = false;
    draw(&mut a, &ctx, size, vec![]);
    let at = screen(&a, DVec3::new(1.5, 0., 1.5));
    click(&mut a, &ctx, size, at);
    draw(&mut a, &ctx, size, vec![]);
    let (placed, copied) = (live_params(&a).duplicate, mesh(&a).clone());
    let steps = a.editor.history.undo.len();
    let from = screen(&a, DVec3::new(-1., 0., -0.5));
    let to = screen(&a, DVec3::new(-1.5, 0., 1.));
    drag(&mut a, &ctx, size, from, to);
    assert_eq!(live_params(&a).duplicate, placed);
    assert_eq!(*mesh(&a), copied);
    assert_eq!(a.editor.history.undo.len(), steps);
}

/// MIC-11, MIC-12: with World Axis ticked in the snapping options, the
/// centre handle jumps onto either world axis seen in the view and stays
/// free along it. Mirror's own saved Snap to World Axis plays no part.
#[test]
fn mirror_centre_grip_snaps_to_both_world_axes_by_the_snapping_tick() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    draw(&mut a, &ctx, size, vec![]);
    a.activate(Tool::Mirror);
    a.snapping.enabled = true;
    a.snapping.global = crate::snapping::Targets::vertex_only();
    a.snapping.global.vertex = false;
    a.snapping.global.world_axis = true;
    draw(&mut a, &ctx, size, vec![]);
    let away = screen(&a, DVec3::new(1.5, 0., 1.5));
    click(&mut a, &ctx, size, away);
    // Drags the grip to `off` points from `target`; where it ends up.
    let place = |a: &mut Operandi, target: DVec3, off: Vec2| {
        draw(a, &ctx, size, vec![]);
        let from = screen(a, live_params(a).duplicate.mirror.center);
        let to = screen(a, target) + off;
        drag(a, &ctx, size, from, to);
        live_params(a).duplicate.mirror.center
    };
    // Axis X: the plane faces X, and both lines count all the same.
    let (on_z, on_x) = (DVec3::new(0., 0., 1.4), DVec3::new(1.4, 0., 0.));
    let c = place(&mut a, on_z, vec2(12., 0.));
    assert!(c.x == 0. && (c.z - 1.4).abs() < 0.05, "{c}");
    let c = place(&mut a, on_x, vec2(0., 12.));
    assert!(c.z == 0. && (c.x - 1.4).abs() < 0.05, "{c}");
    // Past Inner Range (24) it is free.
    let c = place(&mut a, on_z, vec2(30., 0.));
    assert!(c.x.abs() > 1e-3, "{c}");
    let c = place(&mut a, on_x, vec2(0., 30.));
    assert!(c.z.abs() > 1e-3, "{c}");
    // Near the crossing it lands on both (MIC-15).
    for off in [vec2(10., 10.), vec2(5., 15.), vec2(15., 5.)] {
        let c = place(&mut a, DVec3::ZERO, off);
        assert_eq!(c, DVec3::ZERO, "{off:?}");
    }
    // Only Vertex ticked: no jump, though Mirror's own setting is on.
    a.snapping.global = crate::snapping::Targets::vertex_only();
    assert!(live_params(&a).duplicate.mirror.snap_world_axis);
    let c = place(&mut a, on_z, vec2(12., 0.));
    assert!(c.x.abs() > 1e-3, "{c}");
}

/// MIC-14, MIC-16: the lines are the work plane's own, moved and turned
/// with it, not the world's; the first press doesn't snap to them. The
/// centre stays on a tilted work plane.
#[test]
fn mirror_centre_grip_snaps_to_a_moved_work_planes_axes() {
    use glam::{DMat3, DQuat, EulerRot};
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    for tilt in [0., 0.4] {
        let mut a = grid_app(&ctx);
        let turn = DQuat::from_euler(EulerRot::YXZ, 30_f64.to_radians(), tilt, 0.);
        let center = DVec3::new(0.7, 0.3, 0.6);
        a.run(Command::Workplane(
            operandi_core::Workplane::fixed_with_frame(center, DMat3::from_quat(turn)),
        ));
        draw(&mut a, &ctx, size, vec![]);
        a.activate(Tool::Mirror);
        a.snapping.enabled = true;
        a.snapping.global = crate::snapping::Targets::vertex_only();
        a.snapping.global.vertex = false;
        a.snapping.global.world_axis = true;
        draw(&mut a, &ctx, size, vec![]);
        let frame = a.editor.scene.workplane_origin_frame();
        let at =
            |a: &Operandi, x: f64, z: f64| screen(a, frame.transform_point3(DVec3::new(x, 0., z)));
        // The first press, 12 points off the plane's X axis line.
        let press = at(&a, 1.5, 0.) + vec2(0., 12.);
        click(&mut a, &ctx, size, press);
        let c = live_params(&a).duplicate.mirror.center;
        assert!(c.y.abs() < 1e-9 && c.z.abs() > 1e-3, "tilt {tilt}: {c}");
        // The same spot by a drag lands on the line.
        draw(&mut a, &ctx, size, vec![]);
        let away = at(&a, 1.5, 1.2);
        drag(&mut a, &ctx, size, press, away);
        draw(&mut a, &ctx, size, vec![]);
        drag(&mut a, &ctx, size, away, press);
        let c = live_params(&a).duplicate.mirror.center;
        assert!(c.y.abs() < 1e-9 && c.z.abs() < 1e-9, "tilt {tilt}: {c}");
        assert!((c.x - 1.5).abs() < 0.1, "tilt {tilt}: {c}");
        // On the world's own Z axis it stays free.
        draw(&mut a, &ctx, size, vec![]);
        let world = screen(&a, DVec3::new(0., 0., 2.));
        let grip = at(&a, c.x, 0.);
        drag(&mut a, &ctx, size, grip, world);
        let c = live_params(&a).duplicate.mirror.center;
        assert!(c.x.abs() > 0.05 && c.z.abs() > 0.05, "tilt {tilt}: {c}");
    }
}

#[test]
fn clone_press_drag_sets_the_step_and_right_drag_the_count() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    draw(&mut a, &ctx, size, vec![]);
    a.activate(Tool::Clone);
    draw(&mut a, &ctx, size, vec![]);
    // CL-20: Offset = pointer − press on the work plane.
    let from = screen(&a, DVec3::new(0.5, 0., 0.5));
    let to = screen(&a, DVec3::new(0.5, 0., 3.5));
    drag(&mut a, &ctx, size, from, to);
    let offset = live_params(&a).duplicate.clone.offset;
    assert!(
        (offset - DVec3::new(0., 0., 3.)).length() < 0.05,
        "{offset}"
    );
    assert_eq!(mesh(&a).faces.len(), 5);
    // CL-22: right-drag 40 px right adds two clones.
    let at = screen(&a, DVec3::new(3., 0., 1.));
    right_drag(&mut a, &ctx, size, at, at + vec2(40., 0.));
    assert_eq!(live_params(&a).duplicate.clone.count, 3, "{}", a.status);
    assert_eq!(mesh(&a).faces.len(), 7);
}

#[test]
fn array_first_click_spaces_by_size() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    draw(&mut a, &ctx, size, vec![]);
    a.activate(Tool::Array);
    draw(&mut a, &ctx, size, vec![]);
    // AR-20: Offset = the source's size (flat in Y), 2 × 1 × 2 pieces.
    let at = screen(&a, DVec3::new(3., 0., 3.));
    click(&mut a, &ctx, size, at);
    let p = live_params(&a).duplicate.array;
    assert_eq!(p.offset, DVec3::new(2., 0., 2.), "{}", a.status);
    assert_eq!(mesh(&a).faces.len(), 16);
}

#[test]
fn radial_array_click_sets_the_centre() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    draw(&mut a, &ctx, size, vec![]);
    a.activate(Tool::RadialArray);
    draw(&mut a, &ctx, size, vec![]);
    // LT-30 / RA-20: the first click sets Center on the work plane.
    let at = screen(&a, DVec3::new(-0.5, 0., 1.));
    click(&mut a, &ctx, size, at);
    let c = live_params(&a).duplicate.radial.circle.center;
    assert!(
        (c - DVec3::new(-0.5, 0., 1.)).length() < 0.05,
        "{c} {}",
        a.status
    );
    assert_eq!(mesh(&a).faces.len(), 4 * 8);
    // A second click away moves the axis; it doesn't copy the copies.
    let steps = a.editor.history.undo.len();
    let at = screen(&a, DVec3::new(-0.5, 0., 2.));
    click(&mut a, &ctx, size, at);
    let c = live_params(&a).duplicate.radial.circle.center;
    assert!((c - DVec3::new(-0.5, 0., 2.)).length() < 0.05, "{c}");
    assert_eq!(mesh(&a).faces.len(), 4 * 8);
    assert_eq!(a.editor.history.undo.len(), steps);
}

#[test]
fn typed_duplicate_fields_reach_the_tool() {
    let ctx = Context::default();
    let mut a = grid_app(&ctx);
    a.activate(Tool::Mirror);
    a.fields.insert("mirror_angle".into(), "90".into());
    assert!(a.confirm_fields(), "{}", a.status);
    assert_eq!(live_params(&a).duplicate.mirror.angle, 90.);
    a.fields.insert("mirror_angle".into(), "400".into());
    assert!(!a.confirm_fields());
    a.clear_fields();
    a.run(Command::Drop);
    a.activate(Tool::Lathe);
    a.fields.insert("circle_count".into(), "8".into());
    assert!(a.confirm_fields(), "{}", a.status);
    assert_eq!(live_params(&a).duplicate.lathe.circle.count, 8);
    a.run(Command::Drop);
    a.activate(Tool::Array);
    a.fields.insert("array_count1".into(), "2".into());
    assert!(a.confirm_fields(), "{}", a.status);
    assert_eq!(live_params(&a).duplicate.array.count, [2, 2, 2]);
}

#[test]
fn name_map_tool_ids_start_the_tools() {
    let ctx = Context::default();
    let mut a = grid_app(&ctx);
    for (id, tool) in [
        ("\"*.mirror\"", Tool::Mirror),
        ("\"Radial Sweep\"", Tool::Lathe),
        ("\"*.clone\"", Tool::Clone),
        ("\"*.array\"", Tool::Array),
        ("\"*.Radial Array\"", Tool::RadialArray),
    ] {
        a.execute(&format!("tool.set {id} on"));
        assert_eq!(live_tool(&a), Some(tool), "{id}: {}", a.status);
        a.run(Command::Drop);
    }
}

#[test]
fn detriangulate_opens_its_dialog_and_ok_is_one_step() {
    let ctx = Context::default();
    // Tall enough to show the whole Polygon tab without scrolling.
    let size = vec2(1440., 2200.);
    let mut a = grid_app(&ctx);
    // Split each quad on its diagonal.
    let m = mesh(&a).clone();
    let mut tri = m.clone();
    tri.faces = m
        .faces
        .iter()
        .flat_map(|f| {
            let v = &f.vertices;
            [
                crate::tests::face(vec![v[0], v[1], v[2]]),
                crate::tests::face(vec![v[0], v[2], v[3]]),
            ]
        })
        .collect();
    a.editor.scene.active_mut().unwrap().mesh = tri.into();
    a.category = toolbox::Category::Polygon;
    draw(&mut a, &ctx, size, vec![]);
    let row = button_by_line(&a, "Detriangulate").center();
    click(&mut a, &ctx, size, row);
    assert!(a.detriangulate.is_some(), "{}", a.status);
    // The dialog's values are the remembered options.
    let o = a.detriangulate.as_ref().unwrap().options();
    assert_eq!(
        o,
        *a.editor.presets.get::<operandi_core::DetriangulatePreset>()
    );
    // While it is open, the viewport shows the edges OK would remove:
    // the four diagonals, as the edit itself pairs them.
    let preview = a.detriangulate.as_ref().unwrap().preview.clone();
    assert_eq!(preview.len(), 4);
    assert_eq!(preview, a.editor.detriangulate_preview(&o).unwrap());
    // Options that join nothing preview nothing, at once.
    a.detriangulate
        .as_mut()
        .unwrap()
        .form
        .values
        .set("max_angle", form::Value::Number(10.));
    draw(&mut a, &ctx, size, vec![]);
    assert!(a.detriangulate.as_ref().unwrap().preview.is_empty());
    a.detriangulate = None;
    let steps = a.editor.history.undo.len();
    // Closed: no preview is drawn (it lives in the dialog).
    assert!(a.detriangulate.is_none());
    a.run_detriangulate();
    assert_eq!(mesh(&a).faces.len(), 4, "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    assert_eq!(a.editor.history.undo.last().unwrap().label, "Detriangulate");
    // Nothing left to join: nothing changes, and the status says so.
    a.run_detriangulate();
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    assert!(a.status.contains("No triangle pairs"), "{}", a.status);
}

/// Clone, a 2 x 2 grid face 0 cloned 1.5 m along X (CL-20), ready for
/// its handle drags. The top view shows x and z from about -1.3 to 3.1.
fn cloned_once(ctx: &Context, size: Vec2) -> Operandi {
    let mut a = grid_app(ctx);
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    draw(&mut a, ctx, size, vec![]);
    a.activate(Tool::Clone);
    draw(&mut a, ctx, size, vec![]);
    let from = screen(&a, DVec3::new(0.5, 0., 0.5));
    let to = screen(&a, DVec3::new(2., 0., 0.5));
    drag(&mut a, ctx, size, from, to);
    draw(&mut a, ctx, size, vec![]);
    a
}

#[test]
fn clone_axis_arrow_changes_one_offset_part() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = cloned_once(&ctx, size);
    // CL-41: the Z arrow at the first copy changes Offset Z only.
    let tip = a.duplicate_centre() + live_params(&a).duplicate.clone.offset;
    let grip = a.clone_arrow(tip, 2, a.viewport_rect);
    let from = screen(&a, grip);
    let to = screen(&a, grip + DVec3::new(0.3, 0., 1.));
    drag(&mut a, &ctx, size, from, to);
    let offset = live_params(&a).duplicate.clone.offset;
    assert!(
        (offset - DVec3::new(1.5, 0., 1.)).length() < 0.05,
        "{offset} {}",
        a.status
    );
    assert_eq!(mesh(&a).faces.len(), 5);
}

#[test]
fn clone_cube_moves_the_offset_end_freely() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = cloned_once(&ctx, size);
    // CL-42: the cube at the first copy follows the pointer.
    let tip = a.duplicate_centre() + live_params(&a).duplicate.clone.offset;
    let from = screen(&a, tip);
    let to = screen(&a, tip + DVec3::new(-1., 0., 1.));
    drag(&mut a, &ctx, size, from, to);
    let offset = live_params(&a).duplicate.clone.offset;
    assert!(
        (offset - DVec3::new(0.5, 0., 1.)).length() < 0.05,
        "{offset}"
    );
}

#[test]
fn clone_drag_off_the_grips_nudges_instead_of_cloning_again() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = cloned_once(&ctx, size);
    let steps = a.editor.history.undo.len();
    // CL-44: a drag away from the grips moves the Offset end by the drag;
    // the copy count stays and nothing is applied.
    let from = screen(&a, DVec3::new(-0.5, 0., 2.));
    let to = screen(&a, DVec3::new(-0.5, 0., 2.5));
    drag(&mut a, &ctx, size, from, to);
    let offset = live_params(&a).duplicate.clone.offset;
    assert!(
        (offset - DVec3::new(1.5, 0., 0.5)).length() < 0.05,
        "{offset}"
    );
    assert_eq!(mesh(&a).faces.len(), 5);
    assert_eq!(a.editor.history.undo.len(), steps);
    a.run(Command::Drop);
    assert_eq!(a.editor.history.undo.last().unwrap().label, "Clone");
}

#[test]
fn scatter_range_cross_changes_one_axis() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    draw(&mut a, &ctx, size, vec![]);
    a.activate(Tool::ScatterClone);
    draw(&mut a, &ctx, size, vec![]);
    let at = screen(&a, DVec3::new(2.5, 0., 2.5));
    click(&mut a, &ctx, size, at);
    assert!(live_params(&a).duplicate.placed, "{}", a.status);
    draw(&mut a, &ctx, size, vec![]);
    // SC-04: the X cross sets Range X; Y and Z stay 1 m.
    let p = live_params(&a);
    let grip = a.scatter_grip(&p, 0, a.viewport_rect);
    let from = screen(&a, grip);
    let to = screen(&a, grip + DVec3::new(1.5, 0., 0.));
    drag(&mut a, &ctx, size, from, to);
    let range = live_params(&a).duplicate.scatter.generator.range;
    assert!(
        (range - DVec3::new(2.5, 1., 1.)).length() < 0.05,
        "{range} {}",
        a.status
    );
    // SC-05: the centre grip moves Center.
    draw(&mut a, &ctx, size, vec![]);
    let from = screen(&a, DVec3::ZERO);
    let to = screen(&a, DVec3::new(0., 0., 2.));
    drag(&mut a, &ctx, size, from, to);
    let centre = live_params(&a).duplicate.scatter.generator.centre;
    assert!(
        (centre.x).abs() < 0.05 && (centre.z - 2.).abs() < 0.05,
        "{centre}"
    );
}

#[test]
fn radial_array_centre_cube_moves_the_centre() {
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    draw(&mut a, &ctx, size, vec![]);
    a.activate(Tool::RadialArray);
    draw(&mut a, &ctx, size, vec![]);
    let at = screen(&a, DVec3::new(-0.5, 0., 1.));
    click(&mut a, &ctx, size, at);
    draw(&mut a, &ctx, size, vec![]);
    // RA-40: the cube on the axis drags Center; nothing is copied again.
    let from = screen(&a, DVec3::new(-0.5, 0., 1.));
    let to = screen(&a, DVec3::new(-1.2, 0., 1.));
    drag(&mut a, &ctx, size, from, to);
    let c = live_params(&a).duplicate.radial.circle.center;
    assert!((c.x + 1.2).abs() < 0.05 && (c.z - 1.).abs() < 0.05, "{c}");
    assert_eq!(mesh(&a).faces.len(), 4 * 8);
}
