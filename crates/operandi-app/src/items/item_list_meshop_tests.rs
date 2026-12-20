//! The Items list and mesh operations: a mesh with a stack has a gear on
//! its row, but its operators aren't listed (EFX-04, MOL-11, 2026-12-16;
//! #162 listed them until then); effectors are top-level items.
use super::*;

/// A mesh with a Cube op and a Rich Text op.
fn stacked() -> (Operandi, u64, u64, u64) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("prim.cube.item".into()));
    a.run(Command::MeshOpCreate(
        operandi_core::typeop_op::RICH_TEXT_ID.into(),
    ));
    let item = a.editor.scene.items[0].id;
    let ops: Vec<u64> = a.editor.scene.items[0]
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops
        .iter()
        .map(|o| o.id)
        .collect();
    (a, item, ops[0], ops[1])
}

fn event(a: &mut Operandi, ev: TreeEvent<ItemKey>) {
    let ctx = Context::default();
    let mut ev = Some(ev);
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(ev) = ev.take() {
                a.item_event(ui, ev, &[]);
            }
        });
    });
}

/// EFX-04, MOL-11: the Items list shows no operators (the Mesh Ops list
/// does); the gear still marks a mesh with a stack.
#[test]
fn ops_are_not_listed_but_the_mesh_keeps_its_gear() {
    let (a, item, _, _) = stacked();
    let s = a.scenes.active_tab().id;
    let rows = a.item_rows();
    let at = rows
        .iter()
        .position(|r| r.key == ItemKey::Item(s, item))
        .unwrap();
    assert_eq!(rows[at].icon, RowIcon::Icon(icons::Icon::ListMeshStack));
    assert!(!rows[at].badges.contains(&Badge::MeshStack));
    assert!(
        !rows.iter().any(|r| r.name == "Rich Text"),
        "no operator rows"
    );
}

/// EFX-04: an effector is a top-level scene item, listed once; its
/// operator isn't listed.
#[test]
fn an_effector_is_listed_once_as_a_top_level_item() {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let mesh = a.editor.scene.items[0].id;
    a.run(Command::MeshOpCreate("deform.bend.item".into()));
    let fx = a.editor.scene.active().unwrap().id;
    assert_ne!(fx, mesh);
    a.editor.scene.item_mut(fx).unwrap().name = "Lamp arm".into();
    let s = a.scenes.active_tab().id;
    let rows = a.item_rows();
    let listed: Vec<_> = rows
        .iter()
        .filter(|r| r.key == ItemKey::Item(s, fx))
        .collect();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].icon, RowIcon::Icon(icons::Icon::ListEffector));
    let mesh_row = rows
        .iter()
        .find(|r| r.key == ItemKey::Item(s, mesh))
        .unwrap();
    assert_eq!(
        listed[0].depth, mesh_row.depth,
        "beside the mesh, not under it"
    );
    assert!(
        !rows
            .iter()
            .any(|r| r.name.starts_with("Bend") && r.key != ItemKey::Item(s, fx))
    );
}

#[test]
fn clicking_the_host_item_leaves_operation_properties() {
    use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
    use operandi_core::meshop_selection::{SelKind, SelOp};

    let (mut a, item, _, _) = stacked();
    a.run(Command::MeshOpCreate("poly.bevel.item".into()));
    let op = a.editor.meshop_row.unwrap().op.unwrap();
    let r = OpRef { item, op };
    a.run(Command::MeshOpSelOp {
        op: r,
        edit: SelOpEdit::Add(SelOp::new(SelKind::Border {})),
    });
    let s = a.scenes.active_tab().id;
    for with_op in [false, true] {
        a.editor.meshop_select_row(Some((r, 0)), with_op).unwrap();
        let undo = a.editor.history.undo.len();
        event(
            &mut a,
            TreeEvent::Click {
                key: ItemKey::Item(s, item),
                how: ClickHow::Only,
            },
        );
        assert_eq!(a.editor.scene.selection.item, Some(item));
        assert!(a.editor.meshop_row.is_none());
        assert!(a.editor.picked_sel_row().is_none());
        assert!(!a.mesh_op_tab());
        assert_eq!(a.editor.history.undo.len(), undo);
    }
    a.editor.meshop_select_row(Some((r, 0)), false).unwrap();
    a.run(Command::SelectItem(None));
    assert!(a.editor.picked_sel_row().is_none());
    a.run(Command::SelectItem(Some(item)));
    assert!(!a.mesh_op_tab());
}
