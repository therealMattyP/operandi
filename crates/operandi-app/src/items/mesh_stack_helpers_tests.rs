//! Stack Helpers in the Items list (MSS-50/51, mesh_stack_helpers_ui.rs).
use crate::items::mesh_stack_helpers_ui::STACK_HELPERS;
use crate::items_tree::ItemKey;
use crate::tree_list::Selected;
use crate::*;
use operandi_core::mesh_stack_editor::OpRef;

/// A mesh with two Polygon Bevel ops; the bottom one has two selections.
fn stacked() -> (Operandi, u64, OpRef, OpRef) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("poly.bevel.item".into()));
    a.run(Command::MeshOpCreate("poly.bevel.item".into()));
    let item = a.editor.scene.items[0].id;
    let ops = &a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops;
    let (low, high) = (
        OpRef {
            item,
            op: ops[0].id,
        },
        OpRef {
            item,
            op: ops[1].id,
        },
    );
    add(&mut a, low, "new:Select Border");
    add(&mut a, low, "new:Select by Normal");
    (a, item, low, high)
}
fn add(a: &mut Operandi, op: OpRef, id: &str) {
    let edit = crate::mesh_stack_selection_ui::picked_selection(id).unwrap();
    a.run(Command::MeshOpSelOp { op, edit });
}
fn helper_ids(a: &Operandi) -> Vec<u64> {
    a.item_rows()
        .iter()
        .filter_map(|r| match r.key {
            ItemKey::Helper(_, _, id) => Some(id),
            _ => None,
        })
        .collect()
}
fn link_item(a: &Operandi, op: OpRef, n: usize) -> u64 {
    let s = a.editor.scene.item(op.item).unwrap();
    let s = s.mesh_stack.as_ref().unwrap();
    s.ops[s.index_of(op.op).unwrap()].selection[n].item
}

/// MSS-50: selection items get no Items row of their own; MSS-51: a
/// closed Stack Helpers row follows the mesh's ops and opens to list them.
#[test]
fn a_mesh_with_selections_gets_a_closed_stack_helpers_row() {
    let (mut a, item, low, _) = stacked();
    let s = a.scenes.active_tab().id;
    let rows = a.item_rows();
    let mesh = rows
        .iter()
        .position(|r| r.key == ItemKey::Item(s, item))
        .unwrap();
    let helpers = rows
        .iter()
        .position(|r| r.key == ItemKey::Helpers(s, item))
        .expect("a Stack Helpers row");
    assert_eq!(rows[helpers].name, STACK_HELPERS);
    assert_eq!(rows[helpers].depth, rows[mesh].depth + 1);
    assert_eq!(rows[helpers].disclosure, Some(false));
    assert_eq!(helpers, mesh + 1, "right under its mesh (no op rows)");
    assert!(helper_ids(&a).is_empty(), "closed by default");
    a.toggle_stack_helpers(item);
    assert_eq!(
        helper_ids(&a),
        [link_item(&a, low, 0), link_item(&a, low, 1)],
        "first-use order, bottom row first"
    );
    a.toggle_stack_helpers(item);
    assert!(helper_ids(&a).is_empty());
}

/// A mesh whose ops use no selection has no Stack Helpers row; a shared
/// item is listed once.
#[test]
fn a_shared_item_is_listed_once_and_no_selections_means_no_row() {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("poly.bevel.item".into()));
    assert!(
        !a.item_rows()
            .iter()
            .any(|r| matches!(r.key, ItemKey::Helpers(..)))
    );
    let (mut a, item, low, high) = stacked();
    let shared = link_item(&a, low, 0);
    add(&mut a, high, &format!("existing:{shared}"));
    a.toggle_stack_helpers(item);
    assert_eq!(helper_ids(&a).len(), 2);
}

/// MSS-51: a click on a helper selects the mesh and the first op row that
/// uses it, and brings up that row's tab.
#[test]
fn a_click_on_a_helper_picks_its_first_row() {
    let (mut a, item, low, _) = stacked();
    a.run(Command::NewMesh);
    let s = a.scenes.active_tab().id;
    a.toggle_stack_helpers(item);
    let id = link_item(&a, low, 1);
    let key = ItemKey::Helper(s, item, id);
    a.stack_helper_click(key);
    assert_eq!(a.editor.scene.selection.item, Some(item));
    // MSS-94: the row is picked on its own.
    assert_eq!(a.editor.meshop_row, None);
    assert_eq!(a.editor.picked_sel_row(), Some((low, 1)));
    assert_eq!(a.mesh_stack_toggled.selection, Some((low, 1)));
    assert_eq!(a.properties_tab, "Select by Normal");
    let row = a.item_rows().into_iter().find(|r| r.key == key).unwrap();
    assert_eq!(row.selected, Selected::Primary);
}

/// MSS-51: a falloff only this mesh's ops use leaves the top of the list
/// and shows under Stack Helpers (a group's rows too); a click selects the
/// falloff item. Once a second mesh links it, it's top-level again.
#[test]
fn falloffs_only_this_mesh_uses_list_under_stack_helpers() {
    use operandi_core::meshop_tool_chain::{FalloffEdit, FalloffKind};
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("xfrm.push.item".into()));
    let item = a.editor.scene.items[0].id;
    let op = OpRef {
        item,
        op: a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].id,
    };
    let s = a.scenes.active_tab().id;
    let fall = |a: &mut Operandi, edit: FalloffEdit| a.run(Command::MeshOpFalloff(Box::new(edit)));
    fall(&mut a, FalloffEdit::AddGroup { op });
    let chain = |a: &Operandi| -> Vec<u64> {
        let s = a
            .editor
            .scene
            .item(item)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap();
        s.ops[0].falloffs.iter().map(|l| l.falloff).collect()
    };
    let group = chain(&a)[0];
    let inner = FalloffEdit::Add {
        op,
        kind: FalloffKind::Linear,
    };
    fall(
        &mut a,
        FalloffEdit::InGroup {
            op,
            group,
            edit: Box::new(inner),
        },
    );
    let linear = a.editor.scene.falloff_group(group).unwrap()[0].falloff;
    let top_level = |a: &Operandi| -> Vec<u64> {
        a.item_rows()
            .iter()
            .filter_map(|r| match r.key {
                ItemKey::Item(_, id) => Some(id),
                _ => None,
            })
            .collect()
    };
    let falloff_rows = |a: &Operandi| -> Vec<u64> {
        a.item_rows()
            .iter()
            .filter_map(|r| match r.key {
                ItemKey::HelperFalloff(_, _, id) => Some(id),
                _ => None,
            })
            .collect()
    };
    assert_eq!(top_level(&a), [item], "the falloffs left the top level");
    assert!(
        a.item_rows()
            .iter()
            .any(|r| r.key == ItemKey::Helpers(s, item)),
        "falloffs alone give a Stack Helpers row"
    );
    a.toggle_stack_helpers(item);
    assert_eq!(falloff_rows(&a), [group, linear], "group, then its rows");
    let key = ItemKey::HelperFalloff(s, item, linear);
    a.stack_helper_click(key);
    assert_eq!(a.editor.scene.selection.item, Some(linear));
    let row = a.item_rows().into_iter().find(|r| r.key == key).unwrap();
    assert_eq!(row.selected, Selected::Primary);
    // A second mesh links the linear falloff: it's shared, top-level again.
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("xfrm.push.item".into()));
    let other = a
        .editor
        .scene
        .items
        .iter()
        .rfind(|i| i.mesh_stack.is_some())
        .unwrap();
    let other = OpRef {
        item: other.id,
        op: other.mesh_stack.as_ref().unwrap().ops[0].id,
    };
    fall(
        &mut a,
        FalloffEdit::Link {
            op: other,
            falloff: linear,
        },
    );
    assert!(top_level(&a).contains(&linear));
    assert!(!top_level(&a).contains(&group));
    assert_eq!(falloff_rows(&a), [group]);
}
