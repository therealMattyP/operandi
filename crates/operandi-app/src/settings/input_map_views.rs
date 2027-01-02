//! The Input Map's views and filters (input-map spec 2026-12-04, G10;
//! IM-31, IM-32, IM-36):
//!
//! - **View:** By Action (a row per action, as before) or By Key (a row
//!   per key, every command it runs and where; IM-31's "Mouse and
//!   Keyboard" view). By Key can also list the keys that run nothing
//!   (Show Unmapped Keys).
//! - **Modifier chips:** Ctrl, Alt, Shift (and Cmd on a Mac). With any
//!   chip on, only keys with exactly those modifiers show (Ctrl+Alt only:
//!   turn both on).
//! - **Reassign as Global** on a panel key moves it to anywhere, replacing
//!   any app-wide key it would clash with there (IM-36). Like every edit
//!   in the editor it waits for Save Input Map; Cancel undoes it.
use crate::input_devices::hold_keys;
use crate::input_devices::keymap::{Binding, KeyMap, Panel};
use crate::settings::input_map_extra_keys::scope_words;
use crate::{Operandi, input, theme};
use eframe::egui::{self, Modifiers, RichText, ScrollArea, vec2};

/// Which list the Input Map shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// A row per action and its keys.
    #[default]
    ByAction,
    /// A row per key and everything it runs (IM-31).
    ByKey,
}

/// The modifier chips (IM-31). All off: no modifier filter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chips {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Command on a Mac (elsewhere Cmd is Ctrl, so there is no chip).
    pub cmd: bool,
}

impl Chips {
    /// Whether any chip is on.
    pub fn any(self) -> bool {
        self.ctrl || self.alt || self.shift || self.cmd
    }

    /// Whether `chord`'s modifiers are exactly the chips that are on. All
    /// chips off lets every chord through.
    pub fn pass(self, chord: &str) -> bool {
        if !self.any() {
            return true;
        }
        input::chord(chord).is_some_and(|(m, _)| self.modifiers_match(m))
    }

    fn modifiers_match(self, m: Modifiers) -> bool {
        m.ctrl == self.ctrl && m.alt == self.alt && m.shift == self.shift && m.mac_cmd == self.cmd
    }

    /// The chips as a chord's modifier prefix ("Ctrl+Alt+").
    fn prefix(self) -> String {
        let mut out = String::new();
        for (on, name) in [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.cmd, "Cmd"),
        ] {
            if on {
                out.push_str(name);
                out.push('+');
            }
        }
        out
    }
}

/// Every key Show Unmapped Keys checks, in the input map's spelling.
fn every_key() -> Vec<String> {
    let mut keys: Vec<String> = ('A'..='Z').map(String::from).collect();
    keys.extend(('0'..='9').map(String::from));
    keys.extend((1..=12).map(|n| format!("F{n}")));
    keys.extend(
        [
            "Space",
            "Tab",
            "Enter",
            "Escape",
            "Backspace",
            "Delete",
            "Home",
            "End",
            "PageUp",
            "PageDown",
            "ArrowUp",
            "ArrowDown",
            "ArrowLeft",
            "ArrowRight",
            ",",
            ".",
            "/",
            ";",
            "'",
            "[",
            "]",
            "\\",
            "-",
            "=",
            "`",
        ]
        .map(String::from),
    );
    keys.extend((0..=9).map(|n| format!("Numpad{n}")));
    keys.extend(
        [
            "NumpadMultiply",
            "NumpadMinus",
            "NumpadPlus",
            "NumpadEquals",
        ]
        .map(String::from),
    );
    keys
}

/// One row of the By Key view: a key and the bindings it has.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyRow {
    pub chord: String,
    pub bindings: Vec<Binding>,
}

/// The By Key view's rows: every bound key that passes the filters, in
/// key order, then (with `unmapped`) the keys that run nothing. A search
/// finds a command by its line and by what `label` calls it.
pub fn key_rows(
    keymap: &KeyMap,
    search: &str,
    mode: Option<operandi_core::Mode>,
    chips: Chips,
    unmapped: bool,
    label: impl Fn(&str) -> String,
) -> Vec<KeyRow> {
    let query = search.trim().to_lowercase();
    let mut rows: Vec<KeyRow> = vec![];
    for binding in &keymap.bindings {
        let in_mode = mode
            .is_none_or(|m| binding.scope.when.has(m, false) || binding.scope.when.has(m, true));
        let found = query.is_empty()
            || binding.command.to_lowercase().contains(&query)
            || label(&binding.command).to_lowercase().contains(&query)
            || input::display_chord(&binding.chord).to_lowercase() == query
            || (query == "hold" && hold_keys::held_key(&binding.chord).is_some())
            || (input::chord(search.trim()).is_some()
                && (input::same_chord(&binding.chord, search.trim())
                    || input::same_chord(hold_keys::plain(&binding.chord), search.trim())));
        if !(in_mode && found && chips.pass(&binding.chord)) {
            continue;
        }
        match rows
            .iter_mut()
            .find(|r| input::same_chord(&r.chord, &binding.chord))
        {
            Some(row) => row.bindings.push(binding.clone()),
            None => rows.push(KeyRow {
                chord: binding.chord.clone(),
                bindings: vec![binding.clone()],
            }),
        }
    }
    rows.sort_by_key(|r| input::display_chord(&r.chord));
    if unmapped && query.is_empty() {
        for key in every_key() {
            let chord = format!("{}{key}", chips.prefix());
            if input::chord(&chord).is_some()
                && !keymap
                    .bindings
                    .iter()
                    .any(|b| input::same_chord(&b.chord, &chord))
            {
                rows.push(KeyRow {
                    chord,
                    bindings: vec![],
                });
            }
        }
    }
    rows
}

/// `extras` with the key at `index` moved to anywhere (IM-36), and the
/// keys it replaced there: app-wide extra keys and Input Map rows with
/// the same chord it would clash with. `rows` loses those rows' keys.
pub fn reassign_as_global(
    rows: &mut std::collections::BTreeMap<String, String>,
    extras: &mut Vec<Binding>,
    index: usize,
) -> Vec<String> {
    let Some(original) = extras.get(index).cloned() else {
        return vec![];
    };
    let mut key = original.clone();
    key.scope.panel = Panel::Any;
    let clashes =
        |b: &Binding| input::same_chord(&b.chord, &key.chord) && b.scope.clashes(&key.scope);
    let mut replaced = vec![];
    for (action, chord) in rows.iter_mut() {
        if clashes(&Binding::row(action, chord)) {
            replaced.push(action.clone());
            chord.clear();
        }
    }
    extras.retain(|b| {
        let gone = *b != original && b.scope.panel == Panel::Any && clashes(b);
        if gone {
            replaced.push(b.command.clone());
        }
        !gone
    });
    if let Some(slot) = extras.iter_mut().find(|b| **b == original) {
        *slot = key;
    }
    replaced
}

/// The chips' labels: Cmd only where it is its own key (a Mac).
fn chip_names() -> &'static [&'static str] {
    if !cfg!(target_os = "macos") {
        &["Ctrl", "Alt", "Shift"]
    } else {
        &["Ctrl", "Alt", "Shift", "Cmd"]
    }
}

impl Operandi {
    /// The View picker, the modifier chips and (By Key) Show Unmapped
    /// Keys: a row under the search.
    pub(crate) fn input_map_view_filters(&mut self, ui: &mut egui::Ui) {
        let state = &mut self.input_map_ui;
        ui.horizontal(|ui| {
            ui.label("View");
            ui.selectable_value(&mut state.view, View::ByAction, "By Action")
                .on_hover_text("A row per action, with its keys");
            ui.selectable_value(&mut state.view, View::ByKey, "By Key")
                .on_hover_text("A row per key, with everything it runs and where");
            ui.separator();
            ui.label("Modifiers");
            for name in chip_names() {
                let chip = match *name {
                    "Ctrl" => &mut state.chips.ctrl,
                    "Alt" => &mut state.chips.alt,
                    "Shift" => &mut state.chips.shift,
                    _ => &mut state.chips.cmd,
                };
                if crate::theme::lit::label(ui, *chip, *name)
                    .on_hover_text(format!(
                        "Only keys with exactly the modifiers turned on here ({name} and any others you turn on)"
                    ))
                    .clicked()
                {
                    *chip = !*chip;
                }
            }
            if state.view == View::ByKey {
                ui.separator();
                ui.checkbox(&mut state.show_unmapped, "Show Unmapped Keys")
                    .on_hover_text("Also list the keys that run nothing (with the modifiers above)");
            }
        });
    }

    /// The By Key view's list. Clicking a command shows its row in By
    /// Action.
    pub(crate) fn input_map_key_rows(&mut self, ui: &mut egui::Ui) {
        let state = &self.input_map_ui;
        let keymap = KeyMap::new(&state.bindings_draft, &state.extra_keys_draft);
        let rows = key_rows(
            &keymap,
            &state.search,
            state.mode,
            state.chips,
            state.show_unmapped,
            |command| self.action_label(command),
        );
        ui.label(
            RichText::new(format!("Showing {} keys", rows.len()))
                .small()
                .color(theme::weak_text()),
        );
        ui.separator();
        let mut find = None;
        ScrollArea::vertical()
            .min_scrolled_height(KEY_LIST_HEIGHT)
            .max_height(KEY_LIST_HEIGHT)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("input-map-key-rows")
                    .num_columns(2)
                    .striped(true)
                    .spacing(vec2(12., 4.))
                    .show(ui, |ui| {
                        ui.label(RichText::new("Key").strong());
                        ui.label(RichText::new("Runs").strong());
                        ui.end_row();
                        for row in &rows {
                            ui.label(input::display_chord(&row.chord));
                            ui.vertical(|ui| {
                                if row.bindings.is_empty() {
                                    ui.label(RichText::new("(nothing)").color(theme::weak_text()));
                                }
                                for b in &row.bindings {
                                    ui.horizontal(|ui| {
                                        let name = self.action_label(&b.command);
                                        if ui
                                            .link(&name)
                                            .on_hover_text("Show it By Action")
                                            .clicked()
                                        {
                                            find = Some(name);
                                        }
                                        ui.label(
                                            RichText::new(scope_words(&b.scope))
                                                .small()
                                                .color(theme::weak_text()),
                                        );
                                    });
                                }
                            });
                            ui.end_row();
                        }
                    });
            });
        if let Some(name) = find {
            self.input_map_ui.view = View::ByAction;
            self.input_map_ui.search = name;
            self.input_map_ui.chips = Chips::default();
        }
    }

    /// Reassign as Global on extra key `index` (IM-36).
    pub(crate) fn input_map_reassign_global(&mut self, index: usize) {
        let state = &mut self.input_map_ui;
        let Some(key) = state.extra_keys_draft.get(index).cloned() else {
            return;
        };
        let replaced = reassign_as_global(
            &mut state.bindings_draft,
            &mut state.extra_keys_draft,
            index,
        );
        let chord = input::display_chord(&key.chord);
        self.status = if replaced.is_empty() {
            format!(
                "{}: {chord} now works anywhere (not saved yet)",
                key.command
            )
        } else {
            format!(
                "{}: {chord} now works anywhere, instead of {} (not saved yet; Cancel undoes it)",
                key.command,
                replaced.join(", ")
            )
        };
    }
}

/// The By Key list's height (logical px), the same as By Action's so the
/// window keeps its size when the view changes.
const KEY_LIST_HEIGHT: f32 = 420.;
