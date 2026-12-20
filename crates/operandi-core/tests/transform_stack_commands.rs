//! Transform stack commands (#1074, lane B). Acceptance criteria:
//!
//! 1. Add puts an entry at a row; a new entry changes no placement.
//! 2. Set moves the item; Reset puts the entry back; Rename renames it.
//! 3. Move changes the order and so the placement (ITS-33); ids stay.
//! 4. Delete removes an added entry; primaries can't be deleted or renamed.
//! 5. Deleting the last added entry leaves the item storing no stack.
//! 6. Every command is one undo step; undo and redo agree.
//! 7. The stack survives save and reopen, as native version 119.
//! 8. Bad arguments and locked items are refused and change nothing.
use glam::{DMat4, DVec3};
use operandi_core::*;
use serde_json::{Map, Value, json};

fn run(e: &mut Editor, name: &str, args: Value) -> Result<()> {
    let args: Map<String, Value> = args.as_object().cloned().unwrap_or_default();
    command_exec::run(e, name, &args)
}

fn editor() -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().transform.translation = DVec3::new(1.0, 2.0, 3.0);
    e
}

fn local(e: &Editor) -> DMat4 {
    let item = e.scene.active().unwrap();
    e.scene.local_matrix(item)
}

fn stack(e: &Editor) -> Option<&transform_stack::TransformStack> {
    e.scene.active().unwrap().transform_stack.as_deref()
}

#[test]
fn add_set_reset_and_rename_an_entry() {
    let mut e = editor();
    let plain = local(&e);
    run(
        &mut e,
        "operandi.transform.addEntry",
        json!({"kind": "position"}),
    )
    .unwrap();
    assert!(local(&e).abs_diff_eq(plain, 1e-9));
    let entry = stack(&e).unwrap().extra(0).unwrap().id;
    assert!(
        stack(&e)
            .unwrap()
            .extra(0)
            .unwrap()
            .name
            .starts_with("Position (")
    );
    run(
        &mut e,
        "operandi.transform.setEntry",
        json!({"entry": entry, "value": [1, 0, 0]}),
    )
    .unwrap();
    assert!(local(&e).abs_diff_eq(DMat4::from_translation(DVec3::X) * plain, 1e-9));
    run(
        &mut e,
        "operandi.transform.renameEntry",
        json!({"entry": entry, "name": "Offset"}),
    )
    .unwrap();
    assert_eq!(stack(&e).unwrap().extra(0).unwrap().name, "Offset");
    run(
        &mut e,
        "operandi.transform.resetEntry",
        json!({"entry": entry}),
    )
    .unwrap();
    assert!(local(&e).abs_diff_eq(plain, 1e-9));
}

#[test]
fn moving_a_row_changes_placement_and_keeps_ids() {
    let mut e = editor();
    run(
        &mut e,
        "operandi.transform.addEntry",
        json!({"kind": "position", "row": 0}),
    )
    .unwrap();
    let id = stack(&e).unwrap().extra(0).unwrap().id;
    run(
        &mut e,
        "operandi.transform.setEntry",
        json!({"entry": id, "value": [5, 0, 0]}),
    )
    .unwrap();
    e.scene.active_mut().unwrap().transform.rotation = DVec3::new(0.0, 0.0, 1.0);
    let top = local(&e);
    run(
        &mut e,
        "operandi.transform.moveEntry",
        json!({"from": 0, "to": 3}),
    )
    .unwrap();
    assert!(!local(&e).abs_diff_eq(top, 1e-6));
    assert_eq!(stack(&e).unwrap().extra(3).unwrap().id, id);
}

#[test]
fn delete_removes_entries_and_refuses_primaries() {
    let mut e = editor();
    run(
        &mut e,
        "operandi.transform.addEntry",
        json!({"kind": "scale", "row": 3}),
    )
    .unwrap();
    let id = stack(&e).unwrap().extra(3).unwrap().id;
    // Row 0 is the primary Position: no entry has that id once removed.
    run(
        &mut e,
        "operandi.transform.deleteEntry",
        json!({"entry": id}),
    )
    .unwrap();
    assert!(stack(&e).is_none(), "a plain stack is not stored");
    assert!(
        run(
            &mut e,
            "operandi.transform.deleteEntry",
            json!({"entry": id})
        )
        .is_err()
    );
}

#[test]
fn every_edit_is_one_undo_step_and_undoes() {
    let mut e = editor();
    let start = e.scene.clone();
    let mark = e.history_mark();
    run(
        &mut e,
        "operandi.transform.addEntry",
        json!({"kind": "rotation"}),
    )
    .unwrap();
    assert_eq!(e.steps_since(mark), 1);
    let after = e.scene.clone();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, start);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, after);
}

#[test]
fn the_stack_survives_save_and_reopen_as_version_119() {
    let mut e = editor();
    run(
        &mut e,
        "operandi.transform.addEntry",
        json!({"kind": "position"}),
    )
    .unwrap();
    let id = stack(&e).unwrap().extra(0).unwrap().id;
    run(
        &mut e,
        "operandi.transform.setEntry",
        json!({"entry": id, "value": [0, 4, 0]}),
    )
    .unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 119);
    let reopened = persistence::decode(&bytes).unwrap();
    assert_eq!(
        reopened.items[0].transform_stack,
        e.scene.items[0].transform_stack
    );
}

#[test]
fn bad_arguments_and_locked_items_change_nothing() {
    let mut e = editor();
    let before = e.scene.clone();
    for (name, args) in [
        ("operandi.transform.addEntry", json!({"kind": "shear"})),
        (
            "operandi.transform.addEntry",
            json!({"kind": "position", "row": 99}),
        ),
        (
            "operandi.transform.setEntry",
            json!({"entry": 7, "value": [0, 0, 0]}),
        ),
        (
            "operandi.transform.renameEntry",
            json!({"entry": 0, "name": "x"}),
        ),
        ("operandi.transform.moveEntry", json!({"from": 0, "to": 9})),
    ] {
        assert!(run(&mut e, name, args).is_err(), "{name}");
    }
    assert_eq!(e.scene, before);
}
