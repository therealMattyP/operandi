//! Falloff groups in the Mesh Stack list (MSS-80..82,
//! mesh_stack_falloff_groups_ui.rs).
use crate::mesh_stack_ui::OpKey;
use crate::tests::draw;
use crate::tree_list::{ClickHow, DropAt, TreeEvent};
use crate::*;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_tool_chain::FalloffEdit;

const SIZE: Vec2 = vec2(1440., 900.);

/// A mesh with a Push op holding a new, empty falloff group; Mesh Stack
/// tab in front.
fn grouped() -> (Operandi, Context, OpRef, u64) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("xfrm.push.item".into()));
    let item = a.editor.scene.items[0].id;
    let op = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].id;
    let op = OpRef { item, op };
    let page = a
        .upper_frame
        .tabs
        .iter()
        .position(|k| *k == panel_registry::PanelKind::MeshStack)
        .unwrap();
    a.upper_frame.show_page(page);
    let id = crate::items::mesh_stack_falloff_groups_ui::NEW_GROUP_ID;
    let edit = crate::mesh_stack_falloff_ui::picked_edit(id, op).expect("New offers a group");
    a.run(Command::MeshOpFalloff(Box::new(edit)));
    let group = a.editor.scene.items.last().unwrap().id;
    assert!(a.editor.scene.falloff_group(group).is_some());
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx, op, group)
}
fn keys(a: &Operandi) -> Vec<OpKey> {
    a.mesh_stack_tree.rects.iter().map(|(k, _)| *k).collect()
}
fn event(a: &mut Operandi, ev: TreeEvent<OpKey>) {
    let ctx = Context::default();
    let mut ev = Some(ev);
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(ev) = ev.take() {
                assert!(a.falloff_group_event(ui, &ev), "a falloff group event");
            }
        });
    });
}
fn add_in(a: &mut Operandi, op: OpRef, group: u64) -> u64 {
    let edit = crate::mesh_stack_falloff_ui::picked_edit("new:linear", op).unwrap();
    a.add_to_falloff_group(op, group, edit);
    a.editor.scene.items.last().unwrap().id
}
fn group_rows(a: &Operandi, group: u64) -> Vec<(u64, bool)> {
    let rows = a.editor.scene.falloff_group(group).unwrap();
    rows.iter().map(|l| (l.falloff, l.enable)).collect()
}

/// MSS-80/82: a falloff group row opens to its rows and its own (Add
/// Falloff), which adds into the group; a row inside shows its Group Row
/// section; the arrow folds it.
#[test]
fn a_falloff_group_shows_its_rows_and_adds_into_the_group() {
    let (mut a, ctx, op, group) = grouped();
    let k = keys(&a);
    let row = k
        .iter()
        .position(|x| *x == OpKey::Falloff(op.item, op.op, group))
        .unwrap();
    assert_eq!(
        k[row + 1],
        OpKey::AddGroupFalloff(op.item, op.op, group),
        "{k:?}"
    );
    event(
        &mut a,
        TreeEvent::Click {
            key: OpKey::AddGroupFalloff(op.item, op.op, group),
            how: ClickHow::Only,
        },
    );
    assert_eq!(a.mesh_stack_toggled.add_falloff_in_group, Some(group));
    let f = add_in(&mut a, op, group);
    assert_eq!(group_rows(&a, group), [(f, true)]);
    assert_eq!(a.mesh_stack_toggled.falloff_group_row, Some((group, f)));
    assert_eq!(a.mesh_stack_falloff, Some((op, group)));
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(keys(&a).contains(&OpKey::GroupFalloff(op.item, op.op, group, f)));
    crate::ui_inventory::take_rects();
    draw(&mut a, &ctx, SIZE, vec![]);
    let rects = crate::ui_inventory::take_rects();
    assert!(
        rects.contains_key("Remove From Group"),
        "{:?}",
        rects.keys()
    );
    event(
        &mut a,
        TreeEvent::Disclosure {
            key: OpKey::Falloff(op.item, op.op, group),
            subtree: false,
        },
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(!keys(&a).contains(&OpKey::GroupFalloff(op.item, op.op, group, f)));
}

/// A falloff row's eye inside a group, reorder by drag, and Remove From
/// Group (the falloff item stays).
#[test]
fn falloff_group_rows_toggle_reorder_and_remove() {
    let (mut a, _ctx, op, group) = grouped();
    let first = add_in(&mut a, op, group);
    let second = add_in(&mut a, op, group);
    event(
        &mut a,
        TreeEvent::Toggle {
            key: OpKey::GroupFalloff(op.item, op.op, group, first),
            column: 0,
            solo: false,
            add: false,
        },
    );
    assert_eq!(group_rows(&a, group), [(first, false), (second, true)]);
    event(
        &mut a,
        TreeEvent::Drop {
            keys: vec![OpKey::GroupFalloff(op.item, op.op, group, first)],
            at: DropAt::On(OpKey::GroupFalloff(op.item, op.op, group, second)),
            alt: false,
        },
    );
    assert_eq!(group_rows(&a, group), [(second, true), (first, false)]);
    a.remove_group_falloff(op, group, first);
    assert_eq!(group_rows(&a, group), [(second, true)]);
    assert!(a.editor.scene.item(first).is_some());
    // A group can't take itself.
    a.run(Command::MeshOpFalloff(Box::new(FalloffEdit::InGroup {
        op,
        group,
        edit: Box::new(FalloffEdit::Link { op, falloff: group }),
    })));
    assert_eq!(group_rows(&a, group), [(second, true)]);
}
