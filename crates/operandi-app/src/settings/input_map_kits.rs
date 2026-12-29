//! The Input Map's rows for the commands of the kits that are on (Jason,
//! 2026-12-26: "searching for Nailgun on the input map turns up nothing").
//!
//! They are rows like any other, so they take a key, a layout's own key
//! (UIC-201) and extra keys, and warn about a clash (IM-35). A row is the
//! line it runs (`kekit.nailgun`) and is named as Find names it, with its
//! kit: "Nailgun (keKit)". The list is made when the Input Map opens and
//! when the kits change while it is open, not each frame.
//!
//! A line that has a key keeps its row when its kit goes off, or when it
//! got the key from a button's Assign Key: a key that is in the map can
//! always be seen and taken away.
use crate::Operandi;
use crate::input_devices::input;
use std::collections::BTreeMap;

/// The kit commands' lines and what the Input Map calls them.
pub(crate) type KitLines = BTreeMap<String, String>;

/// Whether `action` is a command line (`kekit.nailgun`), not the name of
/// an Input Map action ("Edge Bevel").
pub(crate) fn is_command_line(action: &str) -> bool {
    let head = action.split_whitespace().next().unwrap_or_default();
    head.split_once('.')
        .is_some_and(|(area, name)| !area.is_empty() && !name.is_empty())
}

impl Operandi {
    /// Reads the kits' commands for the rows of an opening or open Input
    /// Map.
    pub(crate) fn note_input_map_kits(&mut self) {
        self.input_map_ui.kit_lines = self
            .kit_command_lines()
            .into_iter()
            .map(|c| (c.line, format!("{} ({})", c.name, c.kit_name)))
            .collect();
    }

    /// Adds the kits' rows to `rows`, by name, then the other lines that
    /// have a key.
    pub(crate) fn add_input_map_lines(&self, rows: &mut Vec<String>) {
        let mut kits: Vec<(&String, &String)> = self
            .input_map_ui
            .kit_lines
            .iter()
            .filter(|(line, _)| !rows.contains(line))
            .collect();
        kits.sort_by_key(|(_, label)| label.to_lowercase());
        rows.extend(kits.into_iter().map(|(line, _)| line.clone()));
        for (line, chord) in self.input_map_shown() {
            if !chord.is_empty() && !rows.contains(&line) {
                rows.push(line);
            }
        }
    }

    /// Where a row's key works, in words: also that its command isn't
    /// there now.
    pub(crate) fn input_map_works_in(&self, action: &str) -> String {
        let listed = input::ACTIONS.iter().any(|(name, _)| *name == action)
            || crate::pie_menu::is_pie(action)
            || self.input_map_ui.kit_lines.contains_key(action);
        if !listed && is_command_line(action) && self.line_state(action).is_none() {
            return "Not there now: its kit is off or gone".into();
        }
        crate::settings::input_map_editor::context(action)
    }
}
