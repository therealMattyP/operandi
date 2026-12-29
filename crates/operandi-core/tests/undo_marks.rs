//! Astra P4-003: the history's mark tells whether something recorded and
//! which steps are new, also once Max Undo Level trims a step per new one.
use operandi_core::*;

#[test]
fn marks_count_steps_through_a_full_history() {
    let mut e = Editor::default();
    e.history.settings.max_undo_level = 3;
    for _ in 0..5 {
        e.dispatch(Command::NewMesh).unwrap();
    }
    assert_eq!(e.history.undo.len(), 3);
    let mark = e.history_mark();
    assert!(!e.recorded_since(mark));
    assert_eq!(e.steps_since(mark), 0);
    e.dispatch(Command::NewMesh).unwrap();
    e.dispatch(Command::NewMesh).unwrap();
    assert_eq!(e.history.undo.len(), 3, "the length didn't change");
    assert!(e.recorded_since(mark));
    assert_eq!(e.steps_since(mark), 2);
    command_exec::fold_steps(&mut e, mark, "Two Meshes");
    assert_eq!(e.history.undo.last().unwrap().label, "Two Meshes");
    assert_eq!(e.history.undo.len(), 2);
}

/// Selecting items is no step of its own, so a command's one step has to
/// carry what it selected last: Redo brings that back too.
#[test]
fn a_folded_step_redoes_the_items_selected_after_its_last_edit() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mark = e.history_mark();
    e.dispatch(Command::NewMesh).unwrap();
    e.dispatch(Command::NewMesh).unwrap();
    let made: Vec<u64> = e.scene.items.iter().rev().take(2).map(|i| i.id).collect();
    e.dispatch(Command::SelectItems(made.clone())).unwrap();
    let selected = e.scene.selected_items();
    assert_eq!(selected.len(), 2);
    command_exec::fold_steps(&mut e, mark, "Two Meshes");
    e.dispatch(Command::Undo).unwrap();
    assert_ne!(e.scene.selected_items(), selected);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.selected_items(), selected);
}
