//! Channel Haul on Mesh Stack op values (Jason 2026-12-16, OH-01/OH-31):
//! every number value of an op is channel `op<id>.<name>` of its mesh
//! item, so picking it and turning Channel Haul on drags it in a 3D view,
//! one undo step per drag, and it reads in the op's own units.
use operandi_core::animation::{self, ChannelKey, HaulRate};
use operandi_core::haul::Button;
use operandi_core::meshop_channels::{OpUnit, unit};
use operandi_core::meshop_types::FieldKind;
use operandi_core::*;

const PER_PX: f64 = 0.01;

fn rate(_: &Scene, _: &ChannelKey) -> HaulRate {
    HaulRate {
        per_px: PER_PX,
        whole: false,
    }
}

/// A mesh with a cube generator in its Mesh Stack: (editor, item, op id).
fn cube_op() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let item = e.scene.items.last().unwrap().id;
    e.scene.select_item(Some(item));
    e.dispatch(Command::MeshOpCreate("prim.cube.item".into()))
        .unwrap();
    let op = e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap().ops[0].id;
    (e, item, op)
}

/// The key of the op's first value of `want`'s kind.
fn field_of(e: &Editor, item: u64, op: u64, want: fn(&FieldKind) -> bool) -> ChannelKey {
    let stack = e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap();
    let def = stack.ops[0].kind.def().unwrap();
    let f = def
        .fields()
        .iter()
        .find(|f| want(&f.kind))
        .expect("a field");
    ChannelKey::new(item, &format!("op{op}.{}", f.key))
}

#[test]
fn op_channels_read_in_their_fields_units() {
    let (e, item, op) = cube_op();
    let size = field_of(&e, item, op, |k| *k == FieldKind::Distance);
    assert_eq!(unit(&e.scene, item, &size.channel), Some(OpUnit::Distance));
    let segs = field_of(&e, item, op, |k| matches!(k, FieldKind::Count { .. }));
    assert_eq!(unit(&e.scene, item, &segs.channel), Some(OpUnit::Whole));
    assert_eq!(unit(&e.scene, item, "pos.X"), None, "not an op channel");
}

#[test]
fn channel_haul_drags_an_op_value_as_one_step() {
    let (mut e, item, op) = cube_op();
    let size = field_of(&e, item, op, |k| *k == FieldKind::Distance);
    let start = animation::read(&e.scene, &size).unwrap();
    assert!(animation::keyable(&e.scene, item, &size.channel));
    e.select_channels(std::slice::from_ref(&size), false);
    e.dispatch(Command::ArmChannelHaul).unwrap();
    let steps = e.history.undo.len();
    assert!(e.channel_haul_press(Button::Left, [0., 0.], &rate));
    assert!(e.channel_haul_motion([100., 0.], 1., &operandi_core::haul::Feel::EVEN));
    let moved = animation::read(&e.scene, &size).unwrap();
    assert!((moved - (start + 100. * PER_PX)).abs() < 1e-9, "previewed");
    let line = e.channel_haul_release().expect("a change to record");
    command_line::run_line(&mut e, &line).unwrap().unwrap();
    assert_eq!(e.history.undo.len(), steps + 1, "one step for the drag");
    let after = animation::read(&e.scene, &size).unwrap();
    assert!((after - (start + 100. * PER_PX)).abs() < 1e-9);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(animation::read(&e.scene, &size), Some(start));
}
