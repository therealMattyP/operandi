//! `item.visibility` and String user channels from scripts (MCP report,
//! 2026-12-13). Acceptance criteria:
//!
//! 1. `item.visibility visible:false` on a group hides its children in
//!    the 3D view too (GV-01), as the Items list's eye does; their own
//!    eyes stay as they were. `children:false` hides only the group.
//! 2. `visible:true` / `visible:false` set the eye whatever it was: the
//!    same call twice leaves it the same. Without `visible` it toggles.
//! 3. Each change is one undo step; a call that changes nothing records
//!    none.
//! 4. A String user channel set with `operandi.rig.userChannelSet text:`
//!    reads back through `item.channel value:?` and
//!    `operandi.channel.state`; a number user channel reads back too.
use operandi_core::*;
use serde_json::{Map, Value, json};

fn args(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}
fn run(e: &mut Editor, name: &str, a: Value) {
    command_exec::run(e, name, &args(a)).unwrap_or_else(|err| panic!("{name}: {err}"));
}
fn ask(e: &Editor, name: &str, a: Value) -> String {
    command_exec::answer(e, name, &args(a))
        .unwrap_or_else(|| panic!("{name} doesn't answer"))
        .unwrap_or_else(|err| panic!("{name}: {err}"))
}
fn add(e: &mut Editor, kind: &str) -> u64 {
    run(e, "item.create", json!({"type": kind}));
    e.scene.selection.item.unwrap()
}
/// A Group Locator with a mesh under it: (editor, group, child).
fn group() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let group = add(&mut e, "locator.group");
    let child = add(&mut e, "mesh");
    run(
        &mut e,
        "item.parent",
        json!({"item": child, "parent": group}),
    );
    (e, group, child)
}
fn shown(e: &Editor, id: u64) -> bool {
    e.scene.shows(e.scene.item(id).unwrap())
}

#[test]
fn hiding_a_group_hides_its_children() {
    let (mut e, group, child) = group();
    let steps = e.history.undo.len();
    run(
        &mut e,
        "item.visibility",
        json!({"item": group, "visible": false}),
    );
    assert_eq!(e.history.undo.len(), steps + 1);
    assert!(!shown(&e, group) && !shown(&e, child));
    assert!(
        e.scene.item(child).unwrap().visible,
        "the child's eye stays"
    );
    assert!(e.scene.display_hidden().contains(&child));
    run(
        &mut e,
        "item.visibility",
        json!({"item": group, "visible": true}),
    );
    assert!(shown(&e, group) && shown(&e, child));
    // children:false hides only the group.
    run(
        &mut e,
        "item.visibility",
        json!({"item": group, "visible": false, "children": false}),
    );
    assert!(!shown(&e, group) && shown(&e, child));
}

#[test]
fn visible_sets_the_eye_and_leaving_it_out_toggles() {
    let (mut e, group, _) = group();
    for _ in 0..2 {
        run(
            &mut e,
            "item.visibility",
            json!({"item": group, "visible": false}),
        );
        assert!(!e.scene.item(group).unwrap().visible);
    }
    let steps = e.history.undo.len();
    run(
        &mut e,
        "item.visibility",
        json!({"item": group, "visible": false}),
    );
    assert_eq!(e.history.undo.len(), steps, "nothing changed, no step");
    run(&mut e, "item.visibility", json!({"item": group}));
    assert!(e.scene.item(group).unwrap().visible);
    run(&mut e, "item.visibility", json!({"item": group}));
    assert!(!e.scene.item(group).unwrap().visible);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(group).unwrap().visible);
    // The typed line form.
    command_line::run_line(
        &mut e,
        &format!("item.visibility item:{group} visible:false"),
    )
    .unwrap()
    .unwrap();
    assert!(!e.scene.item(group).unwrap().visible);
}

#[test]
fn string_user_channels_read_back() {
    let mut e = Editor::default();
    let item = add(&mut e, "locator");
    run(
        &mut e,
        "operandi.rig.userChannelAdd",
        json!({"item": item, "name": "meta", "type": "string"}),
    );
    run(
        &mut e,
        "operandi.rig.userChannelSet",
        json!({"item": item, "name": "meta", "text": "paving/stone A"}),
    );
    let read = |e: &Editor, name: &str| {
        ask(
            e,
            "item.channel",
            json!({"item": item, "name": name, "value": "?"}),
        )
    };
    assert_eq!(read(&e, "meta"), "paving/stone A");
    run(
        &mut e,
        "operandi.rig.userChannelAdd",
        json!({"item": item, "name": "lod", "type": "float", "default": 2.5}),
    );
    assert_eq!(read(&e, "lod"), "2.5");
    let state: Value =
        serde_json::from_str(&ask(&e, "operandi.channel.state", json!({"item": item}))).unwrap();
    let value = |name: &str| {
        state
            .as_array()
            .unwrap()
            .iter()
            .find(|c| {
                c["channel"]
                    .as_str()
                    .unwrap()
                    .ends_with(&format!(":{name}"))
            })
            .unwrap_or_else(|| panic!("no {name} in {state}"))["value"]
            .clone()
    };
    assert_eq!(value("meta"), json!("paving/stone A"));
    assert_eq!(value("lod"), json!(2.5));
}
