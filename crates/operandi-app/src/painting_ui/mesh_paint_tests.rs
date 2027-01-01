//! Mesh Paint's placer in the app (missing-tools-g6 MP-03..08, MP-15,
//! MP-18): each paint mode driven through the viewport gesture, from the
//! Duplicate and Main tab buttons' commands.
use crate::create_utility::Utility;
use crate::tests::draw;
use crate::*;
use operandi_core::mesh_paint::{GeometrySource, MeshPaintSettings, PaintEffect, PaintMode};

/// The cube's place in the list: the plane, made while the cube is
/// selected, goes directly before it (PCL-21).
const CUBE: usize = 1;

/// A unit cube (the background) and a 10 m plane facing up (the target,
/// selected), seen from the top.
fn app(ctx: &Context) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    a.run(Command::InsertUnit {
        tool: Tool::Box,
        destination: operandi_core::UnitDestination::NewMesh,
    });
    a.run(Command::InsertShapeUnit(
        operandi_core::UnitShape::Plane,
        operandi_core::UnitDestination::NewMesh,
    ));
    let mut plane: operandi_core::Mesh = (*a.editor.scene.active().unwrap().mesh).clone();
    for v in &mut plane.vertices {
        *v *= 10.;
    }
    a.editor.scene.active_mut().unwrap().mesh = plane.into();
    a.editor.synchronize_identities().unwrap();
    a.camera.view = View::Top;
    draw(&mut a, ctx, vec2(1440., 900.), vec![]);
    a
}

fn faces(a: &Operandi) -> usize {
    a.editor.scene.active().unwrap().mesh.faces.len()
}

/// One gesture from `from` to `to` with Mesh Paint on in `mode`.
fn paint(a: &mut Operandi, mode: PaintMode, from: Vec2, to: Vec2, mods: Modifiers) {
    if let Some(Utility::MeshPaint(s)) = &mut a.utility {
        s.mode = mode;
    }
    let r = a.viewport_rect;
    let (p, q) = (r.center() + from, r.center() + to);
    let Some(input::GestureKind::Utility(drag)) = a.utility_press(p, r, mods, false) else {
        panic!("Mesh Paint takes the press: {}", a.status);
    };
    for k in 1..=10 {
        a.utility_drag(&drag, p, p + (q - p) * (k as f32 / 10.), r);
    }
    a.utility_release(&drag, q, r);
}

#[test]
fn each_paint_mode_places_its_copies_as_one_step() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.execute("Mesh Paint");
    assert!(
        matches!(a.utility, Some(Utility::MeshPaint(s)) if !s.instances),
        "{}",
        a.status
    );
    let cube = 6;
    for (mode, from, to, copies) in [
        // MP-03: one copy where the drag ends.
        (PaintMode::Slide, vec2(-50., 0.), vec2(50., 0.), 1),
        // MP-05: one copy at the click.
        (PaintMode::Drop, vec2(0., 0.), vec2(40., 0.), 1),
        (PaintMode::DropNoScale, vec2(0., 0.), vec2(0., 40.), 1),
        // MP-06..08: Linear Count 2, Array 2 × 2, Radial Count 6.
        (PaintMode::Linear, vec2(-100., 0.), vec2(100., 0.), 2),
        (PaintMode::Array, vec2(-100., -100.), vec2(100., 100.), 4),
        (PaintMode::Radial, vec2(0., 0.), vec2(100., 0.), 6),
    ] {
        let (before, steps) = (faces(&a), a.editor.history.undo.len());
        paint(&mut a, mode, from, to, Modifiers::NONE);
        assert_eq!(faces(&a) - before, copies * cube, "{mode:?}: {}", a.status);
        assert_eq!(
            a.editor.history.undo.len(),
            steps + 1,
            "{mode:?}: one step (MP-16)"
        );
    }
}

#[test]
fn strokes_scatter_copies_inside_the_brush() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.execute("Mesh Paint");
    let before = faces(&a);
    paint(
        &mut a,
        PaintMode::Strokes,
        vec2(-200., 0.),
        vec2(200., 0.),
        Modifiers::NONE,
    );
    let added = (faces(&a) - before) / 6;
    assert!(added > 1, "{}", a.status);
    // Every copy sits within the brush of the stroke's line (top view:
    // screen y is world -z; 20 px at this zoom is well under 1 m).
    let m = &a.editor.scene.active().unwrap().mesh;
    for v in &m.vertices[4..] {
        assert!(v.z.abs() < 2., "{v}");
    }
}

#[test]
fn mesh_paint_instance_makes_instance_items() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let cube = a.editor.scene.items[CUBE].id;
    a.execute("Mesh Paint Instance");
    assert!(matches!(
        a.utility,
        Some(Utility::MeshPaint(MeshPaintSettings {
            instances: true,
            ..
        }))
    ));
    if let Some(Utility::MeshPaint(s)) = &mut a.utility {
        s.parent = operandi_core::duplicate_items::ParentMode::Root;
    }
    paint(
        &mut a,
        PaintMode::Linear,
        vec2(-100., 0.),
        vec2(100., 0.),
        Modifiers::NONE,
    );
    let copies: Vec<_> = a
        .editor
        .scene
        .items
        .iter()
        .filter(|i| i.instance_of == Some(cube))
        .collect();
    assert_eq!(copies.len(), 2, "{}", a.status);
    assert!(copies.iter().all(|i| i.parent == Some(cube)), "MP-15 Root");
    assert_eq!(faces(&a), 1, "the target stays as it was");
}

#[test]
fn mesh_paint_places_base_on_subdivided_surface() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    // Paint a small cube whose origin is at the centre of its bottom face
    // onto a much larger, rounded cube.
    let mut target = (*a.editor.scene.items[CUBE].mesh).clone();
    for v in &mut target.vertices {
        *v *= 10.;
    }
    let count = target.vertices.len();
    a.editor.scene.active_mut().unwrap().mesh = target.into();
    let mut source = (*a.editor.scene.items[CUBE].mesh).clone();
    for v in &mut source.vertices {
        v.y += 0.5;
    }
    a.editor.scene.items[CUBE].mesh = source.into();
    a.editor.synchronize_identities().unwrap();
    a.run(Command::ToggleSubdivision(
        operandi_core::subdivision::Toggle::CatmullClark,
    ));
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 20.;
    draw(&mut a, &ctx, vec2(1440., 900.), vec![]);
    let r = a.viewport_rect;
    let (expected, _) = a
        .pick_surface()
        .pick_point_normal(&a.camera, r.center(), r)
        .unwrap();
    assert!(expected.y > 1. && expected.y < 5., "{expected}");
    let (origin, direction) = a.camera.ray(r.center(), r);
    let target_id = a.editor.scene.active().unwrap().id;
    let (core_hit, _) = a
        .editor
        .scene
        .surface_hit(target_id, origin, direction)
        .unwrap();
    assert!(core_hit.abs_diff_eq(expected, 1e-9));

    a.execute("Mesh Paint");
    let drag = press_and_drag(&mut a, PaintMode::Slide, Vec2::ZERO, Vec2::ZERO, 0);
    let check_base = |a: &Operandi| {
        let mesh = &a.editor.scene.active().unwrap().mesh;
        let source = &a.editor.scene.items[CUBE].mesh;
        assert_eq!(mesh.vertices.len(), count + source.vertices.len());
        let base = source
            .vertices
            .iter()
            .zip(&mesh.vertices[count..])
            .filter(|(v, _)| v.y == 0.)
            .map(|(_, &v)| v)
            .sum::<DVec3>()
            / 4.;
        assert!(base.abs_diff_eq(expected, 1e-9), "{base} vs {expected}");
    };
    check_base(&a);
    a.utility_release(&drag, r.center(), r);
    check_base(&a);
}

#[test]
fn without_a_background_it_says_so() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    // Hide the cube: no visible background.
    a.editor.scene.items.remove(CUBE);
    a.execute("Mesh Paint");
    let r = a.viewport_rect;
    a.utility_press(r.center(), r, Modifiers::NONE, false);
    assert_eq!(a.status, operandi_core::mesh_paint::NO_SOURCE);
}

/// MP-18: the Duplicate tab's Mesh Paint button wears the rendered icons,
/// the Alt variant its own.
#[test]
fn the_buttons_wear_their_rendered_icons() {
    use crate::form::command_form::{FormRef, Variant};
    let a = Operandi::empty();
    {
        let form = "toolbox.duplicate";
        // #2217: the first entry of the Mesh Paint menu.
        let menu = a.forms.get(form).unwrap().controls.iter();
        let mut menu = menu.filter_map(|c| match &c.form {
            Some(FormRef::Inline(menu)) => menu.controls.first(),
            _ => None,
        });
        let control = menu.find(|c| c.label == "Mesh Paint").expect(form);
        assert_eq!(control.command.as_deref(), Some("Mesh Paint"), "{form}");
        assert_eq!(control.icon.as_deref(), Some("mesh-paint"), "{form}");
        assert!(icons::Icon::from_slug("mesh-paint").is_some());
        match &control.variants.alt {
            Some(Variant::Shown { icon, .. }) => {
                assert_eq!(icon, "mesh-paint-instance");
                assert!(icons::Icon::from_slug(icon).is_some());
            }
            other => panic!("{form}: {other:?}"),
        }
    }
}

/// #46.1: the Mesh Paint buttons light while it is on, each variant by its
/// own name; the plain button stays lit for any of them.
#[test]
fn the_buttons_light_while_mesh_paint_is_on() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    for line in ["Mesh Paint", "Mesh Paint Instance", "Mesh Paint Instancer"] {
        assert!(!a.line_state(line).unwrap().on, "{line} off at first");
    }
    a.execute("Mesh Paint");
    assert!(a.line_state("Mesh Paint").unwrap().on, "{}", a.status);
    assert!(!a.line_state("Mesh Paint Instance").unwrap().on);
    a.drop_utility();
    a.execute("Mesh Paint Instance");
    assert!(a.line_state("Mesh Paint Instance").unwrap().on);
    assert!(a.line_state("Mesh Paint").unwrap().on);
    assert!(!a.line_state("Mesh Paint Instancer").unwrap().on);
    a.drop_utility();
    a.execute("Mesh Paint Instancer");
    assert!(a.line_state("Mesh Paint Instancer").unwrap().on);
    a.drop_utility();
    assert!(!a.line_state("Mesh Paint").unwrap().on);
}

/// #46.2: turned off and on again, Mesh Paint keeps the settings it had;
/// which variant was started still decides Create Instances / Instancer.
#[test]
fn it_remembers_its_settings_between_uses() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.execute("Mesh Paint");
    let mut changed = match a.utility {
        Some(Utility::MeshPaint(s)) => s,
        other => panic!("{other:?}"),
    };
    changed.mode = PaintMode::Radial;
    changed.radial_count = 9;
    changed.brush_size = 42.;
    // The panel's edits arrive through its publish step.
    use crate::tool_form::ToolFields;
    crate::create_utility::UtilityFields::publish(&mut a, Utility::MeshPaint(changed)).unwrap();
    a.execute("Mesh Paint");
    assert!(a.utility.is_none(), "the second run turns it off");
    a.execute("Mesh Paint");
    let Some(Utility::MeshPaint(s)) = a.utility else {
        panic!("{}", a.status);
    };
    assert_eq!(s.mode, PaintMode::Radial);
    assert_eq!(s.radial_count, 9);
    assert_eq!(s.brush_size, 42.);
    assert!(!s.instances && !s.replicas);
    a.drop_utility();
    a.execute("Mesh Paint Instance");
    let Some(Utility::MeshPaint(s)) = a.utility else {
        panic!("{}", a.status);
    };
    assert_eq!(s.radial_count, 9, "the variants share the memory");
    assert!(s.instances && !s.replicas);
}

/// #46.3: the count fields' arrows step in whole numbers, so a drag on
/// them changes the count instead of being refused as a fraction.
#[test]
fn the_count_fields_scrub_in_whole_numbers() {
    use crate::scrub::Kind;
    for key in ["mp_linear", "mp_array_x", "mp_array_y", "mp_radial"] {
        assert_eq!(Kind::for_field(key, "", None), Kind::Count, "{key}");
    }
}

/// #46.8: both instance switches say what they do, each its own tip.
#[test]
fn both_instance_switches_have_tooltips() {
    use crate::tool_form::{Item, ToolFields};
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.execute("Mesh Paint");
    let u = a.utility.unwrap();
    let form = crate::create_utility::UtilityFields::form(&a, &u);
    let tip = |label: &str| {
        form.items
            .iter()
            .find_map(|i| match i {
                Item::Field(f) if f.row.label == label => Some(f.row.tooltip.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{label} is on the panel"))
    };
    let (instances, instancer) = (tip("Create Instances"), tip("Create Instancer"));
    assert!(!instances.is_empty(), "Create Instances has a tooltip");
    assert!(!instancer.is_empty(), "Create Instancer has a tooltip");
    assert_ne!(instances, instancer, "the two tips differ");
}

/// Press with Mesh Paint on in `mode` at `from` and drag `k` tenths of
/// the way to `to` without letting go.
fn press_and_drag(
    a: &mut Operandi,
    mode: PaintMode,
    from: Vec2,
    to: Vec2,
    tenths: usize,
) -> crate::create_utility::UtilityDrag {
    if let Some(Utility::MeshPaint(s)) = &mut a.utility {
        s.mode = mode;
    }
    let r = a.viewport_rect;
    let (p, q) = (r.center() + from, r.center() + to);
    let Some(input::GestureKind::Utility(drag)) = a.utility_press(p, r, Modifiers::NONE, false)
    else {
        panic!("Mesh Paint takes the press: {}", a.status);
    };
    for k in 1..=tenths {
        a.utility_drag(&drag, p, p + (q - p) * (k as f32 / 10.), r);
    }
    drag
}

/// #265: Slide shows its copy from the press and moves it with the drag;
/// nothing is recorded until the release, which places that same copy.
#[test]
fn slide_shows_its_copy_while_the_press_is_held() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.execute("Mesh Paint");
    let (before, steps) = (faces(&a), a.editor.history.undo.len());
    let (from, to) = (vec2(-100., 0.), vec2(100., 0.));
    let drag = press_and_drag(&mut a, PaintMode::Slide, from, to, 0);
    assert_eq!(faces(&a), before + 6, "the copy shows at the press");
    let at_press = a.editor.scene.active().unwrap().mesh.vertices.clone();
    let r = a.viewport_rect;
    let p = r.center() + from;
    for k in 1..=5 {
        a.utility_drag(&drag, p, p + (to - from) * (k as f32 / 10.), r);
    }
    // A frame drawn mid-drag shows the preview without trouble.
    draw(&mut a, &ctx, vec2(1440., 900.), vec![]);
    assert_eq!(faces(&a), before + 6, "still one copy, slid");
    let mid = a.editor.scene.active().unwrap().mesh.clone();
    assert_ne!(mid.vertices, at_press, "the copy follows the drag");
    assert_eq!(a.editor.history.undo.len(), steps, "nothing recorded yet");
    a.utility_release(&drag, p + (to - from) * 0.5, r);
    assert_eq!(a.editor.history.undo.len(), steps + 1, "one step (MP-16)");
    assert_eq!(
        *a.editor.scene.active().unwrap().mesh,
        *mid,
        "the release places the copy the preview showed"
    );
    a.run(Command::Undo);
    assert_eq!(faces(&a), before, "Undo takes the copy back");
}

/// #265: Strokes builds up copy by copy while dragging, and the release
/// keeps exactly what was shown.
#[test]
fn strokes_build_up_while_dragging() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.execute("Mesh Paint");
    // Every copy stays: by default one stays by chance (MP-12), and about one
    // stroke in 3,400 this short has none yet.
    if let Some(Utility::MeshPaint(s)) = &mut a.utility {
        s.parameter1.1 = PaintEffect::None;
        s.parameter2.1 = PaintEffect::None;
    }
    let (before, steps) = (faces(&a), a.editor.history.undo.len());
    let (from, to) = (vec2(-200., 0.), vec2(200., 0.));
    let drag = press_and_drag(&mut a, PaintMode::Strokes, from, to, 3);
    let early = faces(&a);
    assert!(early > before, "copies show mid-stroke: {}", a.status);
    let r = a.viewport_rect;
    let p = r.center() + from;
    for k in 4..=10 {
        a.utility_drag(&drag, p, p + (to - from) * (k as f32 / 10.), r);
    }
    assert!(faces(&a) > early, "more copies as the stroke goes on");
    assert_eq!(a.editor.history.undo.len(), steps, "nothing recorded yet");
    let shown = a.editor.scene.active().unwrap().mesh.clone();
    a.utility_release(&drag, r.center() + to, r);
    assert_eq!(a.editor.history.undo.len(), steps + 1, "one step (MP-16)");
    assert_eq!(*a.editor.scene.active().unwrap().mesh, *shown);
}

/// #265: Mesh Paint Instance shows its instance items while dragging.
#[test]
fn instances_show_while_dragging() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let cube = a.editor.scene.items[CUBE].id;
    a.execute("Mesh Paint Instance");
    let copies = |a: &Operandi| {
        a.editor
            .scene
            .items
            .iter()
            .filter(|i| i.instance_of == Some(cube))
            .count()
    };
    let drag = press_and_drag(
        &mut a,
        PaintMode::Linear,
        vec2(-100., 0.),
        vec2(100., 0.),
        10,
    );
    assert_eq!(copies(&a), 2, "{}", a.status);
    let r = a.viewport_rect;
    a.utility_release(&drag, r.center() + vec2(100., 0.), r);
    assert_eq!(copies(&a), 2);
    a.run(Command::Undo);
    assert_eq!(copies(&a), 0);
}

/// #265: a command run mid-stroke (Undo here) never sees the shown copies:
/// it runs on the scene from before the press, and the stroke then goes on
/// from what that command left.
#[test]
fn a_command_mid_stroke_runs_without_the_preview() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.execute("Mesh Paint");
    let before = faces(&a);
    paint(
        &mut a,
        PaintMode::Drop,
        vec2(-100., 0.),
        vec2(-100., 0.),
        Modifiers::NONE,
    );
    assert_eq!(faces(&a), before + 6);
    let drag = press_and_drag(&mut a, PaintMode::Slide, vec2(100., 0.), vec2(150., 0.), 5);
    assert_eq!(faces(&a), before + 12, "the dropped copy and the shown one");
    a.run(Command::Undo);
    assert_eq!(
        faces(&a),
        before,
        "Undo took back the Drop, not the preview"
    );
    let r = a.viewport_rect;
    let at = r.center() + vec2(150., 0.);
    a.utility_drag(&drag, r.center() + vec2(100., 0.), at, r);
    assert_eq!(faces(&a), before + 6, "the stroke shows again");
    a.utility_release(&drag, at, r);
    assert_eq!(faces(&a), before + 6);
    a.run(Command::Undo);
    assert_eq!(faces(&a), before, "the slide was one step of its own");
}

/// #265: a press that ends without a release (focus lost, a dialog) keeps
/// what it painted as one step, like a sculpt or paint stroke.
#[test]
fn a_stroke_that_loses_the_pointer_keeps_its_copies() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.execute("Mesh Paint");
    let (before, steps) = (faces(&a), a.editor.history.undo.len());
    let drag = press_and_drag(&mut a, PaintMode::Slide, vec2(0., 0.), vec2(50., 0.), 5);
    a.navigation = Some(input::Navigation {
        kind: input::GestureKind::Utility(drag),
        start: Pos2::ZERO,
        last: Pos2::ZERO,
        modifiers: Modifiers::NONE,
        button: egui::PointerButton::Primary,
    });
    a.end_gesture();
    assert_eq!(faces(&a), before + 6);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    assert!(a.mesh_paint.base.is_none() && a.mesh_paint.seed == 0);
}

/// #2211: the mesh picked in Tool Properties is the one a stroke copies, and
/// the pick is still there when the tool is turned off and on again.
#[test]
fn the_picked_mesh_is_copied_and_remembered() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let cube = a.editor.scene.items[CUBE].id;
    a.execute("Mesh Paint");
    let pick = |a: &mut Operandi, source, mesh| {
        a.form_change::<crate::create_utility::UtilityFields>(move |u| {
            if let Utility::MeshPaint(s) = u {
                s.source = source;
                s.source_mesh = mesh;
            }
        });
    };
    let r = a.viewport_rect;
    pick(&mut a, GeometrySource::SpecificMesh, None);
    a.utility_press(r.center(), r, Modifiers::NONE, false);
    assert_eq!(a.status, operandi_core::mesh_paint::NO_PICKED_SOURCE);
    pick(&mut a, GeometrySource::SpecificMesh, Some(cube));
    a.drop_utility();
    a.execute("Mesh Paint");
    let before = faces(&a);
    paint(
        &mut a,
        PaintMode::Drop,
        Vec2::ZERO,
        Vec2::ZERO,
        Modifiers::NONE,
    );
    assert_eq!(faces(&a), before + 6, "{}", a.status);
}

/// Changes the live Mesh Paint as Tool Properties does.
fn set(a: &mut Operandi, change: impl Fn(&mut MeshPaintSettings) + 'static) {
    a.form_change::<crate::create_utility::UtilityFields>(move |u| {
        if let Utility::MeshPaint(s) = u {
            change(s);
        }
    });
}

/// What the live Mesh Paint copies.
fn source(a: &Operandi) -> (GeometrySource, Option<u64>) {
    match a.utility {
        Some(Utility::MeshPaint(s)) => (s.source, s.source_mesh),
        _ => panic!("Mesh Paint is on"),
    }
}

fn set_specific(a: &mut Operandi, id: u64) {
    set(a, move |s| {
        s.source = GeometrySource::SpecificMesh;
        s.source_mesh = Some(id);
    });
}

/// MPS-32: geometry, instances and Instancer each remember their own source,
/// started from their buttons or switched in the panel.
#[test]
fn each_variant_remembers_its_own_source() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let [plane, cube] = [0, CUBE].map(|i| a.editor.scene.items[i].id);
    a.execute("Mesh Paint");
    set_specific(&mut a, cube);
    a.drop_utility();
    a.execute("Mesh Paint Instance");
    assert_eq!(source(&a), (GeometrySource::RandomLayer, None));
    set_specific(&mut a, plane);
    set(&mut a, |s| s.instances = false);
    assert_eq!(source(&a), (GeometrySource::SpecificMesh, Some(cube)));
    set(&mut a, |s| s.instances = true);
    assert_eq!(source(&a), (GeometrySource::SpecificMesh, Some(plane)));
    a.drop_utility();
    a.execute("Mesh Paint Instancer");
    assert_eq!(source(&a), (GeometrySource::AllLayers, None));
}

/// MPS-35: item ids repeat between scenes, so another scene keeps the choice
/// but not the picked item, which is there again back in its own scene.
#[test]
fn a_pick_stays_with_its_scene() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let cube = a.editor.scene.items[CUBE].id;
    a.execute("Mesh Paint");
    set_specific(&mut a, cube);
    a.new_scene_tab();
    assert_eq!(source(&a), (GeometrySource::SpecificMesh, None));
    assert!(a.switch_scene(0));
    assert_eq!(source(&a), (GeometrySource::SpecificMesh, Some(cube)));
    // The only scene closed: the new one in its place has no pick either.
    a.close_active_scene();
    a.close_active_scene();
    assert_eq!(source(&a), (GeometrySource::SpecificMesh, None));
}

/// MPS-34: a saved scene closed and opened again still has its pick, but not
/// one that was never saved.
#[test]
fn a_saved_scene_opened_again_keeps_its_pick() {
    let ctx = Context::default();
    let folder = std::env::temp_dir().join(format!("mesh-paint-pick-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("picked.opscene");
    let mut a = app(&ctx);
    let cube = a.editor.scene.items[CUBE].id;
    a.execute("Mesh Paint");
    set_specific(&mut a, cube);
    assert!(a.save(path.clone()), "{}", a.status);
    a.close_active_scene();
    assert_eq!(source(&a).1, None);
    let saved = persistence::load(&path).unwrap();
    a.open_loaded(path.clone(), saved.clone());
    assert_eq!(source(&a), (GeometrySource::SpecificMesh, Some(cube)));

    a.run(Command::InsertUnit {
        tool: Tool::Sphere,
        destination: operandi_core::UnitDestination::NewMesh,
    });
    let unsaved = a.editor.scene.selection.item.unwrap();
    set_specific(&mut a, unsaved);
    a.close_active_scene();
    a.open_loaded(path, saved);
    assert_eq!(source(&a).1, None);
    std::fs::remove_dir_all(&folder).ok();
}

/// MPS-24: an empty mesh paints nothing, without a step or a "1 placed".
#[test]
fn an_empty_mesh_paints_nothing() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let plane = a.editor.scene.selection.item;
    a.editor.scene.new_mesh().unwrap();
    a.editor.synchronize_identities().unwrap();
    let empty = a.editor.scene.selection.item.unwrap();
    a.editor.scene.select_item(plane);
    a.execute("Mesh Paint");
    set_specific(&mut a, empty);
    let (before, steps) = (faces(&a), a.editor.history.undo.len());
    paint(
        &mut a,
        PaintMode::Drop,
        Vec2::ZERO,
        Vec2::ZERO,
        Modifiers::NONE,
    );
    assert_eq!((faces(&a), a.editor.history.undo.len()), (before, steps));
    assert!(!a.status.contains("placed"), "{}", a.status);
}
