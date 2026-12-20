//! Node graph 5.1 (#1409): the Tool Presets panel's lines and user presets
//! (tool_presets_panel.rs, core tool_preset_user.rs). The user table is
//! the app's, shared by every test, so each test uses its own preset.
use crate::tests::box_app;
use operandi_core::tool_preset;
use operandi_core::tool_preset_user as user;

/// Duplicates factory row `id` through the panel's line; the copy's id.
fn duplicate(a: &mut crate::Operandi, id: &str) -> String {
    a.execute(&format!("operandi.toolPreset.duplicate preset:{id}"));
    a.tool_presets
        .selected
        .clone()
        .expect("the copy is selected")
}

#[test]
fn ng294_duplicate_makes_an_editable_copy_that_starts_like_the_original() {
    let mut a = box_app();
    let id = duplicate(&mut a, "Flex");
    assert!(user::is_user(&id), "{}", a.status);
    let copy = tool_preset::row(&id).unwrap();
    assert_eq!(copy.label, "Flex Copy");
    assert_eq!(copy.layers, tool_preset::row("Flex").unwrap().layers);
    a.execute(&format!("tool.set {id} on"));
    assert_eq!(
        a.editor.live_tool_label(),
        Some("Flex Copy"),
        "{}",
        a.status
    );
    a.execute(&format!("operandi.toolPreset.delete preset:{id}"));
    assert!(!user::is_user(&id));
}

#[test]
fn ng294_save_replaces_the_row_and_refuses_one_that_doesnt_check() {
    let mut a = box_app();
    let id = duplicate(&mut a, "xfrm.shear");
    let mut table = user::source(&id).unwrap();
    table.insert("label".into(), "My Shear Test".into());
    let json = serde_json::to_string(&table).unwrap();
    a.execute(&format!("operandi.toolPreset.save preset:{id} row:{json}"));
    assert_eq!(
        tool_preset::row(&id).unwrap().label,
        "My Shear Test",
        "{}",
        a.status
    );
    // Two falloff layers: one layer per slot.
    let mut bad = table.clone();
    let layer = bad["layers"].as_array().unwrap()[0].clone();
    bad["layers"].as_array_mut().unwrap().push(layer);
    let json = serde_json::to_string(&bad).unwrap();
    a.execute(&format!("operandi.toolPreset.save preset:{id} row:{json}"));
    assert!(a.status.contains("one layer per slot"), "{}", a.status);
    assert_eq!(tool_preset::row(&id).unwrap().layers.len(), 1);
    // A label another preset has.
    table.insert("label".into(), "Soft Move".into());
    let json = serde_json::to_string(&table).unwrap();
    a.execute(&format!("operandi.toolPreset.save preset:{id} row:{json}"));
    assert!(a.status.contains("already names"), "{}", a.status);
    a.execute(&format!("operandi.toolPreset.delete preset:{id}"));
}

#[test]
fn ng83_factory_presets_are_read_only() {
    let mut a = box_app();
    a.execute("operandi.toolPreset.delete preset:Flex");
    assert!(a.status.contains("read only"), "{}", a.status);
    let json = serde_json::to_string(&user::source("Flex").unwrap()).unwrap();
    a.execute(&format!("operandi.toolPreset.save preset:Flex row:{json}"));
    assert!(a.status.contains("read only"), "{}", a.status);
}

#[test]
fn ng294_the_user_file_keeps_the_rows_as_written() {
    let mut a = box_app();
    let id = duplicate(&mut a, "xfrm.magnet");
    let text = user::file_text();
    assert!(text.contains(&format!("id = \"{id}\"")), "{text}");
    assert!(text.contains("label = \"Soft Move Copy\""), "{text}");
    assert!(
        text.contains("at_tool = true"),
        "the layer as written: {text}"
    );
    a.execute(&format!("operandi.toolPreset.delete preset:{id}"));
}

#[test]
fn the_user_presets_file_is_in_the_data_folder() {
    let a = box_app();
    assert!(
        a.environment
            .paths()
            .tool_presets()
            .ends_with(super::tool_presets_panel::FILE)
    );
}
