//! Node graph plan 4.8 (#1763): the Schematic's one toolbar (NG-452,
//! NG-452a, NG-466).
use super::schematic_toolbar::{FOLD_ORDER, Group, folded};
use crate::tests::box_app;
use operandi_core::Command;
use operandi_core::stack_level;

/// Every group 100 points wide.
const WIDTHS: [f32; 8] = [100.; 8];

#[test]
fn ng452a_nothing_folds_when_the_bar_fits() {
    assert!(folded(&WIDTHS, 800.).is_empty());
    assert!(folded(&[0.; 8], 10.).is_empty(), "nothing measured yet");
}

#[test]
fn ng452a_a_narrow_bar_folds_the_least_used_groups_first() {
    // 800 wide in 700: Select goes, then Pin to make room for ⋯
    // (NG-452a: Sides, Dots, Select, Pin, view toggles and framing,
    // Nodes, then Flow with Arrange and the safe zone).
    assert_eq!(folded(&WIDTHS, 700.), [Group::Select, Group::Pin]);
    assert_eq!(
        FOLD_ORDER[2..6],
        [Group::Show, Group::Frame, Group::Nodes, Group::Flow]
    );
    assert_eq!(folded(&WIDTHS, 500.), FOLD_ORDER[..4]);
}

#[test]
fn ng452a_the_panel_name_never_folds() {
    let all = folded(&WIDTHS, 0.);
    assert_eq!(all, FOLD_ORDER);
    assert!(!all.contains(&Group::Title));
}

#[test]
fn ng452_the_domain_buttons_come_last_and_there_is_no_undo() {
    // Sylvain's toolbar (2026-12-20): name first, domain buttons at the
    // right end; Undo and Redo stay in the Edit menu.
    use super::schematic_toolbar::ORDER;
    assert_eq!(ORDER[0], Group::Title);
    assert_eq!(ORDER[ORDER.len() - 1], Group::Domain);
    assert_eq!(ORDER[5..7], [Group::Frame, Group::Show]);
}

/// A mesh with a two-step stack, shown on its stack level; its id and
/// its steps' keys.
fn stack() -> (crate::Operandi, u64, Vec<String>) {
    let mut app = box_app();
    let id = app.editor.scene.items.last().unwrap().id;
    app.editor.scene.selection.item = Some(id);
    for kind in ["prim.cube.item", "poly.bevel.item"] {
        app.editor
            .dispatch(Command::MeshOpCreate(kind.into()))
            .unwrap();
    }
    app.schematic.stack.open(id);
    let g = stack_level::build(&app.editor, id).unwrap();
    let steps = (g.nodes.iter())
        .filter(|n| n.key.starts_with("op:"))
        .map(|n| n.key.clone())
        .collect();
    (app, id, steps)
}

#[test]
fn ng466_arrange_on_a_stack_puts_moved_nodes_back_in_the_layout() {
    let (mut app, id, steps) = stack();
    assert_eq!(app.stack_bar_arrange_line(), None, "nothing moved yet");
    app.execute(&format!(
        "operandi.meshStack.place item:{id} place:{{{}@300/200,{}@40/400}}",
        steps[0], steps[1]
    ));
    let laid = |app: &crate::Operandi| stack_level::build(&app.editor, id).unwrap().layout.len();
    assert_eq!(laid(&app), 2, "{}", app.status);
    // With one node selected, only it goes back.
    app.schematic.stack.shell.selected.insert(steps[0].clone());
    let line = app.stack_bar_arrange_line().unwrap();
    app.execute(&line);
    assert_eq!(laid(&app), 1, "{line}: {}", app.status);
    // With nothing selected, every node; one undo step brings them back.
    app.schematic.stack.shell.selected.clear();
    let line = app.stack_bar_arrange_line().unwrap();
    app.execute(&line);
    assert_eq!(laid(&app), 0);
    app.execute("app.undo");
    assert_eq!(laid(&app), 1);
}
