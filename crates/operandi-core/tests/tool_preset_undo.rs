//! Node graph plan 5.2 (#1732; spec NG-292, NG-296, NG-299): every change
//! to the user tool presets is one undo step, and a preset keeps its
//! exposed values and graph layout. The user preset table is one per
//! process, so the checks run in one test, in order.
use operandi_core::tool_preset_user as user;
use operandi_core::{Command, Editor};

fn fresh() -> Editor {
    user::load_file("").expect("an empty file reads");
    Editor::default()
}

fn label_of(id: &str) -> String {
    user::source(id).unwrap()["label"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn ng299_ng292_user_presets_undo_and_keep_their_graph_data() {
    undo_steps_and_typing_joins_one();
    exposed_values_and_layout_are_kept_and_checked();
}

fn undo_steps_and_typing_joins_one() {
    let mut e = fresh();
    let id = user::duplicate("xfrm.magnet").unwrap();
    assert!(e.record_tool_presets("Duplicate Tool Preset", None, user::placed(&id), None));
    // Typing in the label: each keystroke saves, all one step.
    for label in ["M", "My", "My Magnet"] {
        let before = user::placed(&id);
        let mut t = user::source(&id).unwrap();
        t.insert("label".into(), label.into());
        user::save(&id, t).unwrap();
        e.record_tool_presets("Edit Tool Preset", before, user::placed(&id), Some("label"));
    }
    assert_eq!(label_of(&id), "My Magnet");
    assert_eq!(e.history.undo.len(), 2, "duplicate, then one label step");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(label_of(&id), "Soft Move Copy", "the label is back");
    e.dispatch(Command::Undo).unwrap();
    assert!(user::rows().is_empty(), "the copy is gone");
    e.dispatch(Command::Redo).unwrap();
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(label_of(&id), "My Magnet");
    // Nothing changed: no step.
    let n = e.history.undo.len();
    let same = user::placed(&id);
    assert!(!e.record_tool_presets("Edit Tool Preset", same.clone(), same, None));
    assert_eq!(e.history.undo.len(), n);
}

fn exposed_values_and_layout_are_kept_and_checked() {
    let _e = fresh();
    let id = user::duplicate("xfrm.magnet").unwrap();
    let mut t = user::source(&id).unwrap();
    let mut layout = user::Table::new();
    layout.insert(
        "tool".into(),
        user::Value::Array(vec![10.0.into(), 20.0.into()]),
    );
    t.insert("layout".into(), user::Value::Table(layout));
    t.insert(
        "exposed".into(),
        user::Value::Array(vec!["tool.angle_by_weight".into()]),
    );
    user::save(&id, t.clone()).unwrap();
    let row = user::rows().into_iter().find(|r| r.id == id).unwrap();
    assert_eq!(row.exposed, ["tool.angle_by_weight"]);
    assert_eq!(row.layout["tool"], [10., 20.]);
    // A value of a layer the preset doesn't have is refused.
    t.insert(
        "exposed".into(),
        user::Value::Array(vec!["snapping.radius_px".into()]),
    );
    let err = user::save(&id, t).unwrap_err();
    assert!(err.contains("names no value"), "{err}");
}
