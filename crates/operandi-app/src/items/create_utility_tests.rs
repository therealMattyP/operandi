//! Create panel Edit, Merge, Align and Measure groups driven through the
//! toolbox buttons and viewport clicks with synthetic egui events.
use crate::*;
use operandi_core::Mesh;

fn frame(a: &mut Operandi, ctx: &Context, events: Vec<Event>) {
    ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::MIN);
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 2000.))),
            focused: true,
            events,
            ..Default::default()
        },
        |ctx| {
            a.begin_input(ctx);
            a.compose(ctx);
            a.keep_utility_exclusive();
            a.keyboard(ctx);
        },
    );
}
fn pointer(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        pressed,
        modifiers: Modifiers::NONE,
        button: PointerButton::Primary,
    }
}
fn click(a: &mut Operandi, ctx: &Context, p: Pos2) {
    frame(a, ctx, vec![Event::PointerMoved(p)]);
    frame(a, ctx, vec![pointer(p, true), pointer(p, false)]);
    frame(a, ctx, vec![]);
}
/// The menu button on the Main tab that lists `key`, if it is in one.
fn menu_of(key: &str) -> Option<&'static str> {
    match key {
        "Ruler" | "Protractor" | "Dimensions" => Some("menu:Measure"),
        "Item Merge" | "Item Unmerge" => Some("menu:Clean Up"),
        _ => None,
    }
}
/// Clicks `key`'s button: on the Main tab, in its menu there, held under
/// another button (Paste Tool), or on the Deform tab (Align).
fn press_button(a: &mut Operandi, ctx: &Context, key: &str) {
    a.category = if key.ends_with("Align") {
        toolbox::Category::Deform
    } else {
        toolbox::Category::Create
    };
    frame(a, ctx, vec![]);
    if let Some(menu) = menu_of(key) {
        let at = a.form_rects[menu].center();
        click(a, ctx, at);
        let line = a.form_rects[key].center();
        return click(a, ctx, line);
    }
    if key == "Paste Tool" {
        let at = a.form_rects["Paste Selection"].center();
        let right = |pressed| Event::PointerButton {
            pos: at,
            pressed,
            modifiers: Modifiers::NONE,
            button: PointerButton::Secondary,
        };
        frame(a, ctx, vec![Event::PointerMoved(at)]);
        frame(a, ctx, vec![right(true), right(false)]);
        frame(a, ctx, vec![]);
        let line = a.form_rects["hold-row:Paste Tool"].center();
        return click(a, ctx, line);
    }
    let p = a
        .toolbox_rects
        .get(key)
        .unwrap_or_else(|| panic!("no {key} button"))
        .center();
    click(a, ctx, p);
}
/// An app with unit cubes at `positions`, the first active, Main tab open.
fn app(positions: &[DVec3]) -> (Operandi, Context, Vec<u64>) {
    let mut a = Operandi::empty();
    let mut ids = Vec::new();
    for &p in positions {
        a.run(Command::NewMesh);
        let item = a.editor.scene.active_mut().unwrap();
        item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
        item.transform.translation = p;
        ids.push(item.id);
    }
    a.editor.synchronize_identities().unwrap();
    a.editor.history.undo.clear();
    a.run(Command::SelectItem(Some(ids[0])));
    a.category = toolbox::Category::Create;
    a.create_folded.clear();
    let ctx = Context::default();
    theme::install(&ctx);
    frame(&mut a, &ctx, vec![]);
    (a, ctx, ids)
}

#[test]
fn copy_and_paste_buttons_add_a_selected_copy() {
    let (mut a, ctx, _) = app(&[DVec3::ZERO]);
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    press_button(&mut a, &ctx, "Copy Selection");
    assert!(a.editor.clipboard.is_some(), "{}", a.status);
    let undo = a.editor.history.undo.len();
    press_button(&mut a, &ctx, "Paste Selection");
    assert_eq!(a.editor.scene.active().unwrap().mesh.faces.len(), 7);
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    press_button(&mut a, &ctx, "Cut Selection");
    assert_eq!(a.editor.scene.active().unwrap().mesh.faces.len(), 6);
}

/// Jason, 2026-11-10: polygons, Cmd+C, another mesh, Cmd+V. With no text on
/// the system clipboard the window now sends an empty Paste event
/// (vendor/egui-winit), which must still paste into the other mesh.
#[test]
fn cmd_c_then_cmd_v_in_another_mesh_pastes_there() {
    let (mut a, ctx, ids) = app(&[DVec3::ZERO, DVec3::X * 3.]);
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0, 1].into();
    frame(&mut a, &ctx, vec![Event::Copy]);
    assert!(a.editor.clipboard.is_some(), "{}", a.status);
    a.run(Command::SelectItem(Some(ids[1])));
    a.run(Command::Mode(Mode::Polygon));
    frame(&mut a, &ctx, vec![Event::Paste(String::new())]);
    let mesh = |id| &a.editor.scene.item(id).unwrap().mesh;
    assert_eq!(mesh(ids[1]).faces.len(), 8, "{}", a.status);
    assert_eq!(mesh(ids[0]).faces.len(), 6);
    // Pasted where they were copied: 3 units left of the second cube.
    let left = mesh(ids[1])
        .vertices
        .iter()
        .map(|v| v.x)
        .fold(f64::MAX, f64::min);
    assert!(left < -2., "{left}");
}

#[test]
fn paste_tool_adds_a_copy_where_the_viewport_is_clicked() {
    let (mut a, ctx, _) = app(&[DVec3::ZERO]);
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    a.copy_selection();
    press_button(&mut a, &ctx, "Paste Tool");
    assert!(matches!(
        a.utility,
        Some(create_utility::Utility::PasteTool(_))
    ));
    let r = a.viewport_rect;
    let p = r.center() + vec2(-120., 60.);
    let at = a
        .camera
        .plane_point(p, r, a.actual_plane(), a.editor.scene.workplane.center)
        .unwrap();
    click(&mut a, &ctx, p);
    let mesh = &a.editor.scene.active().unwrap().mesh;
    assert_eq!(mesh.faces.len(), 7, "{}", a.status);
    let corners: Vec<DVec3> = mesh.faces[6]
        .vertices
        .iter()
        .map(|&v| mesh.vertices[v as usize])
        .collect();
    let (lo, hi) = corners.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    assert!(((lo + hi) / 2. - at).length() < 1e-6, "{at} vs {lo} {hi}");
    // A second click adds another; Q puts the tool away (CV-03: Space
    // now opens Mini Properties).
    click(&mut a, &ctx, p + vec2(50., 0.));
    assert_eq!(a.editor.scene.active().unwrap().mesh.faces.len(), 8);
    frame(
        &mut a,
        &ctx,
        vec![Event::Key {
            key: Key::Q,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert!(a.utility.is_none());
}

#[test]
fn merge_and_unmerge_buttons() {
    let (mut a, ctx, ids) = app(&[DVec3::ZERO, DVec3::new(3., 0., 0.)]);
    a.run(Command::Mode(Mode::Item));
    a.run(Command::ToggleItemSelection(ids[1]));
    press_button(&mut a, &ctx, "Item Merge");
    assert_eq!(
        a.editor.scene.items.iter().filter(|i| i.is_mesh()).count(),
        1,
        "{}",
        a.status
    );
    assert_eq!(a.editor.scene.active().unwrap().mesh.faces.len(), 12);
    press_button(&mut a, &ctx, "Item Unmerge");
    assert_eq!(
        a.editor.scene.items.iter().filter(|i| i.is_mesh()).count(),
        2,
        "{}",
        a.status
    );
    assert_eq!(a.editor.scene.active().unwrap().id, ids[0]);
}

#[test]
fn ground_align_click_puts_the_selection_on_the_ground() {
    let (mut a, ctx, ids) = app(&[DVec3::new(0., 2., 0.)]);
    a.run(Command::Mode(Mode::Polygon));
    a.run(Command::Selection(operandi_core::SelectionOperation::All));
    press_button(&mut a, &ctx, "Ground Align");
    assert!(a.utility.is_some(), "{}", a.status);
    let center = a.viewport_rect.center();
    click(&mut a, &ctx, center);
    let item = a.editor.scene.item(ids[0]).unwrap();
    let low = item
        .mesh
        .vertices
        .iter()
        .map(|v| a.editor.scene.world_point(ids[0], *v).y)
        .fold(f64::MAX, f64::min);
    assert!(low.abs() < 1e-9, "lowest point at {low}: {}", a.status);
}

#[test]
fn align_refuses_items_mode() {
    let (mut a, ctx, _) = app(&[DVec3::ZERO]);
    a.run(Command::Mode(Mode::Item));
    press_button(&mut a, &ctx, "Quick Align");
    assert!(a.utility.is_none());
    assert!(a.status.contains("selection mode"), "{}", a.status);
}

#[test]
fn ruler_end_drags_and_reads_its_length() {
    let (mut a, ctx, _) = app(&[DVec3::new(5., 0., 5.)]);
    press_button(&mut a, &ctx, "Ruler");
    let Some(create_utility::Utility::Ruler(before)) = a.utility else {
        panic!("Ruler off: {}", a.status);
    };
    assert!(((before.end - before.start).length() - 0.2).abs() < 1e-9);
    let r = a.viewport_rect;
    let (end, _) = a.camera.project(before.end, r).unwrap();
    let to = end + vec2(80., 0.);
    frame(&mut a, &ctx, vec![Event::PointerMoved(end)]);
    frame(&mut a, &ctx, vec![pointer(end, true)]);
    frame(&mut a, &ctx, vec![Event::PointerMoved(to)]);
    frame(&mut a, &ctx, vec![pointer(to, false)]);
    let Some(create_utility::Utility::Ruler(after)) = a.utility else {
        panic!("Ruler dropped");
    };
    assert_eq!(after.start, before.start);
    assert!((after.end - before.end).length() > 1e-3, "end didn't move");
    // Pressing the button again puts it away.
    press_button(&mut a, &ctx, "Ruler");
    assert!(a.utility.is_none());
}

/// Forum report 2026-12-02: the Protractor's handles snap onto mesh
/// points, as the Ruler's ends do (RUL-02).
#[test]
fn protractor_handles_snap_to_mesh_points() {
    let (mut a, ctx, _) = app(&[DVec3::new(1.5, 0., 1.5)]);
    press_button(&mut a, &ctx, "Protractor");
    let Some(create_utility::Utility::Protractor(before)) = a.utility else {
        panic!("Protractor off: {}", a.status);
    };
    let r = a.viewport_rect;
    let eye = a.camera.basis().0;
    // The cube corner nearest the eye: always in sight.
    let corner = (0..8)
        .map(|i| {
            let s = |bit: usize| if i & bit == 0 { -0.5 } else { 0.5 };
            DVec3::new(1.5 + s(1), s(2), 1.5 + s(4))
        })
        .min_by(|p, q| p.distance(eye).total_cmp(&q.distance(eye)))
        .unwrap();
    let drag = |a: &mut Operandi, from: DVec3, to: DVec3| {
        let (from, _) = a.camera.project(from, r).unwrap();
        // A few pixels off the point: the snap pulls it on.
        let (to, _) = a.camera.project(to, r).unwrap();
        let to = to + vec2(3., -2.);
        frame(a, &ctx, vec![Event::PointerMoved(from)]);
        frame(a, &ctx, vec![pointer(from, true)]);
        frame(a, &ctx, vec![Event::PointerMoved(to)]);
        frame(a, &ctx, vec![pointer(to, false)]);
    };
    drag(&mut a, before.end, corner);
    let Some(create_utility::Utility::Protractor(arm)) = a.utility else {
        panic!("Protractor dropped");
    };
    assert!((arm.end - corner).length() < 1e-9, "arm end {}", arm.end);
    assert_eq!(arm.center, before.center);
    // The centre snaps too, and the arms move with it.
    let target = corner - DVec3::Y;
    let target = if (target - eye).length() < (corner - eye).length() {
        target
    } else {
        // The far corner may be hidden; use the corner beside it on the
        // near face instead.
        corner - DVec3::new(corner.x - 1.5, 0., 0.) * 2.
    };
    drag(&mut a, arm.center, target);
    let Some(create_utility::Utility::Protractor(moved)) = a.utility else {
        panic!("Protractor dropped");
    };
    assert!(
        (moved.center - target).length() < 1e-9,
        "centre {}",
        moved.center
    );
    assert!(((moved.end - moved.center) - (arm.end - arm.center)).length() < 1e-9);
}

/// An Alt+drag orbit of `by` from the viewport's middle, through real
/// pointer events (the Alt key held in the frame's modifiers).
fn alt_orbit(a: &mut Operandi, ctx: &Context, by: Vec2) {
    let from = a.viewport_rect.center() + vec2(-150., 120.);
    let to = from + by;
    let alt_frame = |a: &mut Operandi, events: Vec<Event>| {
        ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::MIN);
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 2000.))),
                focused: true,
                modifiers: Modifiers::ALT,
                events,
                ..Default::default()
            },
            |ctx| {
                a.begin_input(ctx);
                a.compose(ctx);
                a.keep_utility_exclusive();
                a.keyboard(ctx);
            },
        );
    };
    let button = |p: Pos2, pressed: bool| Event::PointerButton {
        pos: p,
        pressed,
        modifiers: Modifiers::ALT,
        button: PointerButton::Primary,
    };
    alt_frame(a, vec![Event::PointerMoved(from)]);
    alt_frame(a, vec![button(from, true)]);
    alt_frame(a, vec![Event::PointerMoved(from + by / 2.)]);
    alt_frame(a, vec![Event::PointerMoved(to)]);
    alt_frame(a, vec![button(to, false)]);
    frame(a, ctx, vec![]);
}

/// Forum report 2026-12-02 (FK-5): Orbit Selected keeps turning about the
/// selection's centre while the Ruler is on.
#[test]
fn orbit_selected_works_with_the_ruler_on() {
    for ruler in [false, true] {
        let (mut a, ctx, ids) = app(&[DVec3::new(1.5, 0., 1.5)]);
        a.run(Command::Mode(Mode::Item));
        a.run(Command::SelectItem(Some(ids[0])));
        a.display.settings.drawing.orbit_selected = true;
        if ruler {
            press_button(&mut a, &ctx, "Ruler");
            assert!(
                matches!(a.utility, Some(create_utility::Utility::Ruler(_))),
                "Ruler off: {}",
                a.status
            );
        }
        let centre = crate::orbit_selected::selection_centre(&a.editor.scene).unwrap();
        let r = a.viewport_rect;
        let before = a.camera.project(centre, r).unwrap().0;
        let yaw = a.camera.yaw;
        alt_orbit(&mut a, &ctx, vec2(80., 30.));
        assert!(
            (a.camera.yaw - yaw).abs() > 1e-3,
            "ruler {ruler}: the view didn't orbit"
        );
        let after = a.camera.project(centre, r).unwrap().0;
        assert!(
            before.distance(after) < 0.5,
            "ruler {ruler}: selection moved on screen {before:?} -> {after:?}"
        );
    }
}

#[test]
fn utility_groups_start_open_and_fold_on_click() {
    // Every Create group starts open (Jason, 2026-11-05).
    let mut a = Operandi::empty();
    a.category = toolbox::Category::Create;
    let ctx = Context::default();
    theme::install(&ctx);
    frame(&mut a, &ctx, vec![]);
    assert!(a.form_rects.contains_key("menu:Measure"));
    press_button(&mut a, &ctx, "Edit and Measure");
    frame(&mut a, &ctx, vec![]);
    assert!(!a.form_rects.contains_key("menu:Measure"));
}

#[test]
fn edit_and_measure_are_two_rows_of_words() {
    // Jason, 2026-12-31: words in Open; Measure and Snaps and Precision
    // share the second row.
    let mut a = Operandi::empty();
    a.category = toolbox::Category::Create;
    let ctx = Context::default();
    theme::install(&ctx);
    frame(&mut a, &ctx, vec![]);
    let row = |keys: &[&str]| -> Vec<Rect> { keys.iter().map(|k| a.form_rects[*k]).collect() };
    let edit = row(&["Cut Selection", "Copy Selection", "Paste Selection"]);
    let measure = row(&["menu:Measure", "Snaps and Precision"]);
    for cells in [&edit, &measure] {
        for pair in cells.windows(2) {
            assert_eq!(pair[0].top(), pair[1].top());
            assert_eq!(pair[0].height(), pair[1].height());
            assert!(pair[0].right() <= pair[1].left());
        }
    }
    assert!(edit[0].bottom() <= measure[0].top());
    assert!(
        edit[0].height() < toolbox::cell_height(),
        "words, not icons"
    );
}

#[test]
fn a_modeling_tool_turns_a_utility_off() {
    let (mut a, ctx, _) = app(&[DVec3::ZERO]);
    press_button(&mut a, &ctx, "Protractor");
    assert!(a.utility.is_some());
    a.run(Command::Activate(Tool::Move));
    frame(&mut a, &ctx, vec![]);
    assert!(a.utility.is_none());
}

#[test]
fn shift_r_turns_quick_align_on() {
    let (mut a, ctx, _) = app(&[DVec3::ZERO]);
    a.run(Command::Mode(Mode::Polygon));
    let p = a.viewport_rect.center();
    frame(&mut a, &ctx, vec![Event::PointerMoved(p)]);
    frame(
        &mut a,
        &ctx,
        vec![Event::Key {
            key: Key::R,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        }],
    );
    assert!(
        matches!(a.utility, Some(create_utility::Utility::QuickAlign(_))),
        "{}",
        a.status
    );
}

#[test]
fn ground_align_right_click_turns_the_selected_face_down() {
    let (mut a, ctx, ids) = app(&[DVec3::new(0., 2., 0.)]);
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    let normal_before = a.editor.scene.active().unwrap().mesh.normal(0);
    assert!(
        normal_before.y > -0.999,
        "pick a face that isn't already down"
    );
    press_button(&mut a, &ctx, "Ground Align");
    let p = a.viewport_rect.center();
    let right = |pressed| Event::PointerButton {
        pos: p,
        pressed,
        modifiers: Modifiers::NONE,
        button: PointerButton::Secondary,
    };
    frame(&mut a, &ctx, vec![Event::PointerMoved(p)]);
    frame(&mut a, &ctx, vec![right(true), right(false)]);
    frame(&mut a, &ctx, vec![]);
    let item = a.editor.scene.item(ids[0]).unwrap();
    let n = item.mesh.normal(0);
    assert!(n.y < -0.999, "normal {n}: {}", a.status);
}
