//! Hold keys in the Input Map (Jason, 2027-01-02): a tap and a hold of one
//! key are two keys, each set on its own. So a command can sit on a tap of
//! Q and another on a hold of Q, and moving one leaves the other.
//!
//! - In the map's text a hold is the chord with "Hold+" in front
//!   ("Hold+Q"), shown as "Hold Q". It never clashes with the plain key.
//! - Two rows are holds only: [`SUSPEND`] and [`SHOW_TOOLBOX`]. A tool can
//!   have hold keys too, as extra keys: the tool is on while the key is
//!   down, then the one before it comes back.
//! - What a press does is in tap_hold.rs; letting go of a suspended or a
//!   borrowed tool in drop_hold.rs and key_toggles.rs.
use crate::input_devices::input;
use crate::input_devices::keymap::{Binding, KeyMap, Scope};
use crate::input_devices::keymap_file::Keys;
use crate::input_devices::space_mode_keys::NEXT_MODE_ACTION;
use crate::mini_properties;
use std::collections::BTreeSet;

/// The row whose key pauses the tool while it is down (drop_hold.rs).
pub(crate) const SUSPEND: &str = "Suspend Tool";

/// The row whose key shows the Dynamic Toolbox while it is down.
pub(crate) const SHOW_TOOLBOX: &str = "Show Dynamic Toolbox";

/// What a hold's chord starts with.
const PREFIX: &str = "Hold+";

/// The edition of the factory keys (new_defaults.rs) that made holds rows.
pub(crate) const EDITION: u32 = 13;

/// The key a hold's `chord` is on ("Q" of "Hold+Q"); None for a plain key.
pub(crate) fn held_key(chord: &str) -> Option<&str> {
    chord.strip_prefix(PREFIX)
}

/// `chord` without the hold, if it is one.
pub(crate) fn plain(chord: &str) -> &str {
    held_key(chord).unwrap_or(chord)
}

/// `chord` as a hold. No key stays no key.
pub(crate) fn hold_of(chord: &str) -> String {
    if chord.is_empty() {
        return String::new();
    }
    format!("{PREFIX}{}", plain(chord))
}

/// Whether `action` only makes sense while its key is down.
pub(crate) fn hold_only(action: &str) -> bool {
    action == SUSPEND || action == SHOW_TOOLBOX
}

/// `chord` as `action` takes it: a hold for the rows that are holds only.
pub(crate) fn for_action(action: &str, chord: &str) -> String {
    if hold_only(action) {
        hold_of(chord)
    } else {
        chord.to_owned()
    }
}

/// Whether `command` starts a tool, which a hold key can borrow.
pub(crate) fn starts_a_tool(command: &str) -> bool {
    let command = command.trim();
    command.starts_with("tool.set ")
        || operandi_core::Tool::ALL
            .iter()
            .any(|t| t.label().eq_ignore_ascii_case(command))
        || operandi_core::command_registry::TOOL_PHRASES
            .iter()
            .any(|(_, phrase)| phrase.eq_ignore_ascii_case(command))
}

impl KeyMap {
    /// The map's holds, each with its key as a plain chord.
    pub(crate) fn holds(&self) -> KeyMap {
        let bindings = self
            .bindings
            .iter()
            .filter_map(|b| {
                Some(Binding {
                    chord: held_key(&b.chord)?.to_owned(),
                    ..b.clone()
                })
            })
            .collect();
        KeyMap { bindings }
    }
}

/// Keys saved before holds were rows keep doing what they did. The pause
/// was part of Drop's key, so it goes where the user put Drop; the Dynamic
/// Toolbox was on Space only with Mini Properties, Select Next Mode or
/// nothing there. `changed` are the rows the file sets itself.
pub(crate) fn carry_over(keys: &mut Keys, changed: &BTreeSet<String>, seen: u32) {
    if seen >= EDITION {
        return;
    }
    if changed.contains("Drop") && !changed.contains(SUSPEND) {
        let drop = keys.actions.get("Drop").cloned().unwrap_or_default();
        let suspend = if !drop.is_empty() {
            hold_of(&drop)
        } else if runs_only(keys, "Q", &[mini_properties::ACTION]) {
            // "Use Space for Modes" took Drop's key and the pause with it.
            hold_of("Q")
        } else {
            String::new()
        };
        keys.actions.insert(SUSPEND.into(), suspend);
    }
    if !changed.contains(SHOW_TOOLBOX)
        && !runs_only(keys, "Space", &[mini_properties::ACTION, NEXT_MODE_ACTION])
    {
        keys.actions.insert(SHOW_TOOLBOX.into(), String::new());
    }
}

/// Whether `chord` runs nothing app-wide but `allowed`.
fn runs_only(keys: &Keys, chord: &str, allowed: &[&str]) -> bool {
    let rows = keys.actions.iter();
    let extras = keys
        .extras
        .iter()
        .filter(|b| b.scope == Scope::default())
        .map(|b| (&b.command, &b.chord));
    rows.chain(extras)
        .filter(|(_, key)| input::same_chord(key, chord))
        .all(|(command, _)| allowed.contains(&command.as_str()))
}
