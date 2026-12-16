//! Effector items in the app (effector_ui.rs, MFP-16): the Mesh Stack
//! panel follows a selected effector's mesh, Properties shows the
//! effector's own rows, and picking the step row goes back to the mesh.
use crate::tests::draw;
use crate::*;
use operandi_core::mesh_stack_editor::OpRow;

const SIZE: Vec2 = vec2(1440., 900.);

/// A mesh with a Transform Effector step, Mesh Stack tab in front.
fn with_effector() -> (Operandi, Context, u64, u64, u64) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let mesh = a.editor.scene.items[0].id;
    a.run(Command::MeshOpCreate("deform.transform.item".into()));
    let op = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].id;
    let fx = a.editor.scene.active().unwrap().id;
    let page = a
        .upper_frame
        .tabs
        .iter()
        .position(|k| *k == panel_registry::PanelKind::MeshStack)
        .expect("the Mesh Stack tab is in the default layout");
    a.upper_frame.show_page(page);
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx, mesh, op, fx)
}

#[test]
fn a_selected_effector_shows_its_mesh_s_stack_and_its_own_rows() {
    let (mut a, ctx, mesh, op, fx) = with_effector();
    assert_ne!(fx, mesh);
    assert!(a.editor.scene.item(fx).unwrap().is_effector());
    // The stack is its mesh's, with the step marked.
    assert_eq!(
        a.selected_mesh_op().map(|(i, o)| (i.id, o)),
        Some((mesh, op))
    );
    assert!(
        !a.mesh_stack_tree.rects.is_empty(),
        "the stack rows are drawn"
    );
    // Properties shows the effector, not the step.
    assert!(!a.mesh_op_tab());
    // Picking the step row goes back to the mesh and its step's rows.
    a.run(Command::MeshOpSelect(Some(OpRow {
        item: mesh,
        op: Some(op),
    })));
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.editor.scene.active().map(|i| i.id), Some(mesh));
    assert!(a.mesh_op_tab());
}

#[test]
fn deformation_mode_and_set_rest_pose_are_one_undo_step_each() {
    let (mut a, _ctx, _, _, fx) = with_effector();
    use operandi_core::meshop_effector::{DeformationMode, EffectorEdit};
    let undo = a.editor.history.undo.len();
    a.run(Command::EditEffector {
        item: fx,
        edit: EffectorEdit::Mode(DeformationMode::Local),
    });
    let mut t = a.editor.scene.item(fx).unwrap().transform.clone();
    t.translation.x += 1.;
    a.run(Command::ItemTransform {
        item: fx,
        transform: t.clone(),
    });
    a.run(Command::EditEffector {
        item: fx,
        edit: EffectorEdit::SetRest,
    });
    assert_eq!(a.editor.history.undo.len(), undo + 3);
    let e = a
        .editor
        .scene
        .item(fx)
        .unwrap()
        .common
        .effector
        .clone()
        .unwrap();
    assert_eq!(e.mode, DeformationMode::Local);
    assert_eq!(e.rest, t);
}
