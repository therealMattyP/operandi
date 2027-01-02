//! A tap and a hold of one key are two keys (hold_keys.rs, tap_hold.rs).
use super::drop_hold_tests::{Rig, key_event};
use super::hold_keys::{SHOW_TOOLBOX, SUSPEND, starts_a_tool};
use super::keymap::{Binding, Scope};
use super::keymap_file::{self, KeymapFile, Keys};
use super::tap_hold::HOLD_SECONDS;
use crate::settings::input_map_editor::clashes;
use crate::settings::input_map_extra_keys::NewKey;
use crate::tests::pointer;
use crate::*;

impl Rig {
    /// `keys` on top of the factory map.
    fn with(keys: &[(&str, &str)]) -> Self {
        let mut r = Self::new();
        let mut map = r.a.global_keys.clone();
        for (action, chord) in keys {
            map.actions.insert((*action).into(), (*chord).into());
        }
        r.a.save_global_keys(map).unwrap();
        r.frame(vec![]);
        r
    }
    fn bind(&mut self, chord: &str, command: &str) {
        self.a.execute(&format!(
            "operandi.key.bind key:{chord} command:{{{command}}}"
        ));
        assert!(self.a.status.contains("runs"), "{}", self.a.status);
        self.frame(vec![]);
    }
    fn hold(&mut self, key: Key) {
        self.press(key);
        for _ in 0..(HOLD_SECONDS * 60.) as usize + 3 {
            self.frame(vec![key_event(key, true, true)]);
        }
    }
}

#[test]
fn a_tap_and_a_hold_are_different_keys() {
    use input::{chord, chords_valid, display_chord, matches_chord, same_chord};
    let map = input::default_bindings();
    assert!(chords_valid(&map));
    assert!(clashes(&map, "Drop", "Q").is_empty());
    assert_eq!(clashes(&map, SHOW_TOOLBOX, "Hold+Q"), [SUSPEND]);
    assert!(!same_chord("Q", "Hold+Q"));
    assert!(same_chord("Hold+Q", "Hold+Q"));
    assert_eq!(chord("Hold+Q"), chord("Q"));
    assert!(!matches_chord("Hold+Q", Key::Q, Modifiers::NONE));
    assert_eq!(display_chord("Hold+Shift+Z"), "Hold Shift+Z");
}

#[test]
fn drop_on_another_key_leaves_the_pause_on_q() {
    let mut r = Rig::with(&[
        ("Drop", "Space"),
        (mini_properties::ACTION, ""),
        (SHOW_TOOLBOX, ""),
    ]);
    r.press(Key::Q);
    assert_eq!(r.tool(), None, "nothing on the tap: at once");
    r.release(Key::Q);
    assert_eq!(r.tool(), Some(Tool::Move), "also with nothing picked");
    r.press(Key::Q);
    r.click_corner();
    r.release(Key::Q);
    assert_eq!(r.tool(), Some(Tool::Move));
    r.press(Key::Space);
    assert_eq!(r.tool(), None, "no hold on Space: Drop acts on the press");
    r.click_corner();
    r.release(Key::Space);
    assert_eq!(r.tool(), None, "and doesn't pause");
}

#[test]
fn drop_on_space_with_the_toolbox_hold() {
    let mut r = Rig::with(&[("Drop", "Space"), (mini_properties::ACTION, "")]);
    r.press(Key::Space);
    assert_eq!(r.tool(), Some(Tool::Move), "may still be a hold");
    r.release(Key::Space);
    assert_eq!(r.tool(), None);
    r.a.activate(Tool::Move);
    r.frame(vec![]);
    r.hold(Key::Space);
    assert!(r.a.toolbox_held());
    r.release(Key::Space);
    assert!(!r.a.toolbox_held());
    assert_eq!(r.tool(), Some(Tool::Move), "the hold isn't a Drop");
}

#[test]
fn a_command_on_the_tap_waits_for_the_release() {
    let mut r = Rig::with(&[("Drop", ""), ("Edges", "Q")]);
    let mode = |r: &Rig| r.a.editor.scene.selection.mode;
    r.hold(Key::Q);
    assert_eq!(r.tool(), None, "paused");
    r.release(Key::Q);
    assert_eq!(r.tool(), Some(Tool::Move));
    assert_eq!(mode(&r), Mode::Polygon);
    // A click before the hold time is for the selection too.
    r.press(Key::Q);
    assert_eq!(r.tool(), Some(Tool::Move));
    let at = r.corner();
    r.frame(vec![pointer(at, true, Modifiers::NONE)]);
    assert_eq!(r.tool(), None);
    r.frame(vec![pointer(at, false, Modifiers::NONE)]);
    r.release(Key::Q);
    assert_eq!(r.tool(), Some(Tool::Move));
    r.press(Key::Q);
    r.release(Key::Q);
    assert_eq!(mode(&r), Mode::Edge, "a tap");
}

#[test]
fn any_key_can_borrow_a_tool_while_held() {
    let mut r = Rig::new();
    r.a.run(Command::Drop);
    r.bind("Hold+W", "Rotate");
    r.press(Key::W);
    assert_eq!(r.tool(), None, "tap or hold?");
    r.release(Key::W);
    assert_eq!(r.tool(), Some(Tool::Move), "a tap");
    r.hold(Key::W);
    assert_eq!(r.tool(), Some(Tool::Rotate));
    r.release(Key::W);
    assert_eq!(r.tool(), Some(Tool::Move), "the one before is back");
    // A key with nothing else on it borrows at once.
    r.bind("Hold+Ctrl+Shift+F9", "Scale");
    let free_key = |pressed| Event::Key {
        key: Key::F9,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::CTRL | Modifiers::SHIFT,
    };
    r.frame(vec![free_key(true)]);
    assert_eq!(r.tool(), Some(Tool::Scale), "{}", r.a.status);
    r.frame(vec![free_key(false)]);
    r.frame(vec![]);
    assert_eq!(r.tool(), Some(Tool::Move));
}

#[test]
fn key_toggles_off_turns_every_hold_off() {
    let mut r = Rig::new();
    r.bind("Hold+W", "Rotate");
    r.a.run(Command::Drop);
    r.a.input_preferences.key_toggles = false;
    r.press(Key::W);
    assert_eq!(r.tool(), Some(Tool::Move), "on the press");
    r.hold(Key::W);
    assert_eq!(r.tool(), Some(Tool::Move));
}

/// The keys an old file with these rows gives.
fn from_old_file(rows: &[(&str, &str)]) -> Keys {
    let factory = Keys::factory();
    let row = |(action, chord): &(&str, &str)| Binding::row(action, chord);
    let file = KeymapFile {
        version: keymap_file::VERSION,
        edition: super::hold_keys::EDITION - 1,
        removed: rows
            .iter()
            .map(|(action, _)| Binding::row(action, &factory.actions[*action]))
            .filter(|b| !b.chord.is_empty())
            .collect(),
        bindings: rows
            .iter()
            .filter(|(_, c)| !c.is_empty())
            .map(row)
            .collect(),
        ..Default::default()
    };
    keymap_file::apply(&file)
}

#[test]
fn old_key_maps_keep_what_their_holds_did() {
    let mini = mini_properties::ACTION;
    let next = super::space_mode_keys::NEXT_MODE_ACTION;
    for (rows, suspend, toolbox) in [
        (vec![], "Hold+Q", "Hold+Space"),
        (vec![("Move", "K")], "Hold+Q", "Hold+Space"),
        // The pause went with Drop.
        (vec![("Drop", "K")], "Hold+K", "Hold+Space"),
        // Drop back on Space: it paused there, with no toolbox.
        (vec![("Drop", "Space"), (mini, "")], "Hold+Space", ""),
        // Use Space for Modes.
        (
            vec![("Drop", ""), (mini, "Q"), (next, "Space")],
            "Hold+Q",
            "Hold+Space",
        ),
        // Drop cleared for a command of their own.
        (vec![("Drop", ""), ("Bevel", "Q")], "", "Hold+Space"),
        (vec![(mini, ""), ("Bevel", "Space")], "Hold+Q", ""),
    ] {
        let keys = from_old_file(&rows);
        assert_eq!(keys.actions[SUSPEND], suspend, "{rows:?}");
        assert_eq!(keys.actions[SHOW_TOOLBOX], toolbox, "{rows:?}");
        // Saved and read again, they stay, and can then differ from Drop.
        let mut own = keys.clone();
        own.actions.insert(SUSPEND.into(), "Hold+J".into());
        for keys in [keys, own] {
            let bytes = keymap_file::to_json(&keys).unwrap();
            let file = keymap_file::read(&bytes).unwrap();
            assert_eq!(keymap_file::apply(&file), keys, "{rows:?}");
        }
    }
}

#[test]
fn only_tools_offer_while_held() {
    for tool in ["Move", "Edge Bevel", "tool.set TransformMove on"] {
        assert!(starts_a_tool(tool), "{tool}");
    }
    for other in ["Drop", "Undo", "Edges", mini_properties::ACTION] {
        assert!(!starts_a_tool(other), "{other}");
    }
    let mut form = NewKey::new(SUSPEND);
    form.chord = "Shift+Z".into();
    let key = form.binding();
    assert_eq!(key.chord, "Hold+Shift+Z", "always a hold");
    assert_eq!(key.scope, Scope::default());
}

/// Issue #3164: keys of your own for adding to and taking from the
/// selection in the middle of a move. Alt+Z has a tap of its own (Action
/// Center Element), which a click while it is down leaves alone.
#[test]
fn shift_and_alt_holds_pause_the_tool() {
    let mut r = Rig::new();
    for (chord, modifiers) in [("Shift+Z", Modifiers::SHIFT), ("Alt+Z", Modifiers::ALT)] {
        r.bind(chord, SUSPEND);
        let z = |pressed| Event::Key {
            key: Key::Z,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        r.frame(vec![z(true)]);
        let at = r.corner();
        r.frame(vec![pointer(at, true, modifiers)]);
        assert_eq!(r.tool(), None, "{chord}");
        r.frame(vec![pointer(at, false, modifiers)]);
        r.frame(vec![z(false)]);
        r.frame(vec![]);
        assert_eq!(r.tool(), Some(Tool::Move), "{chord}");
    }
}

#[test]
fn the_input_map_finds_holds_by_word_and_by_key() {
    use crate::settings::input_map_editor::{State, visible};
    let find = |search: &str, action: &str, chord: &str| {
        let state = State {
            search: search.into(),
            ..Default::default()
        };
        visible(&state, action, chord)
    };
    assert!(find("hold", SUSPEND, "Hold+Q"));
    assert!(find("Q", SUSPEND, "Hold+Q"));
    assert!(!find("hold", "Drop", "Q"));
}
