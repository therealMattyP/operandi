//! Curve Sweep's Scale and Twist rows in Properties: the gradient editor's
//! keys, one undo step per click.
use crate::tests::{box_app, draw};
use crate::workbench_tests::text_rect;
use crate::*;
use egui::{Context, Event, Modifiers, PointerButton, Pos2};
use operandi_core::gradient::Curve;

const SIZE: egui::Vec2 = egui::vec2(1400., 2000.);

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    let _ = draw(a, ctx, SIZE, vec![button(true)]);
    let _ = draw(a, ctx, SIZE, vec![button(false)]);
}

fn scale_keys(a: &Operandi, item: u64) -> usize {
    let stack = a.editor.scene.item(item).unwrap().mesh_stack.as_ref();
    let values = stack.unwrap().ops.last().unwrap().kind.values();
    let keys: Curve<f64> = serde_json::from_value(values["scale"].clone()).unwrap();
    keys.keys.len()
}

#[test]
fn add_key_on_the_scale_row_adds_one_and_undoes_in_one_step() {
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut a = box_app();
    let item = a.editor.scene.active().unwrap().id;
    a.run(Command::MeshOpCreate("curve.sweep".into()));
    let op = a
        .editor
        .scene
        .active()
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops[0]
        .id;
    let row = operandi_core::mesh_stack_editor::OpRow { item, op: Some(op) };
    a.run(Command::MeshOpSelect(Some(row)));
    // The step's own rows show with the Mesh Stack tab in front.
    let stack_tab = panel_registry::PanelKind::MeshStack;
    let page = a.upper_frame.tabs.iter().position(|k| *k == stack_tab);
    a.upper_frame.show_page(page.unwrap());
    let mut out = draw(&mut a, &ctx, SIZE, vec![]);
    for _ in 0..3 {
        out = draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert_eq!(scale_keys(&a, item), 1);
    // The first Add Key is Scale's; Twist's is below it.
    let add = text_rect(&out, "Add Key").expect("the Scale row's Add Key button");
    click(&mut a, &ctx, add.center());
    assert_eq!(scale_keys(&a, item), 2);
    a.run(Command::Undo);
    assert_eq!(scale_keys(&a, item), 1);
}
