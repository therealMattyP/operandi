//! `operandi.on` end to end: a kit that listens hears about what the
//! person, its own jobs and the app do, and can only read while it does.
use super::kit_state_changes::STATE_KINDS;
use super::kit_tutorial_tests::{
    KitApp, app_with_kit, kit_table_and_python_turns, run_python, temp,
};
use crate::*;
use serde_json::{Value, json};
use std::path::Path;

fn app(tag: &str) -> KitApp {
    let kit = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kits/hears_kit");
    app_with_kit("hears_kit", tag, &kit)
}

/// Draws a frame, runs what it brings, and reads (and empties) the kit's
/// list `name`.
fn heard(a: &mut Operandi, name: &str) -> Vec<Value> {
    a.python_frame(&Context::default());
    run_python(a);
    a.execute(&format!(
        "operandi.python.run code:{{import json, hears_kit; \
         print(json.dumps(hears_kit.{name})); hears_kit.{name}.clear()}}"
    ));
    run_python(a);
    let last = a.python.last.as_ref().expect("the script ran");
    assert!(last.ok, "{:?}", last.error);
    serde_json::from_str(last.output.trim()).unwrap()
}

fn causes(events: &[Value], kind: &str) -> Vec<String> {
    let of_kind = events.iter().filter(|e| e["kind"] == kind);
    of_kind
        .map(|e| e["cause"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_kit_hears_of_edits_and_tells_its_own_from_the_persons() {
    let _turns = kit_table_and_python_turns();
    let mut a = app("hears-edits");
    heard(&mut a, "heard");
    let steps = a.editor.history.undo.len();
    a.execute("mesh.new name:Mine");
    let events = heard(&mut a, "heard");
    assert_eq!(causes(&events, "item_added"), ["edit"]);
    let refused = heard(&mut a, "refused");
    assert_eq!(refused.len(), 1);
    assert!(refused[0].as_str().unwrap().contains("operandi.post"));
    // Hearing about a change is not a step of its own.
    assert_eq!(a.editor.history.undo.len(), steps + 1);

    a.execute("app.undo");
    let events = heard(&mut a, "heard");
    assert_eq!(causes(&events, "item_removed"), ["undo"]);

    a.execute("hears_kit.make");
    let events = heard(&mut a, "heard");
    assert_eq!(causes(&events, "item_added"), ["kit:hears_kit"]);
}

#[test]
fn a_kit_hears_of_saving_another_scene_and_less_when_it_closes_a_listener() {
    let _turns = kit_table_and_python_turns();
    let mut a = app("hears-files");
    heard(&mut a, "heard");
    let path = temp("hears-files-scene").join("saved.opscene");
    assert!(a.save(path.clone()), "{}", a.status);
    let events = heard(&mut a, "heard");
    let saved: Vec<_> = events
        .iter()
        .filter(|e| e["kind"] == "scene_saved")
        .collect();
    assert_eq!(saved.len(), 1, "{events:?}");
    assert_eq!(saved[0]["path"], json!(path));

    a.execute("hears_kit.listenFewer");
    run_python(&mut a);
    heard(&mut a, "heard");
    a.execute("mesh.new name:Unheard");
    a.python_frame(&Context::default());
    assert!(heard(&mut a, "heard").is_empty());
    a.editor.scene.items[0].name = "Heard".into();
    let events = heard(&mut a, "heard");
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["items"][0]["what"], json!(["name"]));
}

#[test]
fn a_kit_that_is_off_hears_nothing_and_costs_no_looking() {
    let _turns = kit_table_and_python_turns();
    let mut a = app("hears-off");
    assert!(
        a.kit_listens("another_kit", &["item_added".into()])
            .is_err()
    );
    assert!(a.kit_listens("hears_kit", &["weather".into()]).is_err());
    a.execute("operandi.kit.disable id:hears_kit");
    run_python(&mut a);
    a.execute("mesh.new");
    a.kits_look(None, true);
    assert!(a.kit_pythons.changes.take("hears_kit").is_empty());
}

#[test]
fn a_kit_hears_when_its_own_settings_change_and_who_changed_them() {
    let _turns = kit_table_and_python_turns();
    let mut a = app("hears-settings");
    heard(&mut a, "heard");
    let told = |a: &mut Operandi| -> Vec<(Value, Value)> {
        let events = heard(a, "heard");
        let of_kind = events.iter().filter(|e| e["kind"] == "settings_changed");
        of_kind
            .map(|e| (e["keys"].clone(), e["cause"].clone()))
            .collect()
    };
    a.execute("pref.value kit.hears_kit.speed value:7");
    assert_eq!(told(&mut a), [(json!(["speed"]), json!("edit"))]);
    // The value it already has is no change.
    a.execute("pref.value kit.hears_kit.speed value:7");
    assert_eq!(told(&mut a), []);

    a.execute("hears_kit.keep");
    run_python(&mut a);
    let own = (json!(["mine", "speed"]), json!("kit:hears_kit"));
    assert_eq!(told(&mut a), [own]);

    a.reset_kit_settings("hears_kit").unwrap();
    assert_eq!(told(&mut a), [(json!(["speed"]), json!("edit"))]);
    a.reset_kit_settings("hears_kit").unwrap();
    assert_eq!(told(&mut a), []);
}

#[test]
fn a_kit_hears_when_state_it_can_only_ask_for_changes() {
    let _turns = kit_table_and_python_turns();
    let mut a = app("hears-state");
    heard(&mut a, "heard");
    a.kit_listens(
        "hears_kit",
        &STATE_KINDS
            .iter()
            .map(|k| k.to_string())
            .collect::<Vec<_>>(),
    )
    .unwrap();
    // How things are when it starts listening is not news.
    a.kits_look(None, true);
    assert!(a.kit_pythons.changes.take("hears_kit").is_empty());

    for (line, kind) in [
        ("symmetry.set x", "symmetry_changed"),
        ("Action Center Origin", "action_center_changed"),
        ("Snapping Toggle", "snapping_changed"),
        ("tool.set falloff.element on", "falloff_changed"),
        (
            "pref.value color.viewport.colored_wire value:#ff0000",
            "preferences_changed",
        ),
        ("mesh.new name:More", "history_changed"),
    ] {
        a.execute(line);
        // A drag in progress holds them back.
        a.kits_look(None, false);
        let held = a.kit_pythons.changes.take("hears_kit");
        assert!(held.iter().all(|e| e["kind"] != kind), "{line}: {held:?}");
        a.kits_look(None, true);
        let events = a.kit_pythons.changes.take("hears_kit");
        assert_eq!(causes(&events, kind), ["edit"], "{line}: {}", a.status);
    }
    // Nothing moved, so nothing is told.
    a.kits_look(None, true);
    assert!(a.kit_pythons.changes.take("hears_kit").is_empty());

    a.kit_listens("hears_kit", &["item_added".into()]).unwrap();
    assert!(a.kit_pythons.changes.states.is_empty());
}
