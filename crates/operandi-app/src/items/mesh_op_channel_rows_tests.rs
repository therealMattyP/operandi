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
