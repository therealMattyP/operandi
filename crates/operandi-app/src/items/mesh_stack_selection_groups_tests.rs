//! Selection groups in the Mesh Stack list (MSS-80..82,
//! mesh_stack_selection_groups_ui.rs).
use crate::mesh_stack_ui::OpKey;
use crate::tests::draw;
use crate::tree_list::{DropAt, TreeEvent};
use crate::*;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_selection::{GROUP_LABEL, SelKind};

const SIZE: Vec2 = vec2(1440., 900.);

/// A mesh with a Polygon Bevel op holding a new, empty group; Mesh Stack
/// tab in front.
fn grouped() -> (Operandi, Context, OpRef, u64) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("poly.bevel.item".into()));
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
    let edit = crate::mesh_stack_selection_ui::picked_selection(&format!("new:{GROUP_LABEL}"))
        .expect("New offers a group");
    a.run(Command::MeshOpSelOp { op, edit });
    let group = links(&a, op)[0];
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx, op, group)
}
fn links(a: &Operandi, op: OpRef) -> Vec<u64> {
    let s = a
        .editor
        .scene
        .item(op.item)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap();
    s.ops[s.index_of(op.op).unwrap()]
        .selection
        .iter()
        .map(|l| l.item)
        .collect()
}
fn group_items(a: &Operandi, group: u64) -> Vec<u64> {
    match &a.editor.scene.selection_items.get(group).unwrap().kind {
        SelKind::Group { rows, .. } => rows.iter().map(|l| l.item).collect(),
        _ => panic!("a group"),
    }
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
                assert!(a.selection_group_event(ui, &ev), "a group event");
            }
        });
    });
}
fn add_in(a: &mut Operandi, op: OpRef, group: u64, id: &str) {
    let edit = crate::mesh_stack_selection_ui::picked_selection(id).unwrap();
    a.add_to_group(op, group, edit);
}

/// MSS-80/82: a group row opens to show its rows and its own (Add
/// Selection) row, which adds into the group.
#[test]
fn a_group_row_shows_its_rows_and_adds_into_the_group() {
    let (mut a, ctx, op, group) = grouped();
    let k = keys(&a);
    let row = k
        .iter()
        .position(|x| *x == OpKey::Sel(op.item, op.op, 0))
        .unwrap();
    assert_eq!(
        k[row + 1],
        OpKey::AddGroupSel(op.item, op.op, group),
        "{k:?}"
    );
    event(
        &mut a,
        TreeEvent::Click {
            key: OpKey::AddGroupSel(op.item, op.op, group),
            how: crate::tree_list::ClickHow::Only,
        },
    );
    assert_eq!(a.mesh_stack_toggled.add_in_group, Some(group));
    add_in(&mut a, op, group, "new:Select Border");
    assert_eq!(group_items(&a, group).len(), 1);
    assert_eq!(links(&a, op), [group], "the op still has one row");
    assert_eq!(a.mesh_stack_toggled.group_row, Some((group, 0)));
    assert_eq!(a.mesh_stack_toggled.selection, Some((op, 0)));
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(keys(&a).contains(&OpKey::GroupSel(op.item, op.op, group, 0)));
    // Its tab shows the picked row's settings.
    crate::ui_inventory::take_rects();
    draw(&mut a, &ctx, SIZE, vec![]);
    let rects = crate::ui_inventory::take_rects();
    assert!(
        rects.contains_key("Remove From Group"),
        "{:?}",
        rects.keys()
    );
    // The arrow folds it.
    event(
        &mut a,
        TreeEvent::Disclosure {
            key: OpKey::Sel(op.item, op.op, 0),
            subtree: false,
        },
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(!keys(&a).contains(&OpKey::GroupSel(op.item, op.op, group, 0)));
}

/// A row's eye inside a group is its Enable; rows reorder inside their
/// group; Remove From Group keeps the item (MSS-22).
#[test]
fn group_rows_toggle_reorder_and_remove() {
    let (mut a, _ctx, op, group) = grouped();
    add_in(&mut a, op, group, "new:Select Border");
    add_in(&mut a, op, group, "new:Select by Normal");
    let before = group_items(&a, group);
    event(
        &mut a,
        TreeEvent::Toggle {
            key: OpKey::GroupSel(op.item, op.op, group, 0),
            column: 0,
            solo: false,
            add: false,
        },
    );
    let SelKind::Group { rows, .. } = &a.editor.scene.selection_items.get(group).unwrap().kind
    else {
        unreachable!()
    };
    assert!(!rows[0].enable);
    event(
        &mut a,
        TreeEvent::Drop {
            keys: vec![OpKey::GroupSel(op.item, op.op, group, 0)],
            at: DropAt::On(OpKey::GroupSel(op.item, op.op, group, 1)),
            alt: false,
        },
    );
    assert_eq!(group_items(&a, group), [before[1], before[0]]);
    a.remove_group_row(op, group, 0);
    assert_eq!(group_items(&a, group), [before[0]]);
    assert!(a.editor.scene.selection_items.get(before[1]).is_some());
}

/// MSS-51: Stack Helpers lists a group, then what it holds; a click on a
/// held item picks its row inside the group.
#[test]
fn stack_helpers_list_a_group_and_its_rows() {
    let (mut a, _ctx, op, group) = grouped();
    add_in(&mut a, op, group, "new:Select Border");
    let held = group_items(&a, group)[0];
    let mesh = a.editor.scene.item(op.item).unwrap();
    let ids: Vec<u64> = crate::items::mesh_stack_helpers_ui::mesh_helpers(&a.editor.scene, mesh)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(ids, [group, held]);
    a.mesh_stack_toggled.group_row = None;
    let s = a.scenes.active_tab().id;
    a.stack_helper_click(crate::items_tree::ItemKey::Helper(s, op.item, held));
    assert_eq!(a.mesh_stack_toggled.group_row, Some((group, 0)));
}

#[test]
fn bug_898_picked_nested_selection_highlights_its_row_and_groups() {
    use crate::tree_list::Selected;
    let (mut a, _ctx, op, outer) = grouped();
    add_in(&mut a, op, outer, &format!("new:{GROUP_LABEL}"));
    let inner = group_items(&a, outer)[0];
    add_in(&mut a, op, inner, "new:Select by Pattern");
    event(
        &mut a,
        TreeEvent::Click {
            key: OpKey::GroupSel(op.item, op.op, inner, 0),
            how: crate::tree_list::ClickHow::Only,
        },
    );
    let stack = a
        .editor
        .scene
        .item(op.item)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap();
    let mut rows = Vec::new();
    a.selection_slot_rows(op.item, &stack.ops[0], &mut rows);
    let row = |key| rows.iter().find(|r| r.key == key).unwrap();
    assert_eq!(
        row(OpKey::GroupSel(op.item, op.op, inner, 0)).selected,
        Selected::Primary
    );
    for key in [
        OpKey::GroupSel(op.item, op.op, outer, 0),
        OpKey::Sel(op.item, op.op, 0),
    ] {
        assert!(row(key).ancestor_highlight);
        assert_eq!(
            row(key).selected,
            Selected::No,
            "group stays out of child drags"
        );
    }
}

#[test]
fn bug_898_group_row_dropdowns_edit_the_child_link() {
    use operandi_core::meshop_selection::Blend;
    use operandi_core::meshop_types::SelElement;
    let (mut a, ctx, op, group) = grouped();
    add_in(&mut a, op, group, "new:Select by Pattern");
    // Keep both the parent properties and the Group Row inside the panel.
    let size = vec2(SIZE.x, 1200.);
    for _ in 0..3 {
        draw(&mut a, &ctx, size, vec![]);
    }
    for (field, choice) in [("Blend Mode", "Subtract"), ("Convert From", "Edges")] {
        crate::ui_inventory::take_rects();
        draw(&mut a, &ctx, size, vec![]);
        let at = crate::ui_inventory::take_rects()[field].center();
        crate::tests::choose_popup(&mut a, &ctx, size, at, choice);
    }
    let SelKind::Group { rows, .. } = &a.editor.scene.selection_items.get(group).unwrap().kind
    else {
        panic!("expected a group");
    };
    assert_eq!(rows[0].blend, Blend::Subtract, "{}", a.status);
    assert_eq!(rows[0].convert, Some(SelElement::Edge), "{}", a.status);
}
