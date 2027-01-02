//! Factory keys added in an update, and the rule that a key the user set
//! wins over them (2026-12-22).
//!
//! input-map.json holds only the user's changes, so a new factory key
//! reaches everyone at once. `keymap_file::apply_onto` already keeps a new
//! key away from an equally specific one of the user's. That isn't enough:
//! a new key for some selection modes is more specific than the user's own
//! key that works everywhere, so it would win there (IM-22) and quietly
//! take over a key they chose. So each file names the newest [`EDITION`] of
//! the factory keys its owner has seen, and a key from a later edition
//! starts unassigned wherever it would share a chord with the user's own.
//! Once saved, the file is up to date: what the user then sets next to a
//! factory key follows the usual rules.
//!
//! **Adding default keys:** add an edition number to [`ROWS`] (Input Map
//! rows) and [`EXTRAS`] (`keymap::default_extra_keys`), and raise
//! [`EDITION`] to it.
use crate::input_devices::hold_keys;
use crate::input_devices::input;
use crate::input_devices::keymap::{Binding, Scope};
use crate::input_devices::keymap_file::Keys;
use crate::input_devices::parity_keys::chord_taken;
use std::collections::{BTreeMap, BTreeSet};

/// The newest edition of the factory keys. Files saved before editions
/// existed count as edition 0.
pub const EDITION: u32 = 13;

/// Input Map rows that got their factory key in an edition.
const ROWS: &[(u32, &str)] = &[
    (1, "Key Scale"),
    (1, "Key Transforms"),
    (1, "Matcap View"),
    (1, "Play/Stop"),
    (1, "Select Through"),
    (1, "Smooth"),
    (1, "Solid View"),
    (1, "Step Back"),
    (1, "Step Forward"),
    (1, "Texture View"),
    (1, crate::input::WORK_PLANE_ACTION),
    (1, "Vertex Map View"),
    (2, "Back View"),
    (2, "Bottom View"),
    (2, "Boundary Edges"),
    (2, "Go to Command Line"),
    (2, "Left View"),
    (2, "Swap Active and Background"),
    (2, "Work Plane Settings"),
    (2, "Zoom In More"),
    (2, "Zoom Out More"),
    (3, "Instance Without Children"),
    (4, "Catmull-Clark Level Down"),
    (4, "Catmull-Clark Level Up"),
    (4, "Subdivision Level Down"),
    (4, "Subdivision Level Up"),
    (5, "First Panel Tab"),
    (5, "Last Panel Tab"),
    (5, "Next Panel Tab"),
    (5, "Previous Panel Tab"),
    (6, "Load Image"),
    (6, "Lux View"),
    (6, "Render Selected"),
    (6, "Render Visible"),
    (6, "Toggle Smooth Shade"),
    (7, crate::items::add_item_key::ACTION),
    (7, crate::window_layout::tool_set_popover::BRUSH_LINE),
    (7, crate::window_layout::tool_set_popover::MODELING_LINE),
    (7, crate::window_layout::tool_set_popover::SETUP_LINE),
    (8, crate::render::cycles_view::STEP_ACTION),
    (9, crate::window_layout::find_window::ACTION),
    // Moved from Alt+Shift+Space (#2597).
    (10, "Select Next Mode"),
    (11, crate::viewport_buttons::TOGGLE_ANALYSIS),
    (11, crate::viewport_buttons::TOGGLE_TRANSPARENCY),
    // Moved from Bend.
    (12, "DForm"),
    // Parts of Drop's and Space's keys before (hold_keys.rs).
    (hold_keys::EDITION, hold_keys::SUSPEND),
    (hold_keys::EDITION, hold_keys::SHOW_TOOLBOX),
];

/// Extra keys added in an edition: chord and command.
const EXTRAS: &[(u32, &str, &str)] = &[
    (1, "Shift+F5", "operandi.python.runScript"),
    (1, "Shift+Slash", "Turn"),
    (1, "Shift+[", "Invert"),
    (2, "F5", "operandi.panel.show kind:{Command History}"),
    (2, "Shift+U", "Unhide"),
    (2, "Shift+1", "Select Mesh Number 1"),
    (2, "Shift+2", "Select Mesh Number 2"),
    (2, "Shift+3", "Select Mesh Number 3"),
    (2, "Shift+4", "Select Mesh Number 4"),
    (2, "Shift+5", "Select Mesh Number 5"),
    (2, "Shift+6", "Select Mesh Number 6"),
    (2, "Shift+7", "Select Mesh Number 7"),
    (2, "Shift+8", "Select Mesh Number 8"),
    (2, "Shift+9", "Select Mesh Number 9"),
    (2, "Shift+0", "Select Mesh Number 10"),
    (5, "Numpad0", "tool.attr poly.haul poly-haul-mode offset"),
    (5, "Numpad1", "tool.attr poly.haul poly-haul-mode extrude"),
    (5, "Numpad2", "tool.attr poly.haul poly-haul-mode split"),
    (5, "Numpad4", "tool.attr poly.haul poly-haul-mode scale"),
    (5, "Numpad5", "tool.attr poly.haul poly-haul-mode bevel"),
    (12, "Ctrl+E", "Bend"),
];

/// The rows that are new to a file saved with edition `seen`.
fn new_rows(seen: u32) -> impl Iterator<Item = &'static str> {
    ROWS.iter()
        .filter(move |(edition, _)| *edition > seen)
        .map(|(_, action)| *action)
}

/// Whether `extra` is new to a file saved with edition `seen`.
fn is_new_extra(extra: &Binding, seen: u32) -> bool {
    EXTRAS.iter().any(|(edition, chord, command)| {
        *edition > seen && extra.chord == *chord && extra.command == *command
    })
}

/// A key the user set themselves: its chord and where it works.
struct Own {
    chord: String,
    scope: Scope,
}

impl Own {
    /// Whether this key would share `chord` with a key working in `scope`.
    fn uses(&self, chord: &str, scope: &Scope) -> bool {
        input::same_chord(&self.chord, chord) && self.scope.overlaps(scope)
    }
}

/// Takes the factory keys newer than edition `seen` out of `keys` where
/// they would share a chord with one the user set: a row in `changed`, or
/// an extra key in `own_extras`.
pub fn yield_to_own_keys(
    keys: &mut Keys,
    changed: &BTreeSet<String>,
    own_extras: &[Binding],
    seen: u32,
) {
    let own: Vec<Own> = changed
        .iter()
        .filter_map(|action| {
            let chord = keys.actions.get(action).filter(|c| !c.is_empty())?;
            Some(Own {
                chord: chord.clone(),
                scope: Scope::of_action(action),
            })
        })
        .chain(own_extras.iter().map(|b| Own {
            chord: b.chord.clone(),
            scope: b.scope.clone(),
        }))
        .collect();
    for action in new_rows(seen).filter(|a| !changed.contains(*a)) {
        let scope = Scope::of_action(action);
        if let Some(chord) = keys.actions.get_mut(action)
            && own.iter().any(|mine| mine.uses(chord, &scope))
        {
            chord.clear();
        }
    }
    keys.extras.retain(|extra| {
        !is_new_extra(extra, seen)
            || own_extras.contains(extra)
            || !own.iter().any(|mine| mine.uses(&extra.chord, &extra.scope))
    });
}

/// The same for a version 1 file, which holds every action's chord
/// (`stored`): there "" for one of these rows only says that it had no
/// factory key yet. Every such file is older than edition 1.
pub(crate) fn migrate_version_1(
    stored: &mut BTreeMap<String, String>,
    bindings: &mut BTreeMap<String, String>,
) {
    for action in new_rows(0) {
        if stored.get(action).is_some_and(|c| !c.is_empty()) {
            continue;
        }
        stored.remove(action);
        if let Some(default) = bindings.get(action).cloned()
            && chord_taken(stored, action, &default)
        {
            bindings.insert(action.into(), String::new());
        }
    }
}

/// The rows of a version 1 map (`actions`) that aren't at their factory
/// key: the user's own, for [`yield_to_own_keys`].
pub(crate) fn changed_rows(actions: &BTreeMap<String, String>) -> BTreeSet<String> {
    let factory = input::default_bindings();
    actions
        .iter()
        .filter(|(action, chord)| factory.get(*action) != Some(chord))
        .map(|(action, _)| action.clone())
        .collect()
}
