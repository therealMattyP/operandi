//! input-map.json as a diff from the factory keys (input-map spec
//! 2026-12-04, G4 / IM-40..41).
//!
//! The file names only what the user changed: `bindings` they added and
//! factory `removed` ones they took away (a changed key is both). The
//! factory keys themselves are data in the app, so a key added in an
//! update simply arrives, unless it would clash with one of the user's
//! own keys (same chord, overlapping scope, equally specific): the user's
//! key keeps it and the newcomer starts unassigned (the rule the old
//! per-key migrations followed, now for every key).
//!
//! A factory key newer than the file gives way to the user's own key even
//! where it is more specific (`new_defaults.rs`).
//!
//! A factory key the user saw clash with one of their keys and kept
//! anyway (Jason 2026-12-04, "warn and keep both", IM-35) is listed under
//! `kept`, so it isn't mistaken for a newcomer.
//!
//! Extra keys (a command's second key, a panel key; IM-32) are saved the
//! same way, under `extras` and `extras_removed`.
//!
//! Custom modifier keys (G13) are saved as one list, `modifiers`, when
//! they differ from the base's.
//!
//! Version 1 files (the whole map, action -> chord) still load through
//! `input::load_bindings`'s migrations; the next save writes version 2.
//!
//! Key map files (G9, IM-42): the same format is what Export Key Map
//! writes and Import Key Map reads, and files in the Key Maps folder load
//! at every start on top of the factory keys (`key_map_files.rs`). So
//! `diff_from` / `apply_onto` take the keys a file is measured against:
//! the factory keys for a shared file, the factory keys plus the Key Maps
//! folder for the user's own input-map.json.
use crate::input_devices::hold_keys;
use crate::input_devices::input;
use crate::input_devices::keymap::{self, Binding};
use crate::input_devices::new_defaults;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The file format this build writes.
pub const VERSION: u32 = 2;

/// An action -> chord map (the Input Map's rows).
pub type Actions = BTreeMap<String, String>;

/// Every key the user has: a chord per Input Map row, and the extra keys.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keys {
    pub actions: Actions,
    pub extras: Vec<Binding>,
    /// Keys the user made into modifiers (G13, IM-06), by name.
    pub modifiers: Vec<String>,
}

impl Keys {
    /// The factory keys.
    pub fn factory() -> Self {
        Self {
            actions: input::default_bindings(),
            extras: keymap::default_extra_keys(),
            modifiers: vec![],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeymapFile {
    pub version: u32,
    /// The edition of the factory keys the file was saved with
    /// (new_defaults.rs): newer ones give way to the user's own keys.
    #[serde(default)]
    pub edition: u32,
    /// Keys the user added (or moved a factory key to).
    #[serde(default)]
    pub bindings: Vec<Binding>,
    /// Factory keys the user took away (IM-41's "(none)").
    #[serde(default)]
    pub removed: Vec<Binding>,
    /// Factory keys kept although one of the user's keys clashes with
    /// them (IM-35).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<Binding>,
    /// Extra keys the user added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras: Vec<Binding>,
    /// Factory extra keys the user took away.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras_removed: Vec<Binding>,
    /// The custom modifier keys (G13), when they differ from the base's.
    /// The whole list: there are only ever a few.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifiers: Option<Vec<String>>,
}

/// Whether the user's key `mine` (row `action`) would take `chord` from
/// the factory row `other`: same chord, and they clash.
fn takes(mine: &str, theirs: &str, other: &str, chord: &str) -> bool {
    !theirs.is_empty() && input::same_chord(theirs, chord) && input::keys_clash(mine, other)
}

/// What `keys` changes from the factory keys.
#[cfg(test)]
pub fn diff(keys: &Keys) -> KeymapFile {
    diff_from(&Keys::factory(), keys)
}

/// What `keys` changes from `base`.
pub fn diff_from(base: &Keys, keys: &Keys) -> KeymapFile {
    let mut file = KeymapFile {
        version: VERSION,
        edition: new_defaults::EDITION,
        ..Default::default()
    };
    let mut changed = vec![];
    for (action, chord) in &keys.actions {
        let default = base.actions.get(action).map(String::as_str).unwrap_or("");
        if chord == default {
            continue;
        }
        changed.push(action);
        if !default.is_empty() {
            file.removed.push(Binding::row(action, default));
        }
        if !chord.is_empty() {
            file.bindings.push(Binding::row(action, chord));
        }
    }
    // An unchanged factory key that clashes with a changed one was kept
    // on purpose (the editor warned).
    for (action, chord) in &keys.actions {
        let unchanged = base.actions.get(action) == Some(chord) && !chord.is_empty();
        if unchanged
            && changed
                .iter()
                .any(|mine| takes(mine, &keys.actions[*mine], action, chord))
        {
            file.kept.push(Binding::row(action, chord));
        }
    }
    file.extras = keys
        .extras
        .iter()
        .filter(|b| !base.extras.contains(b))
        .cloned()
        .collect();
    file.extras_removed = base
        .extras
        .iter()
        .filter(|b| !keys.extras.contains(b))
        .cloned()
        .collect();
    file.modifiers = (keys.modifiers != base.modifiers).then(|| keys.modifiers.clone());
    // A factory action missing from the map (never the case for a map the
    // app made) keeps its factory key.
    file
}

/// The keys `file` makes from today's factory keys.
pub fn apply(file: &KeymapFile) -> Keys {
    apply_onto(Keys::factory(), file)
}

/// The keys `file` makes from `base`: its changes win, and a key of
/// `base` that would clash with one of them starts unassigned.
pub fn apply_onto(base: Keys, file: &KeymapFile) -> Keys {
    let mut actions = base.actions.clone();
    let mut changed = std::collections::BTreeSet::new();
    for gone in &file.removed {
        let action = gone.command.clone();
        if actions.get(&action) == Some(&gone.chord) {
            actions.insert(action.clone(), String::new());
            changed.insert(action);
        }
    }
    for added in &file.bindings {
        let action = added.command.clone();
        actions.insert(action.clone(), added.chord.clone());
        changed.insert(action);
    }
    // A factory key that would clash with one of the user's own keys
    // starts unassigned (see the module comment), unless the user kept
    // it. One that is more or less specific than the user's key doesn't
    // clash: both stay, and the more specific wins where both apply
    // (IM-22).
    for (action, chord) in base.actions.iter().filter(|(_, c)| !c.is_empty()) {
        if changed.contains(action) || file.kept.contains(&Binding::row(action, chord)) {
            continue;
        }
        if changed
            .iter()
            .any(|mine| takes(mine, &actions[mine], action, chord))
        {
            actions.insert(action.clone(), String::new());
        }
    }
    let mut extras: Vec<Binding> = base
        .extras
        .into_iter()
        .filter(|b| !file.extras_removed.contains(b))
        .collect();
    for added in &file.extras {
        if !extras.contains(added) {
            extras.push(added.clone());
        }
    }
    let modifiers = file.modifiers.clone().unwrap_or(base.modifiers);
    let mut keys = Keys {
        actions,
        extras,
        modifiers,
    };
    new_defaults::yield_to_own_keys(&mut keys, &changed, &file.extras, file.edition);
    hold_keys::carry_over(&mut keys, &changed, file.edition);
    keys
}

/// A version 2 file, or `None` for anything else.
pub fn read(bytes: &[u8]) -> Option<KeymapFile> {
    let mut file: KeymapFile = serde_json::from_slice(bytes).ok()?;
    rename_tools(&mut file);
    (file.version >= VERSION).then_some(file)
}

/// Tools renamed since a file could name them, old label first: Bend++ is
/// DForm (Jason, 2026-12-31).
const RENAMED_TOOLS: &[(&str, &str)] = &[("Bend++", "DForm")];

/// Keys saved for a tool, or for while it is open, under its old name.
fn rename_tools(file: &mut KeymapFile) {
    let lists = [
        &mut file.bindings,
        &mut file.removed,
        &mut file.kept,
        &mut file.extras,
        &mut file.extras_removed,
    ];
    for binding in lists.into_iter().flatten() {
        let names = std::iter::once(&mut binding.command).chain(&mut binding.scope.tools);
        for name in names {
            if let Some((_, new)) = RENAMED_TOOLS.iter().find(|(old, _)| name == old) {
                *name = (*new).to_owned();
            }
        }
    }
}

/// `keys` as the file's bytes.
pub fn to_json(keys: &Keys) -> Result<Vec<u8>, String> {
    to_json_from(&Keys::factory(), keys)
}

/// `keys` as the file's bytes, measured against `base`.
pub fn to_json_from(base: &Keys, keys: &Keys) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(&diff_from(base, keys)).map_err(|e| e.to_string())
}
