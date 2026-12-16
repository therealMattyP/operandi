//! #542: leaving a mesh lets go of its picked Mesh Stack operation, so the
//! op's handles and its marked row don't stay behind on a mesh that is no
//! longer selected.
use crate::Editor;
use crate::scene::Scene;

impl Editor {
    /// Forget the picked op when the selection has left its mesh: no
    /// selected item is the mesh or a falloff (an op's falloff row selects
    /// its falloff item and keeps the op picked, MSF-04) or an effector
    /// the mesh's stack links (MFP-16). The Base Mesh row (no op) stays:
    /// Base Mesh editing has its own way out.
    pub(crate) fn leave_op_row_of_deselected_mesh(&mut self) {
        if self
            .sel_row
            .is_some_and(|(row, _)| !keeps_op_row(&self.scene, row.item))
        {
            self.sel_row = None;
        }
        if self
            .meshop_row
            .is_some_and(|row| row.op.is_some() && !keeps_op_row(&self.scene, row.item))
        {
            self.meshop_row = None;
        }
    }
}

/// Whether the selection still holds `mesh`, a falloff item or an
/// effector that drives `mesh`.
fn keeps_op_row(scene: &Scene, mesh: u64) -> bool {
    scene.selected_items().into_iter().any(|id| {
        id == mesh
            || scene.item(id).is_some_and(|i| {
                i.is_falloff()
                    || (i.is_effector() && scene.effector_users(id).iter().any(|&(m, _)| m == mesh))
            })
    })
}

#[cfg(test)]
mod tests {
    use crate::mesh_stack_editor::{OpRef, OpRow};
    use crate::meshop_tool_chain::{FalloffEdit, FalloffKind};
    use crate::{Command, Editor};

    /// Two meshes; the first has a Cylinder op, picked as it was added.
    fn mesh_with_picked_cylinder() -> (Editor, u64, u64) {
        let mut e = Editor::default();
        e.scene.new_mesh().unwrap();
        e.scene.new_mesh().unwrap();
        let (mesh, other) = (e.scene.items[0].id, e.scene.items[1].id);
        e.dispatch(Command::SelectItem(Some(mesh))).unwrap();
        e.dispatch(Command::MeshOpCreate("prim.cylinder.item".into()))
            .unwrap();
        let row = e.meshop_row.expect("the new op is picked");
        assert_eq!(row.item, mesh);
        assert!(row.op.is_some());
        (e, mesh, other)
    }

    #[test]
    fn selecting_another_item_lets_go_of_the_picked_op() {
        let (mut e, _, other) = mesh_with_picked_cylinder();
        e.dispatch(Command::SelectItem(Some(other))).unwrap();
        assert_eq!(e.meshop_row, None);
    }

    #[test]
    fn deselecting_everything_lets_go_of_the_picked_op() {
        let (mut e, ..) = mesh_with_picked_cylinder();
        e.dispatch(Command::SelectItem(None)).unwrap();
        assert_eq!(e.meshop_row, None);
    }

    #[test]
    fn the_op_stays_picked_while_its_mesh_stays_selected() {
        let (mut e, mesh, other) = mesh_with_picked_cylinder();
        let picked = e.meshop_row;
        e.dispatch(Command::SelectItem(Some(mesh))).unwrap();
        e.dispatch(Command::ToggleItemSelection(other)).unwrap();
        assert_eq!(e.meshop_row, picked);
    }

    #[test]
    fn selecting_the_op_s_falloff_keeps_the_op_picked() {
        let (mut e, mesh, _) = mesh_with_picked_cylinder();
        let OpRow { op: Some(op), .. } = e.meshop_row.unwrap() else {
            unreachable!()
        };
        let op = OpRef { item: mesh, op };
        e.dispatch(Command::MeshOpFalloff(Box::new(FalloffEdit::Add {
            op,
            kind: FalloffKind::parse("linear").unwrap(),
        })))
        .unwrap();
        let falloff = e
            .scene
            .items
            .iter()
            .find(|i| i.is_falloff())
            .expect("a falloff item")
            .id;
        // MSF-04: the falloff row selects its item; its handles still
        // belong to the op.
        e.dispatch(Command::SelectItem(Some(falloff))).unwrap();
        assert_eq!(
            e.meshop_row,
            Some(OpRow {
                item: mesh,
                op: Some(op.op)
            })
        );
    }

    #[test]
    fn the_base_mesh_row_is_left_alone() {
        let (mut e, mesh, other) = mesh_with_picked_cylinder();
        e.meshop_row = Some(OpRow {
            item: mesh,
            op: None,
        });
        e.dispatch(Command::SelectItem(Some(other))).unwrap();
        assert_eq!(e.meshop_row.map(|r| r.op), Some(None));
    }
}
