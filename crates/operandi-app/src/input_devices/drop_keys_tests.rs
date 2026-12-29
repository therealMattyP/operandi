//! Q drops any tool and Esc drops the selection (drop_keys.rs; Jason,
//! 2026-11-21, from the Model the Mug tutorial). The behaviour is shared,
//! so these run it across many tools and every selection mode.
use crate::tests::{draw, key, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1440., 1500.);

fn frame(a: &mut Operandi, ctx: &Context, events: Vec<Event>) {
    draw(a, ctx, SIZE, events);
}

fn context() -> Context {
    let ctx = Context::default();
    theme::install(&ctx);
    ctx
}

fn release(k: Key) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// A key press as the keyboard sends it: the key, the letter it types (if
/// any), then the release in the next frame (or the next press reads as a
/// repeat).
fn tap(a: &mut Operandi, ctx: &Context, k: Key) {
    let mut events = vec![key(k)];
    if k.name().len() == 1 {
        events.push(Event::Text(k.name().to_lowercase()));
    }
    frame(a, ctx, events);
    frame(a, ctx, vec![release(k)]);
    frame(a, ctx, vec![]);
}

fn move_to(a: &mut Operandi, ctx: &Context, at: Pos2) {
    frame(a, ctx, vec![Event::PointerMoved(at)]);
}

fn over_view(a: &Operandi) -> Pos2 {
    a.viewport_rect.center() + vec2(137., 93.)
}

fn click_at(a: &mut Operandi, ctx: &Context, at: Pos2) {
    move_to(a, ctx, at);
    frame(a, ctx, vec![pointer(at, true, Modifiers::NONE)]);
    frame(a, ctx, vec![pointer(at, false, Modifiers::NONE)]);
}

/// Click a Tool Properties field and replace its text, without confirming.
fn type_text(a: &mut Operandi, ctx: &Context, field: &str, new: &str) {
    frame(a, ctx, vec![]);
    let at = *a
        .field_rects
        .get(field)
        .unwrap_or_else(|| panic!("{field} drawn: {:?}", a.field_rects.keys()));
    click_at(a, ctx, pos2(at.left() + 12., at.center().y));
    let old = a.fields.get(field).cloned().unwrap_or_default();
    let mut events = vec![key(Key::End)];
    events.extend((0..old.chars().count()).map(|_| key(Key::Backspace)));
    events.push(Event::Text(new.into()));
    frame(a, ctx, events);
}

/// The box scene with polygon 0 selected, in `mode`.
fn selected_box(mode: Mode) -> Operandi {
    let mut a = crate::tests::box_app();
    a.run(Command::Mode(mode));
    let face = a.editor.scene.active().unwrap().mesh.faces[0]
        .vertices
        .clone();
    let s = &mut a.editor.scene.selection;
    s.faces = vec![0].into();
    s.vertices = face.clone().into();
    s.edges = vec![(face[0].min(face[1]), face[0].max(face[1]))].into();
    a
}

fn tool_on(a: &Operandi) -> bool {
    a.editor.session.has_active_task() || a.utility.is_some() || a.draw.is_some()
}

/// The tools a modelling session goes through, by their buttons' names.
const TOOLS: &[&str] = &[
    "Cube",
    "Sphere",
    "Cylinder",
    "Cone",
    "Torus",
    "Capsule",
    "Bevel",
    "Inset",
    "Extrude",
    "Thicken",
    "Smooth Shift",
    "Loop Slice",
    "Edge Bevel",
    "Move",
    "Rotate",
    "Bend",
];

/// Opens `name` on the box with a selection fit for it, or `None` when it
/// doesn't open there.
fn open_tool(name: &str, mode: Mode) -> Option<(Operandi, Context)> {
    let ctx = context();
    let mut a = selected_box(mode);
    frame(&mut a, &ctx, vec![]);
    a.execute(name);
    frame(&mut a, &ctx, vec![]);
    tool_on(&a).then_some((a, ctx))
}

/// SC-078 / UIC-24: Q drops every tool, with the pointer over a view or a
/// panel.
#[test]
fn q_drops_every_tool_wherever_the_pointer_is() {
    let mut opened = 0;
    for &name in TOOLS {
        for mode in [Mode::Polygon, Mode::Edge] {
            for over_panel in [false, true] {
                let Some((mut a, ctx)) = open_tool(name, mode) else {
                    continue;
                };
                opened += 1;
                let at = if over_panel {
                    a.field_rects
                        .values()
                        .next()
                        .map(|r| r.center() + vec2(0., 400.))
                        .unwrap_or(pos2(5., 5.))
                } else {
                    over_view(&a)
                };
                move_to(&mut a, &ctx, at);
                tap(&mut a, &ctx, Key::Q);
                assert!(
                    !tool_on(&a),
                    "Q drops {name} in {mode:?} (panel {over_panel}): {}",
                    a.status
                );
            }
        }
    }
    assert!(opened > 20, "only {opened} tool sessions opened");
}

/// The Mug tutorial bug: a number typed into Tool Properties and not yet
/// confirmed held the keyboard, so Q typed into the field and the tool
/// stayed. Q now confirms the typing and drops the tool, with the pointer
/// on the panel or the view.
#[test]
fn q_in_a_number_field_confirms_the_typing_and_drops_the_tool() {
    for over_view_after in [false, true] {
        let ctx = context();
        let mut a = selected_box(Mode::Polygon);
        a.activate(Tool::Move);
        frame(&mut a, &ctx, vec![]);
        let field = a
            .field_rects
            .keys()
            .find(|k| k.ends_with('0') && !k.ends_with("-link"))
            .cloned()
            .expect("a Move X field");
        let before = a.editor.scene.active().unwrap().mesh.points()[0];
        type_text(&mut a, &ctx, &field, "0.5");
        assert!(
            ctx.memory(|m| m.focused()).is_some(),
            "the field has the keys"
        );
        if over_view_after {
            // Typed text keeps the field even with the pointer on a view.
            let at = over_view(&a);
            move_to(&mut a, &ctx, at);
        }
        tap(&mut a, &ctx, Key::Q);
        assert!(!tool_on(&a), "Q dropped Move: {}", a.status);
        assert!(
            !a.fields.values().any(|t| t.contains('q')),
            "{:?}",
            a.fields
        );
        let after = a.editor.scene.active().unwrap().mesh.points()[0];
        assert!(
            (after.x - before.x - 0.5).abs() < 1e-6,
            "the typed 0.5 was applied: {before:?} -> {after:?}"
        );
        // One undo takes the move back: the drop kept it as one step.
        a.run(Command::Undo);
        let undone = a.editor.scene.active().unwrap().mesh.points()[0];
        assert!((undone - before).length() < 1e-9, "{undone:?}");
    }
}

/// A value the field refuses keeps the field, its error and the tool.
#[test]
fn q_after_a_refused_value_keeps_the_field_and_the_tool() {
    let ctx = context();
    let mut a = selected_box(Mode::Polygon);
    a.activate(Tool::Move);
    frame(&mut a, &ctx, vec![]);
    let field = a
        .field_rects
        .keys()
        .find(|k| k.ends_with('0') && !k.ends_with("-link"))
        .cloned()
        .unwrap();
    type_text(&mut a, &ctx, &field, "1/0");
    tap(&mut a, &ctx, Key::Q);
    assert!(tool_on(&a), "the tool stays");
    assert!(!a.field_errors.is_empty(), "the field says why");
    assert_eq!(a.fields[&field], "1/0", "no q typed into it");
}

/// UIC-24 / UIC-66: Esc over a view drops every tool like Q, keeping its
/// edit (Create's scratch points are the one tool Esc cancels).
#[test]
fn escape_over_a_view_drops_every_tool() {
    let mut opened = 0;
    for &name in TOOLS {
        for mode in [Mode::Polygon, Mode::Edge] {
            let Some((mut a, ctx)) = open_tool(name, mode) else {
                continue;
            };
            opened += 1;
            let selection = a.editor.scene.selection.clone();
            let at = over_view(&a);
            move_to(&mut a, &ctx, at);
            tap(&mut a, &ctx, Key::Escape);
            assert!(!tool_on(&a), "Esc drops {name} in {mode:?}: {}", a.status);
            // One step per press: the selection is still there.
            assert_eq!(
                a.editor.scene.selection.faces, selection.faces,
                "{name}: Esc dropped the tool, not the selection"
            );
        }
    }
    assert!(opened > 10, "only {opened} tool sessions opened");
}

/// SC-080: with no tool on, Esc over a view drops the selection of the
/// selection mode, as one undo step.
#[test]
fn escape_with_no_tool_drops_the_selection_in_every_mode() {
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon, Mode::Item] {
        let ctx = context();
        let mut a = selected_box(mode);
        frame(&mut a, &ctx, vec![]);
        let before = a.editor.scene.selection.clone();
        let has = |a: &Operandi| match mode {
            Mode::Vertex => a.editor.scene.selection.component_count() > 0,
            Mode::Edge => a.editor.scene.selection.component_count() > 0,
            Mode::Polygon => !a.editor.scene.selection.faces.is_empty(),
            Mode::Item | Mode::Center | Mode::Pivot => a.editor.scene.selection.item.is_some(),
        };
        assert!(has(&a), "{mode:?} starts with a selection");
        let at = over_view(&a);
        move_to(&mut a, &ctx, at);
        tap(&mut a, &ctx, Key::Escape);
        assert!(!has(&a), "Esc dropped the {mode:?} selection: {}", a.status);
        a.run(Command::Undo);
        assert_eq!(
            a.editor.scene.selection, before,
            "{mode:?}: undo brings it back"
        );
    }
}

/// Over a panel that isn't one of ESC-07's, Esc keeps the selection.
#[test]
fn escape_over_another_panel_keeps_the_selection() {
    let ctx = context();
    let mut a = selected_box(Mode::Polygon);
    frame(&mut a, &ctx, vec![]);
    let outside = a.viewport_rect.left_top() - vec2(20., -40.);
    assert!(!a.viewport_rect.contains(outside));
    move_to(&mut a, &ctx, outside);
    tap(&mut a, &ctx, Key::Escape);
    assert!(!a.editor.scene.selection.faces.is_empty());
}

/// UIC-51: Esc in a field cancels its edit first; the tool and the
/// selection stay for the next press.
#[test]
fn escape_in_a_field_cancels_the_edit_only() {
    let ctx = context();
    let mut a = selected_box(Mode::Polygon);
    a.activate(Tool::Move);
    frame(&mut a, &ctx, vec![]);
    let field = a
        .field_rects
        .keys()
        .find(|k| k.ends_with('0') && !k.ends_with("-link"))
        .cloned()
        .unwrap();
    let confirmed = a.fields[&field].clone();
    type_text(&mut a, &ctx, &field, "0.5");
    let at = over_view(&a);
    move_to(&mut a, &ctx, at);
    tap(&mut a, &ctx, Key::Escape);
    assert!(tool_on(&a), "the tool stays: {}", a.status);
    assert_eq!(a.fields[&field], confirmed, "the typing is cancelled");
    assert!(tool_on(&a), "the tool stays");
    assert!(!a.editor.scene.selection.faces.is_empty());
    // The next Esc drops the tool, the one after that the selection.
    tap(&mut a, &ctx, Key::Escape);
    assert!(!tool_on(&a), "{}", a.status);
    assert!(!a.editor.scene.selection.faces.is_empty());
    tap(&mut a, &ctx, Key::Escape);
    assert!(a.editor.scene.selection.faces.is_empty(), "{}", a.status);
}

/// Drop Selection is an input-map action: it can be moved off Esc, and
/// the command runs from a line too.
#[test]
fn drop_selection_is_rebindable_and_a_command() {
    let ctx = context();
    let mut a = selected_box(Mode::Polygon);
    a.bindings.insert("Drop Selection".into(), "Shift+K".into());
    frame(&mut a, &ctx, vec![]);
    let at = over_view(&a);
    move_to(&mut a, &ctx, at);
    tap(&mut a, &ctx, Key::Escape);
    assert!(
        !a.editor.scene.selection.faces.is_empty(),
        "Esc no longer drops it"
    );
    a.execute("select.drop");
    assert!(a.editor.scene.selection.faces.is_empty(), "{}", a.status);
}

/// The hint names what works: Q and Esc, not Space (Space opens Mini
/// Properties, UIC-66).
#[test]
fn the_exit_hint_names_q_and_escape() {
    let ctx = context();
    let mut a = selected_box(Mode::Polygon);
    a.activate(Tool::Bevel);
    frame(&mut a, &ctx, vec![]);
    let hint = a.tool_exit_hint().unwrap();
    assert!(hint.starts_with("Q / Escape: drop tool"), "{hint}");
}

/// Two meshes and two Shader Tree materials selected, in `mode`, with the
/// pointer over the view; `components` also selects all of that mode's.
fn items_and_materials(mode: Mode, components: bool) -> (Operandi, Context) {
    let ctx = context();
    let mut a = crate::tests::box_app();
    let first = a.editor.scene.active().unwrap().id;
    a.run(Command::NewMesh);
    let second = a.editor.scene.active().unwrap().id;
    a.run(Command::SelectItems(vec![first, second]));
    a.run(Command::Mode(mode));
    if components {
        a.run(Command::Selection(SelectionOperation::All));
        assert!(a.editor.scene.selection.component_count() > 0);
    }
    let tree = &mut a.editor.scene.shader_tree;
    let material = operandi_core::Material::default();
    tree.ensure_material("Glass", &material).unwrap();
    tree.ensure_material("Steel", &material).unwrap();
    a.shading.selected = ["Glass", "Steel"]
        .map(|name| tree.material_for_tag(name).unwrap())
        .to_vec();
    frame(&mut a, &ctx, vec![]);
    let at = over_view(&a);
    move_to(&mut a, &ctx, at);
    (a, ctx)
}

/// ESC-01: the first Esc drops the mode's components on every mesh and
/// keeps the items; the second drops every item and material row at once.
#[test]
fn the_second_escape_drops_every_item_and_material() {
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon] {
        let (mut a, ctx) = items_and_materials(mode, true);
        tap(&mut a, &ctx, Key::Escape);
        assert_eq!(a.editor.scene.selection.component_count(), 0, "{mode:?}");
        assert_eq!(a.editor.scene.selected_items().len(), 2, "{mode:?}");
        assert_eq!(a.shading.selected.len(), 2, "{mode:?}");
        tap(&mut a, &ctx, Key::Escape);
        assert!(a.editor.scene.selected_items().is_empty(), "{mode:?}");
        assert!(a.shading.selected.is_empty(), "{mode:?}");
        assert_eq!(a.editor.scene.selection.mode, mode, "the mode stays");
        assert!(
            a.editor.scene.remembered_mesh().is_some(),
            "{mode:?}: a mesh stays active (VP-04)"
        );
    }
}

/// ESC-07, ESC-09: Esc works the same over the Items list, the Shader Tree
/// and Properties, also right after a click there, with no dead press.
#[test]
fn escape_works_over_the_lists_and_properties() {
    for panel in 0..3 {
        let (mut a, ctx) = items_and_materials(Mode::Polygon, true);
        if panel == 1 {
            a.upper_frame.show_page(1);
            frame(&mut a, &ctx, vec![]);
        }
        let rects = crate::input_devices::key_dispatch::escape_panel_rects(&ctx);
        let rect = *rects[panel]
            .first()
            .unwrap_or_else(|| panic!("panel {panel} is drawn: {rects:?}"));
        // Low in the panel: empty space, which gives a list the keyboard.
        click_at(&mut a, &ctx, rect.center_bottom() - vec2(0., 12.));
        let items = a.editor.scene.selected_items();
        a.execute("action center local");
        assert_ne!(a.editor.action_context, ActionContext::default());
        tap(&mut a, &ctx, Key::Escape);
        assert_eq!(a.editor.action_context, ActionContext::default(), "{panel}");
        assert!(a.editor.scene.selection.component_count() > 0, "{panel}");
        tap(&mut a, &ctx, Key::Escape);
        assert_eq!(a.editor.scene.selection.component_count(), 0, "{panel}");
        assert_eq!(a.editor.scene.selected_items(), items, "{panel}");
        tap(&mut a, &ctx, Key::Escape);
        assert!(a.editor.scene.selected_items().is_empty(), "{panel}");
        assert!(a.shading.selected_rows().is_empty(), "{panel}");
    }
}

/// ESC-10: one undo step per press: the first undo brings back every item
/// and row, the second the polygons; redo drops them again. The mode stays.
#[test]
fn undo_brings_items_and_rows_back_together() {
    let (mut a, ctx) = items_and_materials(Mode::Polygon, true);
    let start = a.editor.scene.selection.clone();
    let rows = a.shading.selected_rows();
    tap(&mut a, &ctx, Key::Escape);
    let items_only = a.editor.scene.selection.clone();
    tap(&mut a, &ctx, Key::Escape);
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.selection, items_only);
    assert_eq!(a.shading.selected_rows(), rows);
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.selection, start);
    a.run(Command::Redo);
    assert_eq!(a.shading.selected_rows(), rows, "only the polygons went");
    a.run(Command::Redo);
    assert!(a.editor.scene.selected_items().is_empty());
    assert!(a.shading.selected_rows().is_empty());
    assert_eq!(a.editor.scene.selection.mode, Mode::Polygon);
}

/// ESC-01: the Render row goes too, and Undo brings it back though no item
/// was selected. Rows picked later aren't touched by undoing other steps.
#[test]
fn escape_drops_the_render_row_as_an_undo_step() {
    let (mut a, ctx) = items_and_materials(Mode::Item, false);
    let layers = a.shading.selected.clone();
    a.run(Command::SelectItem(None));
    a.select_render_item();
    tap(&mut a, &ctx, Key::Escape);
    assert!(!a.render_item_selected());
    a.shading.selected = layers.clone();
    a.run(Command::Mode(Mode::Polygon));
    a.run(Command::Undo);
    assert_eq!(a.shading.selected, layers, "undoing the mode keeps them");
    a.run(Command::Undo);
    assert!(a.render_item_selected());
}

/// ESC-02: an empty layer costs no press, and with everything clear Esc
/// does nothing.
#[test]
fn escape_skips_an_empty_component_selection() {
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon, Mode::Item] {
        let (mut a, ctx) = items_and_materials(mode, false);
        tap(&mut a, &ctx, Key::Escape);
        assert!(a.editor.scene.selected_items().is_empty(), "{mode:?}");
        assert!(a.shading.selected.is_empty(), "{mode:?}");
        let scene = a.editor.scene.clone();
        tap(&mut a, &ctx, Key::Escape);
        assert!(a.editor.scene == scene, "{mode:?}: nothing left to drop");
    }
}
