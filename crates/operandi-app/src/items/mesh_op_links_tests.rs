//! #3135: a Mesh Stack step's X/Y/Z rows have Tool Properties' link button
//! (UIC-56), and its Enter keys (UIC-57).
use super::mesh_stack_tests::TALL;
use crate::link_mode::LinkMode;
use crate::tests::{draw, draw_held, pointer};
use crate::*;
use operandi_core::mesh_stack_editor::OpRef;
use std::collections::BTreeMap;

const SIZE_GROUP: &str = "prim.cube.item sizeX";
const SEGMENTS_GROUP: &str = "prim.cube.item segmentsX";

/// An empty mesh with a Cube step of size 1, 2, 4 picked, so Properties
/// shows its form.
fn cube_step() -> (Operandi, Context, OpRef) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("prim.cube.item".into()));
    let item = &a.editor.scene.items[0];
    let op = OpRef {
        item: item.id,
        op: item.mesh_stack.as_ref().unwrap().ops[0].id,
    };
    set(
        &mut a,
        op,
        serde_json::json!({"sizeX": 1., "sizeY": 2., "sizeZ": 4.}),
    );
    let stack = panel_registry::PanelKind::MeshStack;
    let page = a.upper_frame.tabs.iter().position(|k| *k == stack);
    a.upper_frame.show_page(page.expect("the Mesh Stack tab"));
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, TALL, vec![]);
    }
    (a, ctx, op)
}

fn set(a: &mut Operandi, op: OpRef, values: serde_json::Value) {
    let values = values.as_object().unwrap().clone();
    a.run(Command::MeshOpSet { op, values });
}

/// The step's values `{stem}X`, `{stem}Y` and `{stem}Z`.
fn values(a: &Operandi, op: OpRef, stem: &str) -> [f64; 3] {
    let stack = a.editor.scene.item(op.item).unwrap().mesh_stack.as_ref();
    let values = stack.unwrap().ops[0].kind.values();
    ["X", "Y", "Z"].map(|axis| values[format!("{stem}{axis}")].as_f64().unwrap())
}

fn rects(a: &mut Operandi, ctx: &Context) -> BTreeMap<String, Rect> {
    draw(a, ctx, TALL, vec![]);
    crate::ui_inventory::take_rects();
    draw(a, ctx, TALL, vec![]);
    crate::ui_inventory::take_rects()
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    let none = Modifiers::NONE;
    draw(a, ctx, TALL, vec![Event::PointerMoved(at)]);
    draw(a, ctx, TALL, vec![pointer(at, true, none)]);
    draw(a, ctx, TALL, vec![pointer(at, false, none)]);
    draw(a, ctx, TALL, vec![]);
}

/// Types `text` into the field at `at` and presses Enter with `held`.
fn type_at(a: &mut Operandi, ctx: &Context, at: Pos2, text: &str, held: Modifiers) {
    let key = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    let cmd = Modifiers::COMMAND;
    click(a, ctx, at);
    draw_held(a, ctx, TALL, vec![key(Key::A, cmd)], cmd);
    draw(a, ctx, TALL, vec![Event::Text(text.into())]);
    draw_held(a, ctx, TALL, vec![key(Key::Enter, held)], held);
    draw(a, ctx, TALL, vec![]);
}

fn type_in(a: &mut Operandi, ctx: &Context, label: &str, text: &str, held: Modifiers) {
    let field = rects(a, ctx)[label];
    type_at(
        a,
        ctx,
        pos2(field.left() + 20., field.center().y),
        text,
        held,
    );
}

#[test]
fn the_button_links_a_steps_size() {
    let (mut a, ctx, op) = cube_step();
    // Off at first: only the typed row.
    type_in(&mut a, &ctx, "Size X", "3", Modifiers::NONE);
    assert_eq!(values(&a, op, "size"), [3., 2., 4.], "{}", a.status);
    let drawn = rects(&mut a, &ctx);
    let link = drawn["Size X link"];
    assert!(drawn["Size X"].contains_rect(link));
    assert!(!drawn.contains_key("Size Y link"), "first row only");
    for group in ["Position", "Segments", "Min", "Max"] {
        assert!(drawn.contains_key(&format!("{group} X link")), "{group}");
    }
    click(&mut a, &ctx, link.center());
    assert_eq!(a.step_links.picked(SIZE_GROUP), LinkMode::Copy);
    let steps = a.editor.history.undo.len();
    type_in(&mut a, &ctx, "Size Y", "5", Modifiers::NONE);
    assert_eq!(values(&a, op, "size"), [5.; 3], "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), steps + 1, "one undo step");
    a.run(Command::Undo);
    assert_eq!(values(&a, op, "size"), [3., 2., 4.]);
    // The other groups keep their own links.
    assert_eq!(a.step_links.picked(SEGMENTS_GROUP), LinkMode::Independent);
}

/// Enter on a value that is already right gives it to the others; text that
/// isn't a number changes nothing.
#[test]
fn enter_copies_an_unchanged_value() {
    let (mut a, ctx, op) = cube_step();
    a.step_links.pick(SIZE_GROUP, LinkMode::Copy);
    type_in(&mut a, &ctx, "Size Y", "two", Modifiers::NONE);
    assert_eq!(values(&a, op, "size"), [1., 2., 4.], "{}", a.status);
    type_in(&mut a, &ctx, "Size Y", "2", Modifiers::NONE);
    assert_eq!(values(&a, op, "size"), [2.; 3], "{}", a.status);
}

#[test]
fn linked_segments_stay_whole_and_in_range() {
    let (mut a, ctx, op) = cube_step();
    set(
        &mut a,
        op,
        serde_json::json!({"segmentsX": 4, "segmentsY": 2, "segmentsZ": 1}),
    );
    a.step_links.pick(SEGMENTS_GROUP, LinkMode::Proportional);
    type_in(&mut a, &ctx, "Segments X", "6", Modifiers::NONE);
    assert_eq!(values(&a, op, "segments"), [6., 3., 2.], "{}", a.status);
    type_in(&mut a, &ctx, "Segments X", "1", Modifiers::NONE);
    assert_eq!(values(&a, op, "segments"), [1., 1., 1.], "{}", a.status);
    // The proportion is still there on the way back.
    type_in(&mut a, &ctx, "Segments X", "8", Modifiers::NONE);
    assert_eq!(values(&a, op, "segments"), [8., 4., 2.], "{}", a.status);
}

#[test]
fn enter_keys_link_one_entry() {
    let (mut a, ctx, op) = cube_step();
    let cmd = Modifiers::COMMAND;
    type_in(&mut a, &ctx, "Size X", "2", cmd);
    assert_eq!(values(&a, op, "size"), [2., 4., 8.], "{}", a.status);
    type_in(&mut a, &ctx, "Size X", "3", Modifiers::ALT);
    assert_eq!(values(&a, op, "size"), [3., 5., 9.], "{}", a.status);
    type_in(&mut a, &ctx, "Size X", "7", cmd | Modifiers::ALT);
    assert_eq!(values(&a, op, "size"), [7.; 3], "{}", a.status);
    type_in(&mut a, &ctx, "Size X", "1", Modifiers::NONE);
    assert_eq!(values(&a, op, "size"), [1., 7., 7.], "{}", a.status);
}

#[test]
fn a_linked_drag_scales_together_in_one_undo_step() {
    let (mut a, ctx, op) = cube_step();
    a.step_links.pick(SIZE_GROUP, LinkMode::Proportional);
    let field = rects(&mut a, &ctx)["Size X"];
    let from = pos2(field.left() + 20., field.center().y);
    let steps = a.editor.history.undo.len();
    let none = Modifiers::NONE;
    draw(&mut a, &ctx, TALL, vec![Event::PointerMoved(from)]);
    draw(&mut a, &ctx, TALL, vec![pointer(from, true, none)]);
    let mut at = from;
    for _ in 0..12 {
        at.x += 6.;
        draw(&mut a, &ctx, TALL, vec![Event::PointerMoved(at)]);
    }
    draw(&mut a, &ctx, TALL, vec![pointer(at, false, none)]);
    draw(&mut a, &ctx, TALL, vec![]);
    let [x, y, z] = values(&a, op, "size");
    assert!(x > 1.01, "the drag raised Size X: {x} {}", a.status);
    assert!((y - 2. * x).abs() < 1e-9 && (z - 4. * x).abs() < 1e-9);
    assert_eq!(a.editor.history.undo.len(), steps + 1, "one undo step");
    a.run(Command::Undo);
    assert_eq!(values(&a, op, "size"), [1., 2., 4.]);
}

#[test]
fn a_steps_falloff_size_links() {
    let (mut a, ctx, op) = cube_step();
    a.run_command_line("meshop.falloffAdd type:radial");
    let stack = a.editor.scene.item(op.item).unwrap().mesh_stack.clone();
    let falloff = stack.unwrap().ops[0].falloffs[0].falloff;
    a.pick_op_falloff(op, falloff);
    let vectors = |a: &Operandi| {
        let item = a.editor.scene.item(falloff).unwrap();
        let mut first = item.falloff.as_ref().unwrap().layers.first;
        crate::mesh_stack_falloff_ui::handle_vectors(&mut first)
            .into_iter()
            .map(|(_, _, v)| *v)
            .collect::<Vec<_>>()
    };
    let center = vectors(&a)[0];
    let link = rects(&mut a, &ctx)["Size X link"];
    click(&mut a, &ctx, link.center());
    type_in(&mut a, &ctx, "Size X", "3", Modifiers::NONE);
    assert_eq!(vectors(&a), [center, DVec3::splat(3.)], "{}", a.status);
}
