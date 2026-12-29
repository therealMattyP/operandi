//! A key the user set wins over a factory key added later (2026-12-22).
use crate::input_devices::input;
use crate::input_devices::keymap::{Binding, Scope, default_extra_keys};
use crate::input_devices::keymap_file::{self, KeymapFile, Keys, VERSION};
use crate::input_devices::new_defaults::EDITION;

/// A file saved before editions existed, with these rows changed.
fn old_file(rows: &[(&str, &str)]) -> KeymapFile {
    KeymapFile {
        version: VERSION,
        bindings: rows.iter().map(|(a, c)| Binding::row(a, c)).collect(),
        ..Default::default()
    }
}

fn extra<'a>(keys: &'a Keys, chord: &str) -> Option<&'a Binding> {
    keys.extras.iter().find(|b| b.chord == chord)
}

#[test]
fn an_old_file_takes_every_new_key() {
    let keys = keymap_file::apply(&old_file(&[("Freeze", "Ctrl+Shift+F")]));
    assert_eq!(keys.actions["Smooth"], "Shift+S");
    assert_eq!(keys.actions["Step Back"], "Comma");
    assert_eq!(keys.actions["Freeze"], "Ctrl+Shift+F");
    assert_eq!(keys.extras, default_extra_keys());
}

#[test]
fn a_key_of_the_users_own_beats_a_more_specific_new_one() {
    // Freeze works everywhere, so by IM-22 alone the component modes'
    // Shift+S and Items mode's comma would win over it.
    for (chord, newcomer) in [
        ("Shift+S", "Smooth"),
        (",", "Step Back"),
        ("Shift+Y", "Key Transforms"),
        ("Numpad8", "Solid View"),
        ("NumpadMultiply", "Toggle Work Plane Display"),
        (";", "Select Through"),
    ] {
        let keys = keymap_file::apply(&old_file(&[("Freeze", chord)]));
        assert_eq!(keys.actions["Freeze"], chord);
        assert_eq!(keys.actions[newcomer], "", "{newcomer}");
    }
    // The main row's 8 isn't the keypad's.
    let keys = keymap_file::apply(&old_file(&[("Freeze", "8")]));
    assert_eq!(keys.actions["Solid View"], "Numpad8");
}

#[test]
fn new_extra_keys_give_way_too() {
    let keys = keymap_file::apply(&old_file(&[("Freeze", "Shift+[")]));
    assert!(extra(&keys, "Shift+[").is_none());
    assert!(extra(&keys, "Shift+F5").is_some());
    // The user's own extra key counts the same.
    let mine = Binding {
        chord: "Shift+F5".into(),
        command: "Undo".into(),
        scope: Scope::default(),
    };
    let mut file = old_file(&[]);
    file.extras.push(mine.clone());
    assert_eq!(
        extra(&keymap_file::apply(&file), "Shift+F5"),
        Some(&mine),
        "only the user's"
    );
}

#[test]
fn a_moved_factory_key_leaves_room_for_nothing_new() {
    // The user moved Zoom In to Shift+S: Smooth stays unassigned, and the
    // choice survives saving and loading again.
    let mut file = old_file(&[("Zoom In", "Shift+S")]);
    file.removed.push(Binding::row("Zoom In", "Period"));
    let keys = keymap_file::apply(&file);
    assert_eq!(keys.actions["Zoom In"], "Shift+S");
    assert_eq!(keys.actions["Smooth"], "");
    let saved = keymap_file::diff(&keys);
    assert_eq!(saved.edition, EDITION);
    assert_eq!(keymap_file::apply(&saved), keys);
}

#[test]
fn a_key_set_after_the_update_follows_the_usual_rules() {
    // Set on purpose next to the new Shift+S: both stay (IM-22, IM-35).
    let mut keys = Keys::factory();
    keys.actions.insert("Freeze".into(), "Shift+S".into());
    let loaded = keymap_file::apply(&keymap_file::diff(&keys));
    assert_eq!(loaded, keys);
}

#[test]
fn version_1_maps_take_the_new_keys_unless_theirs_are_in_the_way() {
    let dir = std::env::temp_dir().join(format!("operandi-new-defaults-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("input-map.json");
    let mut old = input::default_bindings();
    // Saved when these had no key, or didn't exist.
    for action in ["Play/Stop", "Step Back", "Step Forward", "Key Transforms"] {
        old.insert(action.into(), String::new());
    }
    for action in ["Smooth", "Solid View", "Select Through"] {
        old.remove(action);
    }
    old.insert("Freeze".into(), "Shift+S".into());
    old.insert("Clone".into(), "Shift+[".into());
    std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
    let keys = input::load_keys(&path);
    assert_eq!(keys.actions["Play/Stop"], "Slash");
    assert_eq!(keys.actions["Solid View"], "Numpad8");
    assert_eq!(keys.actions["Freeze"], "Shift+S");
    assert_eq!(keys.actions["Smooth"], "");
    assert_eq!(keys.actions["Clone"], "Shift+[");
    assert!(extra(&keys, "Shift+[").is_none());
    assert!(extra(&keys, "Shift+Slash").is_some());
}

#[test]
fn select_next_mode_moves_off_the_windows_menu_key() {
    // #2597: Alt+Shift+Space opens the window menu on Windows.
    const ACTION: &str = "Select Next Mode";
    const NEW: &str = "Ctrl+Shift+Space";
    assert_eq!(keymap_file::apply(&old_file(&[])).actions[ACTION], NEW);
    // The user's own use of the new chord wins.
    let keys = keymap_file::apply(&old_file(&[("Freeze", NEW)]));
    assert_eq!(keys.actions["Freeze"], NEW);
    assert_eq!(keys.actions[ACTION], "");
    // A version 1 map names every key: the old factory one moves, a key
    // the user chose stays.
    let dir = std::env::temp_dir().join(format!("operandi-next-mode-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("input-map.json");
    for (saved, loaded) in [("Alt+Shift+Space", NEW), ("Shift+J", "Shift+J")] {
        let mut old = input::default_bindings();
        old.insert(ACTION.into(), saved.into());
        std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
        assert_eq!(input::load_keys(&path).actions[ACTION], loaded);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
