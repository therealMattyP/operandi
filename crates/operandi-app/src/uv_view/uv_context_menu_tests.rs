use super::*;
use crate::tests::{PLATFORM_CMD, draw, draw_held, key, pointer};
use operandi_core::{Face, Mesh, command_registry, persistence};

const SIZE: Vec2 = vec2(1440., 900.);
const SEAM_UVS: [[(f64, f64); 4]; 2] = [
    [(0., 0.), (0.4, 0.), (0.4, 0.4), (0., 0.4)],
    [(0.5, 0.), (0.9, 0.), (0.9, 0.4), (0.5, 0.4)],
];

fn seam_app() -> Operandi {
    let mut app = Operandi::empty();
    app.run(Command::NewMesh);
    // Spec seam fixture: a two-quad strip, split at edge 1–4 in UV space.
    let mut mesh = Mesh {
        vertices: [0., 1.]
            .into_iter()
            .flat_map(|z| [0., 1., 2.].map(|x| DVec3::new(x, 0., z)))
            .collect(),
        faces: [[0, 1, 4, 3], [1, 2, 5, 4]]
            .map(|vertices| Face {
                vertices: vertices.to_vec(),
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            })
            .to_vec()
            .into(),
        ..Default::default()
    };
    mesh.uv_maps.insert(
        "Texture".into(),
        SEAM_UVS
            .iter()
            .map(|quad| quad.iter().map(|&(u, v)| Some(DVec2::new(u, v))).collect())
            .collect(),
    );
    mesh.attributes.current_uv_map = Some("Texture".into());
    app.editor.scene.active_mut().unwrap().mesh = mesh.into();
    app.run(Command::Mode(Mode::Polygon));
    app.editor.scene.selection.faces = vec![1].into();
    app.editor.history.undo.clear();
    app
}

fn uv_rows(scene: &operandi_core::Scene) -> Vec<Vec<Option<DVec2>>> {
    scene.active().unwrap().mesh.uv_maps["Texture"].clone()
}

fn warm(app: &mut Operandi) -> Context {
    let ctx = Context::default();
    for _ in 0..3 {
        draw(app, &ctx, SIZE, vec![]);
    }
    ctx
}

fn right(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Secondary,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn uv_context_menu_distinguishes_click_from_lasso() {
    let mut app = seam_app();
    app.toggle_uv_view();
    app.lasso_style = lasso::Style::Rectangle;
    let ctx = warm(&mut app);
    let view = &app.uv_views[&app.active_view];
    let start = view.to_screen(view.rect, DVec2::new(-0.04, -0.04));
    let end = view.to_screen(view.rect, DVec2::new(0.44, 0.44));
    let near = start + vec2(1., 0.);

    draw(
        &mut app,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(start), right(start, true)],
    );
    draw(
        &mut app,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(near), right(near, false)],
    );
    assert!(Popup::is_any_open(&ctx));
    assert_eq!(&*app.editor.scene.selection.faces, &[1]);

    draw(&mut app, &ctx, SIZE, vec![key(Key::Escape)]);
    assert!(!Popup::is_any_open(&ctx));
    draw(
        &mut app,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(start), right(start, true)],
    );
    draw(&mut app, &ctx, SIZE, vec![Event::PointerMoved(end)]);
    draw(&mut app, &ctx, SIZE, vec![right(end, false)]);
    assert!(!Popup::is_any_open(&ctx));
    assert_eq!(&*app.editor.scene.selection.faces, &[0]);

    app.run(Command::Mode(Mode::Item));
    draw(&mut app, &ctx, SIZE, vec![right(end, true)]);
    draw(&mut app, &ctx, SIZE, vec![right(end, false)]);
    assert!(!Popup::is_any_open(&ctx));
}

#[test]
fn uv_context_menu_runs_the_clicked_command() {
    for tool in [
        None,
        Some(Tool::Move),
        Some(Tool::Rotate),
        Some(Tool::Tweak),
        Some(Tool::EdgeSlide),
    ] {
        uv_context_menu_runs_rotate(tool);
    }
}

/// UVT-340, UIC-307: the menu's edits also run with a UV tool on (they
/// were refused while any tool was active), and the tool stays on.
fn uv_context_menu_runs_rotate(tool: Option<Tool>) {
    let mut app = seam_app();
    if let Some(tool) = tool {
        app.run(Command::Activate(tool));
    }
    app.toggle_uv_view();
    let ctx = warm(&mut app);
    ctx.enable_accesskit();
    let viewport = app.uv_views[&app.active_view].rect;
    let at = viewport.center();
    draw(
        &mut app,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(at), right(at, true)],
    );
    draw(&mut app, &ctx, SIZE, vec![right(at, false)]);
    assert!(Popup::is_any_open(&ctx));
    let output = draw(&mut app, &ctx, SIZE, vec![]);
    let nodes = output.platform_output.accesskit_update.unwrap().nodes;
    let button = nodes
        .iter()
        .find_map(|(_, node)| {
            let bounds = node.bounds()?;
            let center = pos2(
                ((bounds.x0 + bounds.x1) * 0.5) as f32,
                ((bounds.y0 + bounds.y1) * 0.5) as f32,
            );
            (node.role() == egui::accesskit::Role::Button
                && node.label().map(str::trim) == Some("Rotate")
                && viewport.contains(center))
            .then_some(center)
        })
        .unwrap_or_else(|| {
            let labels: Vec<_> = nodes
                .iter()
                .filter_map(|(_, node)| {
                    let label = node.label()?.trim();
                    matches!(label, "Flip" | "Rotate" | "Mirror" | "Paste").then_some((
                        label,
                        node.role(),
                        node.bounds(),
                    ))
                })
                .collect();
            panic!(
                "Rotate menu entry, popup open {}, viewport {viewport:?}, labels {labels:?}",
                Popup::is_any_open(&ctx)
            );
        });
    let before = uv_rows(&app.editor.scene);
    draw(
        &mut app,
        &ctx,
        SIZE,
        vec![
            Event::PointerMoved(button),
            pointer(button, true, Modifiers::NONE),
        ],
    );
    draw(
        &mut app,
        &ctx,
        SIZE,
        vec![pointer(button, false, Modifiers::NONE)],
    );
    assert!(!Popup::is_any_open(&ctx));
    let after = uv_rows(&app.editor.scene);
    assert_eq!(after[0], before[0]);
    let mut rotated = before[1].clone();
    rotated.rotate_left(1);
    assert_eq!(after[1], rotated);
    let record = app.history.log.records.back().unwrap();
    assert_eq!(record.line, "operandi.uv.rotatePolygons");
    assert_eq!(record.source, operandi_core::Source::Menu);
    assert_eq!(
        app.editor.session.live.as_ref().map(|l| l.tool),
        tool,
        "{}",
        app.status
    );
    if tool.is_some() {
        // The first Undo closes the tool, as everywhere.
        app.run(Command::Undo);
    }
    app.run(Command::Undo);
    assert_eq!(uv_rows(&app.editor.scene), before);
}

#[test]
fn uv_context_forms_list_registered_commands_in_mode_order() {
    let mut app = seam_app();
    let modes = [
        (
            Mode::Vertex,
            &["Align Up", "Align Down", "Align Left", "Align Right"][..],
        ),
        (
            Mode::Edge,
            &[
                "Sew",
                "Move and Sew",
                "|",
                "Align Up",
                "Align Down",
                "Align Left",
                "Align Right",
            ][..],
        ),
        (
            Mode::Polygon,
            &[
                "Flip", "Rotate", "Mirror", "|", "Cut", "Copy", "Paste", "Delete",
            ][..],
        ),
    ];
    for (mode, expected) in modes {
        let form = app.forms.get(form_id(mode).unwrap()).unwrap();
        let labels: Vec<_> = form
            .controls
            .iter()
            .map(|control| {
                if control.divider.is_some() {
                    return "|";
                }
                let line = control.command.as_deref().expect("menu command");
                assert!(command_registry::find_line(line).is_some(), "{line}");
                assert!(app.line_state(line).is_some(), "{line}");
                control.label.as_str()
            })
            .collect();
        assert_eq!(labels, expected);
    }
    assert_eq!(form_id(Mode::Item), None);

    app.editor.scene.selection.faces.clear();
    let entries = app.uv_menu_entries(form_id(Mode::Polygon).unwrap());
    for entry in &entries {
        if let Entry::Item(item) = entry
            && requires_polygons(entry)
        {
            assert!(!item.enabled, "{}", item.title);
        }
    }
}

fn clipboard_key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        pressed: true,
        repeat: false,
        physical_key: Some(key),
        modifiers,
    }
}

#[test]
fn uv_clipboard_keys_follow_the_pointer_between_views() {
    let mut app = seam_app();
    let model = app.active_view;
    app.split_view();
    let uv = app.active_view;
    app.toggle_uv_view();
    app.activate_view(model);
    let ctx = warm(&mut app);
    let over_uv = app.uv_views[&uv].rect.center();
    let over_model = app.corner.areas[&model].center();

    draw(
        &mut app,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(over_uv), Event::Copy],
    );
    assert!(app.editor.uv_clipboard.is_some());
    assert!(app.editor.clipboard.is_none());
    assert_eq!(app.active_view, model);

    app.activate_view(uv);
    draw(
        &mut app,
        &ctx,
        SIZE,
        vec![
            Event::PointerMoved(over_model),
            clipboard_key(Key::C, PLATFORM_CMD),
        ],
    );
    assert!(app.editor.clipboard.is_some());

    app.editor.clipboard = None;
    app.toggle_uv_view();
    draw(
        &mut app,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(over_uv), Event::Copy],
    );
    assert!(app.editor.clipboard.is_some());
}

#[test]
fn uv_clipboard_keys_honor_remaps_and_require_selected_polygons() {
    let mut app = seam_app();
    app.toggle_uv_view();
    app.bindings
        .insert("Copy Selection".into(), "Shift+Cmd+C".into());
    let ctx = warm(&mut app);
    let over = app.uv_views[&app.active_view].rect.center();

    draw(
        &mut app,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(over), Event::Copy],
    );
    assert!(app.editor.uv_clipboard.is_none());
    assert!(app.editor.clipboard.is_none());
    draw_held(
        &mut app,
        &ctx,
        SIZE,
        vec![Event::Copy],
        PLATFORM_CMD | Modifiers::SHIFT,
    );
    assert!(app.editor.uv_clipboard.is_some());

    app.editor.scene.selection.faces.clear();
    let before = uv_rows(&app.editor.scene);
    draw(
        &mut app,
        &ctx,
        SIZE,
        vec![Event::Paste(String::new()), Event::Cut],
    );
    assert_eq!(uv_rows(&app.editor.scene), before);
    assert!(app.editor.history.undo.is_empty());
    assert!(app.editor.clipboard.is_none());
}

#[test]
fn uv_clipboard_round_trip_respects_selection_order_and_undo() {
    let mut app = seam_app();
    app.toggle_uv_view();
    let ctx = warm(&mut app);
    let over = app.uv_views[&app.active_view].rect.center();
    let original = uv_rows(&app.editor.scene);
    let vertices = app.editor.scene.active().unwrap().mesh.vertices.clone();
    app.editor.scene.selection.faces = vec![0, 1].into();
    draw(
        &mut app,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(over), Event::Copy],
    );
    assert_eq!(uv_rows(&app.editor.scene), original);
    assert!(app.editor.history.undo.is_empty());

    // Both representations of one clipboard press must cut only once.
    draw(
        &mut app,
        &ctx,
        SIZE,
        vec![Event::Cut, clipboard_key(Key::X, PLATFORM_CMD)],
    );
    assert!(
        uv_rows(&app.editor.scene)
            .iter()
            .flatten()
            .all(Option::is_none)
    );
    assert_eq!(app.editor.history.undo.len(), 1);
    app.editor.scene.selection.faces = vec![1, 0].into();
    draw(&mut app, &ctx, SIZE, vec![Event::Paste(String::new())]);
    let swapped = vec![original[1].clone(), original[0].clone()];
    assert_eq!(uv_rows(&app.editor.scene), swapped);
    assert_eq!(app.editor.history.undo.len(), 2);

    app.run(Command::Undo);
    assert!(
        uv_rows(&app.editor.scene)
            .iter()
            .flatten()
            .all(Option::is_none)
    );
    app.run(Command::Undo);
    assert_eq!(uv_rows(&app.editor.scene), original);
    app.run(Command::Redo);
    app.run(Command::Redo);
    assert_eq!(uv_rows(&app.editor.scene), swapped);
    let reopened = persistence::decode(&persistence::encode(&app.editor.scene).unwrap()).unwrap();
    assert_eq!(uv_rows(&reopened), swapped);
    assert_eq!(reopened.active().unwrap().mesh.vertices, vertices);
}

#[test]
fn maya_alt_middle_drag_pans_the_uv_view() {
    let mut app = seam_app();
    app.toggle_uv_view();
    let ctx = warm(&mut app);
    app.input_preferences.navigation = crate::preferences::NavigationPreset::Maya;
    let view = app.active_view;
    let start = app.uv_views[&view].rect.center();
    let center = app.uv_views[&view].center;
    let end = start + vec2(60., 20.);
    let mods = Modifiers {
        alt: true,
        ..Modifiers::NONE
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Middle,
        modifiers: mods,
    };
    draw_held(
        &mut app,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(start), button(start, true)],
        mods,
    );
    draw_held(&mut app, &ctx, SIZE, vec![Event::PointerMoved(end)], mods);
    assert!(matches!(app.uv_views[&view].drag, Some(Drag::Pan { last }) if last == end));
    draw_held(&mut app, &ctx, SIZE, vec![button(end, false)], mods);
    assert_ne!(app.uv_views[&view].center, center);
    assert!(app.uv_views[&view].drag.is_none());
}
