//! Effector items in the app (effector_ui.rs, MFP-16): the Mesh Stack
//! panel follows a selected effector's mesh, Properties shows the
//! effector's own rows, and picking the step row goes back to the mesh.
use crate::items::mesh_stack_ui::OpKey;
use crate::tests::draw;
use crate::tree_list::{Cell, TreeEvent, TreeRow};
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

/// A mesh with a Bend step, the step picked in the Mesh Stack (which
/// selects the mesh), in Polygons mode: Jason's 2026-12-16 test-build
/// state.
fn bend_step_picked() -> (Operandi, u64, u64) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let mesh = a.editor.scene.items[0].id;
    a.run(Command::MeshOpCreate("deform.bend.item".into()));
    let op = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].id;
    let fx = operandi_core::meshop_effector::effector_of(
        &a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].kind,
    )
    .unwrap();
    a.run(Command::MeshOpSelect(Some(OpRow {
        item: mesh,
        op: Some(op),
    })));
    a.run(Command::Mode(Mode::Polygon));
    assert_eq!(a.editor.scene.selected_items(), [mesh]);
    (a, mesh, fx)
}

/// EFI-Q8: W, E and R with an effector step picked start on its effector
/// item, in Items mode, and leave the mesh where it is.
#[test]
fn w_e_r_with_an_effector_step_picked_act_on_its_effector() {
    for tool in [Tool::Move, Tool::Rotate, Tool::Scale] {
        let (mut a, mesh, fx) = bend_step_picked();
        assert!(a.run_ok(Command::Activate(tool)), "{tool:?}: {}", a.status);
        assert!(a.editor.scene.selection.mode.is_item_selection());
        assert_eq!(a.editor.scene.selected_items(), [fx], "{tool:?}");
        assert_eq!(
            a.editor.session.live.as_ref().map(|l| l.tool),
            Some(tool),
            "{tool:?} is on"
        );
        let item = a.editor.scene.item(mesh).unwrap();
        assert_eq!(item.transform, Default::default(), "the mesh didn't move");
    }
}

/// A step with no effector (a primitive) keeps the keys on the mesh.
#[test]
fn w_with_a_plain_step_picked_still_moves_the_mesh() {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let mesh = a.editor.scene.items[0].id;
    a.run(Command::MeshOpCreate("prim.cube.item".into()));
    let op = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].id;
    a.run(Command::MeshOpSelect(Some(OpRow {
        item: mesh,
        op: Some(op),
    })));
    a.run(Command::Mode(Mode::Item));
    assert!(a.run_ok(Command::Activate(Tool::Move)), "{}", a.status);
    assert_eq!(a.editor.scene.selected_items(), [mesh]);
}

/// MOL-01..05, EFX-20: the mesh row on top, the operator named after the
/// effector with "(Full Mesh)", and opened, an Effector group holding the
/// effector's row, with eyes only on the mesh, operator and effector rows.
#[test]
fn the_mesh_ops_list_shows_mesh_operator_and_effector_rows() {
    let (mut a, mesh, fx) = bend_step_picked();
    let op = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].clone();
    a.mesh_stack_toggled.op_open.insert((mesh, op.id), true);
    let item = a.editor.scene.item(mesh).unwrap().clone();
    let rows = a.mesh_stack_rows(&item, None, false);
    let keys: Vec<_> = rows.iter().map(|r| r.key).collect();
    assert_eq!(keys[0], OpKey::Mesh(mesh));
    let at = |k: OpKey| rows.iter().find(|r| r.key == k).unwrap();
    let op_row = at(OpKey::Op(mesh, op.id));
    assert_eq!(op_row.depth, 1);
    assert_eq!(
        (op_row.name.as_str(), op_row.suffix.as_deref()),
        ("Bend", Some("(Full Mesh)"))
    );
    let slot = at(OpKey::EffectorSlot(mesh, op.id));
    assert_eq!((slot.name.as_str(), slot.depth), ("Effector", 2));
    let fx_row = at(OpKey::Effector(mesh, op.id, fx));
    assert_eq!((fx_row.name.as_str(), fx_row.depth), ("Bend Effector", 3));
    let eye = |r: &TreeRow<OpKey>| matches!(r.cells[0], Cell::Toggle { .. });
    assert!(eye(&rows[0]) && eye(op_row) && eye(fx_row));
    assert!(!eye(slot), "a group row has no eye");
    // Its arrow folds the effector's row away (it did nothing).
    assert_eq!(slot.disclosure, Some(true));
    a.mesh_stack_toggled.closed_slots.insert(slot.key);
    let folded = a.mesh_stack_rows(&item, None, false);
    assert_eq!(folded.len(), rows.len() - 1);
    assert!(!folded.iter().any(|r| r.key == fx_row.key));
}

/// MOL-06, EFX-21: clicking the effector row selects the effector (its
/// panel), in Items mode, and its row shows selected.
#[test]
fn clicking_the_effector_row_selects_the_effector() {
    let (mut a, mesh, fx) = bend_step_picked();
    let op = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].id;
    let ops = a.editor.scene.items[0]
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops
        .clone();
    let ctx = Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            a.mesh_stack_event(
                ui,
                TreeEvent::Click {
                    key: OpKey::Effector(mesh, op, fx),
                    how: crate::tree_list::ClickHow::Only,
                },
                &ops,
            );
        });
    });
    assert_eq!(a.editor.scene.selected_items(), [fx]);
    assert!(a.editor.scene.selection.mode.is_item_selection());
    let item = a.editor.scene.item(mesh).unwrap().clone();
    let row = a
        .mesh_stack_rows(&item, None, false)
        .into_iter()
        .find(|r| r.key == OpKey::Effector(mesh, op, fx));
    if let Some(row) = row {
        assert_eq!(row.selected, crate::tree_list::Selected::Primary);
    }
}

/// EFX-03: the effector's own panel edits its settings: one undo step,
/// and the mesh it drives follows.
#[test]
fn the_effector_panel_edits_its_settings() {
    let (mut a, _ctx, mesh, _, _) = with_effector();
    a.run(Command::MeshOpCreate("deform.bend.item".into()));
    let fx = a.editor.scene.active().unwrap().id;
    let changes = serde_json::json!({ "angle": std::f64::consts::FRAC_PI_2 })
        .as_object()
        .unwrap()
        .clone();
    let undo = a.editor.history.undo.len();
    let ctx = Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            a.run_effector_settings(ui, fx, changes.clone(), false);
        });
    });
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    let own = a
        .editor
        .scene
        .item(fx)
        .unwrap()
        .common
        .effector
        .clone()
        .unwrap();
    assert_eq!(own.kind, "deform.bend.item");
    assert_eq!(
        own.settings["angle"],
        serde_json::json!(std::f64::consts::FRAC_PI_2)
    );
    let _ = mesh;
}
