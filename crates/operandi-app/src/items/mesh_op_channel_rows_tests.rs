//! Mesh op number rows take a key light and haul cell (OH-01/OH-31,
//! UIC-326), and op channels show in their field's units.
use crate::tests::box_app;
use crate::*;
use operandi_core::animation::ChannelKey;
use operandi_core::meshop_types::FieldKind;

/// A box with a cube generator op: (app, item, op id, its fields).
fn op_app() -> (Operandi, u64, u64, Vec<operandi_core::meshop_types::Field>) {
    let mut a = box_app();
    let item = a.editor.scene.active().unwrap().id;
    a.run(Command::MeshOpCreate("prim.cube.item".into()));
    let stack = a
        .editor
        .scene
        .item(item)
        .unwrap()
        .mesh_stack
        .clone()
        .unwrap();
    let op = stack.ops.last().unwrap();
    let fields = op.kind.def().unwrap().fields().to_vec();
    (a, item, op.id, fields)
}

#[test]
fn every_number_field_of_an_op_gets_a_light_and_haul_cell() {
    let (a, item, op, fields) = op_app();
    let numbers: Vec<_> = fields
        .iter()
        .filter(|f| {
            matches!(
                f.kind,
                FieldKind::Distance
                    | FieldKind::Angle
                    | FieldKind::Percent
                    | FieldKind::Number
                    | FieldKind::Count { .. }
            )
        })
        .collect();
    assert!(!numbers.is_empty());
    for f in numbers {
        let light = a.op_row_light(item, op, &f.key);
        let light = light.unwrap_or_else(|| panic!("{} has no light", f.key));
        let _ = light.status();
    }
    assert!(a.op_row_light(item, op, "no_such_value").is_none());
}

#[test]
fn a_distance_op_channel_shows_in_metres() {
    let (a, item, op, fields) = op_app();
    let f = fields
        .iter()
        .find(|f| f.kind == FieldKind::Distance)
        .unwrap();
    let key = ChannelKey::new(item, &format!("op{op}.{}", f.key));
    let k = crate::anim::channel_row::kind(&a.editor.scene, &key);
    assert_eq!(k.suffix, " m");
    let text = crate::anim::channels_list_values::number_text(&a.editor.scene, &key).unwrap();
    assert!(text.ends_with('m'), "{text}");
}

/// Jason 12-16: Shift-click and Cmd/Ctrl-click on Properties row names
/// must pick several channels (CC-20..22), with Channel Haul on or off.
#[test]
fn modifier_clicks_on_row_names_pick_several_channels() {
    use crate::tests::{draw, draw_held};
    use egui::{Context, Event, Modifiers, Pos2};
    const SIZE: egui::Vec2 = egui::vec2(1400., 900.);
    for haul_on in [false, true] {
        let ctx = Context::default();
        crate::theme::install(&ctx);
        let (mut a, item, op, fields) = op_app();
        if haul_on {
            a.execute("Channel Haul");
        }
        crate::ui_inventory::take_rects();
        for _ in 0..3 {
            let _ = draw(&mut a, &ctx, SIZE, vec![]);
        }
        let rects = crate::ui_inventory::take_rects();
        let _ = (op, &fields);
        let ops: Vec<String> = ["pos.X", "pos.Y", "pos.Z"].map(String::from).to_vec();
        let at = |c: &str| rects[&format!("channel {item}:{c}")].center();
        let click = |a: &mut Operandi, p: Pos2, modifiers: Modifiers| {
            let button = |pressed| Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers,
            };
            let _ = draw_held(a, &ctx, SIZE, vec![Event::PointerMoved(p)], modifiers);
            let _ = draw_held(a, &ctx, SIZE, vec![button(true)], modifiers);
            let _ = draw_held(a, &ctx, SIZE, vec![button(false)], modifiers);
            for _ in 0..2 {
                let _ = draw(a, &ctx, SIZE, vec![]);
            }
        };
        let picked = |a: &Operandi| a.editor.anim.selected_channels.len();
        click(&mut a, at(&ops[0]), Modifiers::NONE);
        assert_eq!(picked(&a), 1, "haul {haul_on} {}", a.status);
        click(&mut a, at(&ops[2]), Modifiers::SHIFT);
        assert!(picked(&a) >= 3, "haul {haul_on} shift {}", a.status);
        click(&mut a, at(&ops[0]), Modifiers::NONE);
        click(&mut a, at(&ops[2]), Modifiers::COMMAND);
        assert_eq!(picked(&a), 2, "haul {haul_on} cmd {}", a.status);
        click(&mut a, at(&ops[1]), Modifiers::CTRL);
        assert_eq!(picked(&a), 3, "haul {haul_on} ctrl {}", a.status);
        if haul_on {
            assert_eq!(a.channel_haul_rows().len(), 3, "the panel lists all three");
        }
    }
}
