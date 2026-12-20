//! Node graph 1.8 (#1390): notes on Schematic pages (NG-135b, NG-184c).
use operandi_core::rigging::schematic_notes::{NOTE_MIN, NOTE_SIZE, Note, escape, unescape};
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn refused(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err(text)
}

/// One item on one workspace; returns the workspace.
fn page(e: &mut Editor) -> u64 {
    e.scene.new_mesh().unwrap();
    let a = e.scene.items.last().unwrap().id;
    ok(
        e,
        &format!("operandi.rig.workspaceAdd name:Main place:{{item:{a}@0/0}}"),
    );
    e.scene.animation.rig.workspaces.last().unwrap().id
}

fn notes(e: &Editor, ws: u64) -> Vec<Note> {
    let w = e.scene.animation.rig.workspaces.iter().find(|w| w.id == ws);
    w.unwrap().notes.clone()
}

fn version(e: &Editor) -> serde_json::Value {
    let saved: serde_json::Value =
        serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    saved["version"].clone()
}

#[test]
fn ng184c_a_note_is_added_changed_and_removed_one_undo_step_each() {
    let mut e = Editor::default();
    let ws = page(&mut e);
    let rig = e.scene.animation.rig.pieces.clone();
    let undo = e.history.undo.len();
    let text = "Arm IK\n\"left\" side 100%";
    ok(
        &mut e,
        &format!(
            "operandi.graph.noteAdd workspace:{ws} at:10/-120 text:\"{}\"",
            escape(text)
        ),
    );
    assert_eq!(e.history.undo.len(), undo + 1);
    let n = notes(&e, ws)[0].clone();
    assert_eq!((n.x, n.y, [n.w, n.h]), (10., -120., NOTE_SIZE));
    assert_eq!(
        n.text, text,
        "line breaks, quotes and percent signs survive"
    );
    ok(
        &mut e,
        &format!("operandi.graph.noteSet note:{} at:40/50", n.id),
    );
    assert_eq!(e.history.undo.len(), undo + 2, "one step");
    ok(
        &mut e,
        &format!("operandi.graph.noteSet note:{} size:300/20", n.id),
    );
    ok(
        &mut e,
        &format!("operandi.graph.noteSet note:{} text:Rig", n.id),
    );
    let now = notes(&e, ws)[0].clone();
    assert_eq!((now.x, now.y, now.w, now.h), (40., 50., 300., NOTE_MIN[1]));
    assert_eq!(now.text, "Rig");
    assert_eq!(e.history.undo.len(), undo + 4);
    // Layout only: the rig is untouched.
    assert_eq!(e.scene.animation.rig.pieces, rig);
    ok(&mut e, &format!("operandi.graph.noteRemove note:{}", n.id));
    assert!(notes(&e, ws).is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(notes(&e, ws), vec![now]);
}

#[test]
fn ng135b_notes_save_as_148_and_reopen() {
    let mut e = Editor::default();
    let ws = page(&mut e);
    let before = version(&e);
    assert_ne!(before, 148);
    ok(
        &mut e,
        &format!("operandi.graph.noteAdd workspace:{ws} at:0/0 text:Hello%0Aworld"),
    );
    assert_eq!(version(&e), 148);
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.animation.rig, e.scene.animation.rig);
    assert_eq!(notes(&e, ws)[0].text, "Hello\nworld");
    let id = notes(&e, ws)[0].id;
    ok(&mut e, &format!("operandi.graph.noteRemove note:{id}"));
    assert_eq!(version(&e), before, "no notes, the older number");
}

#[test]
fn ng184c_bad_note_commands_are_refused_and_change_nothing() {
    let mut e = Editor::default();
    let ws = page(&mut e);
    let undo = e.history.undo.len();
    assert!(refused(&mut e, "operandi.graph.noteAdd workspace:999 at:0/0").contains("999"));
    assert!(refused(&mut e, &format!("operandi.graph.noteAdd workspace:{ws}")).contains("at"));
    assert!(
        refused(
            &mut e,
            &format!("operandi.graph.noteAdd workspace:{ws} at:x/1")
        )
        .contains("at")
    );
    assert!(refused(&mut e, "operandi.graph.noteSet note:1234 text:a").contains("1234"));
    ok(
        &mut e,
        &format!("operandi.graph.noteAdd workspace:{ws} at:0/0"),
    );
    let id = notes(&e, ws)[0].id;
    assert!(refused(&mut e, &format!("operandi.graph.noteSet note:{id}")).contains("text"));
    assert!(refused(&mut e, "operandi.graph.noteRemove note:1234").contains("1234"));
    assert_eq!(e.history.undo.len(), undo + 1);
}

#[test]
fn note_text_escapes_round_trip() {
    for text in ["", "plain", "a\nb", "100% \"sure\" {x}", "%0A typed"] {
        assert_eq!(unescape(&escape(text)), text);
    }
    assert_eq!(unescape("50%off"), "50%off", "a stray % stays");
}
