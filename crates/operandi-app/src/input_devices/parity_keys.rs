//! The reference's missing default keys (key defaults spec v1,
//! 2026-12-02, KD-01..05), and how a saved Input Map takes them.
//!
//! The Input Map file holds every action with its chord, so a map saved
//! before these keys existed says "" for the actions that had no key then
//! (Mirror, Radial Sweep, Edge Weight) and lacks the new actions
//! altogether. [`migrate`] gives such a map the new keys, except where the
//! map already uses the chord for something that can apply at the same
//! time: that action keeps it and the new one starts unassigned (the rule
//! the earlier additions follow in `input::load_bindings`). That rule
//! applies to any saved map that lacks an [`ADDED`] action, so the KD-03..05
//! keys reach maps saved after KD-01 too. A map saved after KD-01 names
//! [`SAVED_AFTER`], so a [`NEWLY_BOUND`] key its owner cleared on purpose
//! stays cleared.
use crate::input_devices::input::{chord, contexts_overlap, matches_chord};
use std::collections::BTreeMap;

/// A new action every map saved after this change names.
const SAVED_AFTER: &str = "Polygon Bevel";

/// Actions that existed without a key and have one now.
/// (Shift+W moved from Vertex Map Set Value to Edge Weight, SW-01.)
const NEWLY_BOUND: &[&str] = &["Mirror", "Radial Sweep", "Edge Weight"];

/// Actions added with their keys (KD-01..05, WP-71).
const ADDED: &[&str] = &[
    "Polygon Bevel",
    "Soft Drag",
    "Make Closed Curve",
    "Make Open Curve",
    "Items: Duplicate Hierarchy",
    "Items: Duplicate",
    "Items: Frame Selection",
    "Action Center Selection Center Auto Axis",
    "Action Center Pivot",
    "Action Center Screen",
    "Action Center Pivot Center Parent Axis",
    "Action Center Local",
    "Action Center Element",
    // KD-03..05: added with their commands.
    "Parent in Place",
    "Unparent in Place",
    "Parent",
    "Unparent",
    "Add Locator",
    "Select Item Channels",
    "Select Animated Items",
    "Smaller Handles",
    "Larger Handles",
    "Toggle Handle Style",
    "Toggle Handles",
    "Repeat Last Command",
    "Repeat Last Edit",
    // WP-71: leave any customized shortcut in place.
    "Align Work Plane to Geometry",
    "Align Work Plane to Selection",
    "Align Work Plane to View",
    "Reset Work Plane",
    "Walk Work Plane Out",
    "Walk Work Plane In",
    "Rotate Work Plane X",
    "Rotate Work Plane Z",
    "Offset Work Plane to Surface",
    // #1204: F7.
    "Graph Editor",
];

/// Give a map saved before these keys existed (`stored`) the new factory
/// keys in `bindings` where it can; see the module comment.
pub(crate) fn migrate(
    stored: &mut BTreeMap<String, String>,
    bindings: &mut BTreeMap<String, String>,
) {
    if stored.is_empty() {
        return;
    }
    // Any saved map: a new action it doesn't name yet starts unassigned
    // where the map already uses its chord.
    for &action in ADDED {
        if stored.contains_key(action) {
            continue;
        }
        if let Some(default) = bindings.get(action).cloned()
            && chord_taken(stored, action, &default)
        {
            bindings.insert(action.into(), String::new());
        }
    }
    crate::input_devices::new_defaults::migrate_version_1(stored, bindings);
    if stored.contains_key(SAVED_AFTER) {
        return;
    }
    // Saved before KD-01: its "" for these was only the old default.
    for &action in NEWLY_BOUND {
        let Some(default) = bindings.get(action).cloned() else {
            continue;
        };
        if chord_taken(stored, action, &default) {
            // The saved map's own use wins; a saved "" stays as it is.
            bindings.insert(action.into(), String::new());
        } else if stored.get(action).is_some_and(String::is_empty) {
            stored.remove(action);
        }
    }
}

/// Whether another action in `stored` uses `default`'s chord where both
/// can apply at once.
pub(crate) fn chord_taken(stored: &BTreeMap<String, String>, action: &str, default: &str) -> bool {
    let Some((mods, key)) = chord(default) else {
        return false;
    };
    let keypad = default.contains("Numpad");
    let factory = crate::input_devices::input::default_bindings();
    stored.iter().any(|(other, binding)| {
        other != action
            // A key left at its factory chord shares it with the newcomer
            // the way the factory map does (a panel key beside a global
            // one, IM-22), so it isn't the owner's own use of the chord.
            && factory.get(other) != Some(binding)
            && contexts_overlap(other, action)
            && binding.contains("Numpad") == keypad
            && matches_chord(binding, key, mods)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_devices::input;
    use operandi_core::Mode;

    fn factory(action: &str) -> String {
        input::default_bindings()[action].clone()
    }

    #[test]
    fn the_factory_map_has_every_new_key() {
        for (action, chord) in [
            ("Polygon Bevel", "Shift+B"),
            ("Mirror", "Shift+V"),
            ("Radial Sweep", "Shift+L"),
            ("Soft Drag", "Ctrl+T"),
            ("Make Closed Curve", "Ctrl+P"),
            ("Make Open Curve", "Shift+O"),
            ("Edge Weight", "Shift+W"),
            ("Items: Duplicate Hierarchy", "Ctrl+D"),
            ("Items: Duplicate", "Ctrl+Alt+D"),
            ("Items: Frame Selection", "F"),
            ("Action Center Selection Center Auto Axis", "Alt+D"),
            ("Action Center Pivot", "Alt+E"),
            ("Action Center Screen", "Alt+F"),
            ("Action Center Pivot Center Parent Axis", "Alt+G"),
            ("Action Center Local", "Alt+X"),
            ("Action Center Element", "Alt+Z"),
            ("Parent in Place", "P"),
            ("Unparent in Place", "Shift+P"),
            ("Parent", "Ctrl+P"),
            ("Unparent", "Ctrl+Shift+P"),
            ("Add Locator", "L"),
            ("Select Item Channels", "Z"),
            ("Select Animated Items", "Shift+Z"),
            ("Smaller Handles", "Minus"),
            ("Larger Handles", "Equals"),
            ("Toggle Handle Style", "0"),
            ("Toggle Handles", "Ctrl+0"),
            ("Repeat Last Command", "Alt+R"),
            ("Repeat Last Edit", "Ctrl+R"),
            ("Graph Editor", "F7"),
        ] {
            assert_eq!(factory(action), chord, "{action}");
        }
        assert!(input::bindings_valid(&input::default_bindings()));
        // Every action this module names is in the factory map.
        for action in NEWLY_BOUND.iter().chain(ADDED) {
            assert!(!factory(action).is_empty(), "{action}");
        }
    }

    #[test]
    fn shared_chords_split_by_mode() {
        let on = |action, mode, live| input::available(action, mode, live);
        // Ctrl+D: reset the live tool, or duplicate items in Items mode.
        assert!(on("Items: Duplicate Hierarchy", Mode::Item, false));
        assert!(!on("Items: Duplicate Hierarchy", Mode::Polygon, false));
        assert!(!on("Items: Duplicate Hierarchy", Mode::Item, true));
        assert!(on("Reset Tool Attributes", Mode::Item, true));
        assert!(on("Reset Tool Attributes", Mode::Polygon, false));
        assert!(!on("Reset Tool Attributes", Mode::Item, false));
        // Shift+W: Edge Weight in components, Key Position in Items mode.
        assert!(on("Edge Weight", Mode::Polygon, false));
        assert!(on("Edge Weight", Mode::Vertex, false));
        assert!(!on("Edge Weight", Mode::Item, false));
        assert!(!contexts_overlap("Edge Weight", "Key Position"));
        // F: Flip in Polygon mode, framing in Items mode.
        assert!(!contexts_overlap("Items: Frame Selection", "Flip"));
        // Ctrl+P makes a curve only in component modes, and parents only
        // in Items mode; P, L and Z keep their component meanings.
        assert!(!on("Make Closed Curve", Mode::Item, false));
        assert!(!contexts_overlap("Make Closed Curve", "Parent"));
        assert!(!contexts_overlap("Make", "Parent in Place"));
        assert!(!contexts_overlap("Loop", "Add Locator"));
        assert!(!contexts_overlap("Extend", "Select Item Channels"));
        assert!(on("Parent in Place", Mode::Item, false));
        assert!(!on("Parent in Place", Mode::Item, true));
    }

    /// A fresh path for test `name`'s input map file.
    fn map_path(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "operandi-parity-keys-{name}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("input_map.json")
    }

    fn saved(name: &str, pairs: &[(&str, &str)]) -> std::path::PathBuf {
        let path = map_path(name);
        let mut map = input::default_bindings();
        // The map as it was saved before these keys existed.
        for action in ADDED {
            map.remove(*action);
        }
        for action in NEWLY_BOUND {
            map.insert((*action).into(), String::new());
        }
        for (action, chord) in pairs {
            map.insert((*action).into(), (*chord).into());
        }
        std::fs::write(&path, serde_json::to_vec(&map).unwrap()).unwrap();
        path
    }

    #[test]
    fn an_old_saved_map_takes_the_new_keys() {
        let path = saved("old", &[]);
        let map = input::load_bindings(&path);
        for action in NEWLY_BOUND.iter().chain(ADDED) {
            assert_eq!(map[*action], factory(action), "{action}");
        }
        assert!(input::bindings_valid(&map));
    }

    #[test]
    fn a_saved_map_using_a_new_chord_keeps_it() {
        for (owner, chord, newcomer) in [
            ("Clone", "Shift+V", "Mirror"),
            ("Array", "Shift+L", "Radial Sweep"),
            ("Flare", "Ctrl+T", "Soft Drag"),
            ("Twist Bevel", "Shift+B", "Polygon Bevel"),
            ("Freeze", "Ctrl+P", "Make Closed Curve"),
            ("Freeze", "Shift+O", "Make Open Curve"),
            ("Edge Relax", "Alt+E", "Action Center Pivot"),
            ("Boolean", "Alt+Z", "Action Center Element"),
            ("Freeze", "Home", "Align Work Plane to Geometry"),
            ("Freeze", "Alt+O", "Offset Work Plane to Surface"),
        ] {
            let path = saved(newcomer, &[(owner, chord)]);
            let map = input::load_bindings(&path);
            assert_eq!(map[owner], chord, "{owner}");
            assert_eq!(map[newcomer], "", "{newcomer}");
            assert!(input::bindings_valid(&map), "{newcomer}");
        }
    }

    #[test]
    fn a_map_saved_after_the_first_keys_takes_the_later_ones() {
        let later = &ADDED[ADDED.iter().position(|a| *a == "Parent in Place").unwrap()..];
        let path = map_path("later");
        let mut map = input::default_bindings();
        for action in later {
            map.remove(*action);
        }
        // Its owner gave Shift+Z to something that applies in Items mode.
        map.insert("Freeze".into(), "Shift+Z".into());
        std::fs::write(&path, serde_json::to_vec(&map).unwrap()).unwrap();
        let loaded = input::load_bindings(&path);
        assert_eq!(loaded["Freeze"], "Shift+Z");
        assert_eq!(loaded["Select Animated Items"], "");
        for action in later.iter().filter(|a| **a != "Select Animated Items") {
            assert_eq!(loaded[*action], factory(action), "{action}");
        }
        assert!(input::bindings_valid(&loaded));
    }

    #[test]
    fn the_shipped_ctrl_d_and_shift_w_never_block_the_items_keys() {
        // Every old map has Cmd+D on Reset Tool Attributes and Shift+W on
        // Key Position; neither applies where the new keys do. The old
        // factory Cmd+D moves to the real Control key (#1990).
        let path = saved(
            "shipped",
            &[
                ("Reset Tool Attributes", "Cmd+D"),
                ("Items: Duplicate Hierarchy", "Cmd+D"),
            ],
        );
        let map = input::load_bindings(&path);
        assert_eq!(map["Reset Tool Attributes"], "Ctrl+D");
        assert_eq!(map["Items: Duplicate Hierarchy"], "Ctrl+D");
        assert_eq!(map["Key Position"], "Shift+W");
        assert_eq!(map["Edge Weight"], "Shift+W");
        assert_eq!(map["Vertex Map Set Value"], "");
    }

    #[test]
    fn a_reset_key_of_the_users_own_survives_the_ctrl_d_move() {
        // #1990: only the old factory Cmd+D moves; a chosen key stays.
        let path = saved("own-reset", &[("Reset Tool Attributes", "Shift+F9")]);
        let map = input::load_bindings(&path);
        assert_eq!(map["Reset Tool Attributes"], "Shift+F9");
        assert_eq!(map["Items: Duplicate Hierarchy"], "Ctrl+D");
    }

    #[test]
    fn a_key_cleared_after_this_change_stays_cleared() {
        let path = map_path("cleared");
        let mut map = input::default_bindings();
        map.insert("Mirror".into(), String::new());
        map.insert("Action Center Pivot".into(), String::new());
        std::fs::write(&path, serde_json::to_vec(&map).unwrap()).unwrap();
        let loaded = input::load_bindings(&path);
        assert_eq!(loaded["Mirror"], "");
        assert_eq!(loaded["Action Center Pivot"], "");
        assert_eq!(loaded["Radial Sweep"], "Shift+L");
    }

    #[test]
    fn no_saved_map_is_the_factory_map() {
        let map = input::load_bindings(&map_path("missing").with_file_name("none.json"));
        assert_eq!(map, input::default_bindings());
    }

    /// A box mesh, as the other app tests start.
    fn app() -> crate::Operandi {
        let mut a = crate::Operandi::empty();
        a.run(crate::Command::NewMesh);
        a.editor.scene.active_mut().unwrap().mesh =
            operandi_core::Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 1)
                .unwrap()
                .into();
        a
    }

    #[test]
    fn every_new_key_action_runs() {
        use operandi_core::Tool;
        let live = |a: &crate::Operandi| a.editor.session.live.as_ref().map(|l| l.tool);
        // Shift+B: the polygon Bevel, from Edge mode too.
        let mut a = app();
        a.run(crate::Command::Mode(Mode::Edge));
        a.execute("Polygon Bevel");
        assert_eq!(live(&a), Some(Tool::Bevel), "{}", a.status);
        // Ctrl+P / Shift+O: a curve through the selected points.
        for (action, closed) in [("Make Closed Curve", true), ("Make Open Curve", false)] {
            let mut a = app();
            a.run(crate::Command::Mode(Mode::Vertex));
            a.execute("Select All");
            let before = a.editor.scene.active().unwrap().mesh.faces.len();
            a.execute(action);
            assert!(a.last_failure.is_none(), "{action}: {}", a.status);
            let mesh = &a.editor.scene.active().unwrap().mesh;
            assert_eq!(mesh.faces.len(), before + 1, "{action} ({closed})");
        }
        // Ctrl+D / Ctrl+Alt+D in Items mode.
        for action in ["Items: Duplicate Hierarchy", "Items: Duplicate"] {
            let mut a = app();
            a.run(crate::Command::Mode(Mode::Item));
            let before = a.editor.scene.items.len();
            a.execute(action);
            assert!(a.last_failure.is_none(), "{action}: {}", a.status);
            assert_eq!(a.editor.scene.items.len(), before + 1, "{action}");
        }
        // Alt+D/E/F/G/X/Z: each picks its Action Center, as the menu does.
        for (action, line) in [
            (
                "Action Center Selection Center Auto Axis",
                "action center selection center auto axis",
            ),
            ("Action Center Pivot", "action center pivot"),
            ("Action Center Screen", "action center screen"),
            (
                "Action Center Pivot Center Parent Axis",
                "action center pivot center parent axis",
            ),
            ("Action Center Local", "action center local"),
            ("Action Center Element", "action center element"),
        ] {
            let mut by_key = app();
            by_key.execute(action);
            assert!(by_key.last_failure.is_none(), "{action}: {}", by_key.status);
            let mut by_menu = app();
            by_menu.execute(line);
            assert_eq!(
                by_key.editor.action_context, by_menu.editor.action_context,
                "{action}"
            );
            assert_ne!(
                by_key.editor.action_context,
                app().editor.action_context,
                "{action} changed nothing"
            );
        }
        // Shift+V, Shift+L, Ctrl+T, Shift+W start their tools.
        for action in ["Mirror", "Radial Sweep", "Soft Drag"] {
            let mut a = app();
            a.run(crate::Command::Mode(Mode::Polygon));
            a.execute(action);
            assert!(a.last_failure.is_none(), "{action}: {}", a.status);
            assert!(
                a.editor.session.live.is_some() || a.editor_tool_active(),
                "{action}: {}",
                a.status
            );
        }
        // Shift+W starts Edge Weight (SW-01).
        let mut a = app();
        a.run(crate::Command::Mode(Mode::Edge));
        a.execute("Edge Weight");
        assert!(a.last_failure.is_none(), "{}", a.status);
        assert_eq!(
            a.editor.session.live.as_ref().map(|l| l.tool),
            Some(operandi_core::Tool::EdgeCrease)
        );
        // F in Items mode frames without complaint.
        let mut a = app();
        a.run(crate::Command::Mode(Mode::Item));
        a.execute("Items: Frame Selection");
        assert!(a.last_failure.is_none(), "{}", a.status);
    }
}
