//! input-map.json saved as a diff from the factory keys (G4, IM-40/41).
use crate::input_devices::input;
use crate::input_devices::keymap::{Binding, Panel, Scope, When, default_extra_keys};
use crate::input_devices::keymap_file::{self, KeymapFile, Keys, VERSION};

fn factory() -> keymap_file::Actions {
    input::default_bindings()
}

fn keys(actions: keymap_file::Actions) -> Keys {
    Keys {
        actions,
        extras: default_extra_keys(),
        modifiers: vec![],
    }
}

/// A scratch file in the temp folder.
fn temp_file(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "operandi-keymap-file-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("input-map.json")
}

#[test]
fn the_factory_map_saves_as_an_empty_diff() {
    let file = keymap_file::diff(&Keys::factory());
    assert_eq!(file.version, VERSION);
    assert_eq!(
        file,
        KeymapFile {
            version: VERSION,
            edition: crate::input_devices::new_defaults::EDITION,
            ..Default::default()
        }
    );
}

#[test]
fn only_changes_are_saved_and_they_load_back() {
    let mut mine = factory();
    mine.insert("Move".into(), "Ctrl+Alt+Shift+M".into());
    mine.insert("Rotate".into(), String::new());
    mine.insert("Freeze".into(), "Ctrl+Shift+F".into());
    let file = keymap_file::diff(&keys(mine.clone()));
    // Move moved (removed + added), Rotate cleared, Freeze gained a key.
    assert_eq!(file.bindings.len(), 2, "{:?}", file.bindings);
    assert_eq!(file.removed.len(), 2, "{:?}", file.removed);
    let path = temp_file("round-trip");
    std::fs::write(&path, keymap_file::to_json(&keys(mine.clone())).unwrap()).unwrap();
    assert_eq!(input::load_bindings(&path), mine);
    // The file says only that much.
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("\"Scale\""), "{text}");
}

#[test]
fn a_new_factory_key_arrives_unless_the_users_key_has_its_chord() {
    // A file saved before "Select Item Channels" had Z: nothing about it,
    // so the factory Z simply arrives.
    let empty = KeymapFile {
        version: VERSION,
        ..Default::default()
    };
    assert_eq!(
        keymap_file::apply(&empty).actions["Select Item Channels"],
        "Z"
    );
    // The user's own Z on another Items-mode key would clash with it:
    // the user's key keeps Z and the factory key starts unassigned.
    let mut mine = factory();
    mine.remove("Select Item Channels");
    mine.insert("Parent".into(), "Z".into());
    let loaded = keymap_file::apply(&keymap_file::diff(&keys(mine))).actions;
    assert_eq!(loaded["Parent"], "Z");
    assert_eq!(loaded["Select Item Channels"], "");
    assert!(input::bindings_valid(&loaded));
    // A Z that works everywhere is less specific: both stay, and Items
    // mode's Z wins in Items mode (IM-22).
    let mut mine = factory();
    mine.insert("Freeze".into(), "Z".into());
    let loaded = keymap_file::apply(&keymap_file::diff(&keys(mine))).actions;
    assert_eq!(loaded["Freeze"], "Z");
    assert_eq!(loaded["Select Item Channels"], "Z");
}

#[test]
fn version_1_maps_still_load_and_damaged_files_are_the_factory_map() {
    let path = temp_file("v1");
    let mut old = factory();
    old.insert("Move".into(), "Shift+W".into());
    std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
    assert_eq!(input::load_bindings(&path)["Move"], "Shift+W");
    std::fs::write(&path, b"{ not json").unwrap();
    assert_eq!(input::load_bindings(&path), factory());
}

#[test]
fn a_clash_the_user_kept_survives_a_reload() {
    // Jason 2026-12-04, "warn and keep both": Move on R next to Scale's R.
    let mut mine = factory();
    mine.insert("Move".into(), "R".into());
    let file = keymap_file::diff(&keys(mine.clone()));
    assert_eq!(file.kept, vec![Binding::row("Scale", "R")]);
    assert_eq!(keymap_file::apply(&file).actions, mine);
}

#[test]
fn extra_keys_save_as_a_diff_and_load_back() {
    let mut mine = Keys::factory();
    // Take away the factory's Items list L, add a second Undo key over
    // the views in Polygons mode.
    mine.extras.clear();
    let undo = Binding {
        chord: "Ctrl+Alt+Shift+U".into(),
        command: "Undo".into(),
        scope: Scope {
            panel: Panel::View,
            when: When::from_parts([false, false, true, false], true, true),
            ..Scope::default()
        },
    };
    mine.extras.push(undo.clone());
    let file = keymap_file::diff(&mine);
    assert_eq!(file.extras, vec![undo]);
    assert_eq!(file.extras_removed, default_extra_keys());
    assert!(file.bindings.is_empty() && file.removed.is_empty());
    let path = temp_file("extras");
    std::fs::write(&path, keymap_file::to_json(&mine).unwrap()).unwrap();
    assert_eq!(input::load_keys(&path), mine);
    // A version 1 map has the factory's extra keys.
    std::fs::write(&path, serde_json::to_vec(&factory()).unwrap()).unwrap();
    assert_eq!(input::load_keys(&path).extras, default_extra_keys());
}
