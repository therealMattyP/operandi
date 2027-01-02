//! Extra keys in the Input Map (input-map spec IM-32..35, gaps G5 and G7;
//! Jason 2026-12-04 "build it now" and "warn and keep both").
//!
//! A command can have any number of keys besides its row's own, each with
//! its own scope: anywhere or over one panel, in chosen selection modes,
//! with or without a tool. The Add Key form starts at the command's own
//! scope anywhere (IM-34), shows what the key already does there, and
//! warns about a clash without blocking it (IM-35): both keys stay, and
//! the more specific one wins where both apply (IM-22).
//!
//! Extra keys are global; a layout's own keys (LAY-20) are one per row.
use crate::input_devices::hold_keys;
use crate::input_devices::keymap::{Binding, KeyMap, MODES, Panel, Scope as KeyScope, When};
use crate::settings::input_map_editor::{Recording, same_chord, shortcut_button};
use crate::unavailable::Gate;
use crate::{Operandi, input, theme};
use eframe::egui::{self, RichText};
use std::collections::BTreeMap;

/// The selection modes' names, in [`MODES`] order.
const MODE_NAMES: [&str; 4] = ["Vertices", "Edges", "Polygons", "Items"];

/// The panels a key can be scoped to from the editor (the Render
/// window's keys live in that window's own rows).
const PANELS: [(Panel, &str); 6] = [
    (Panel::Any, "Anywhere"),
    (Panel::View, "Over a 3D or UV view"),
    (Panel::ItemsList, "Over the Items list"),
    (Panel::MeshStack, "Over the Mesh Stack"),
    (Panel::ChannelsList, "Over the Channels panel"),
    (Panel::Schematic, "Over a Schematic"),
];

/// Whether a tool may, must not or must be active.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolState {
    #[default]
    Any,
    Idle,
    Live,
}

const TOOL_STATES: [(ToolState, &str); 3] = [
    (ToolState::Any, "With or without a tool"),
    (ToolState::Idle, "No tool active"),
    (ToolState::Live, "While a tool is active"),
];

/// The Add Key form.
#[derive(Clone, Debug, PartialEq)]
pub struct NewKey {
    /// The row (command) the key runs.
    pub command: String,
    /// The pressed key; empty until one is pressed.
    pub chord: String,
    /// The key works while it is held, not on a tap (hold_keys.rs).
    pub hold: bool,
    pub panel: Panel,
    /// Which selection modes, in [`MODES`] order.
    pub modes: [bool; 4],
    pub tool: ToolState,
    /// With `ToolState::Live`: the one tool that must be active (G11,
    /// IM-04), by label. None: any tool.
    pub active_tool: Option<String>,
}

impl NewKey {
    /// A form for `command`: anywhere, in every mode it works in (IM-34).
    pub fn new(command: &str) -> Self {
        let works = When::of_action(command);
        Self {
            command: command.to_owned(),
            chord: String::new(),
            hold: hold_keys::hold_only(command),
            panel: Panel::Any,
            modes: MODES.map(|m| works.has(m, false) || works.has(m, true)),
            tool: ToolState::Any,
            active_tool: None,
        }
    }

    /// The key the form makes. Its modes and tool states never reach
    /// beyond where the command works.
    pub fn binding(&self) -> Binding {
        let (idle, live) = match self.tool {
            ToolState::Any => (true, true),
            ToolState::Idle => (true, false),
            ToolState::Live => (false, true),
        };
        let when = When::from_parts(self.modes, idle, live).0 & When::of_action(&self.command).0;
        // G11 / IM-04: a key for one tool works only while it is active.
        let tools = match (&self.active_tool, self.tool) {
            (Some(tool), ToolState::Live) => vec![tool.clone()],
            _ => vec![],
        };
        Binding {
            chord: if self.hold {
                hold_keys::hold_of(&self.chord)
            } else {
                self.chord.clone()
            },
            command: self.command.clone(),
            scope: KeyScope {
                panel: self.panel,
                when: When(when),
                tools,
                ..KeyScope::default()
            },
        }
    }
}

/// Where a key works, in words ("Over the Items list · any mode · no
/// active tool").
pub fn scope_words(scope: &KeyScope) -> String {
    let panel = match scope.panel {
        Panel::Any => "Anywhere",
        Panel::View => "Over a view",
        Panel::ItemsList => "Over the Items list",
        Panel::RenderWindow => "In the Render window",
        Panel::MeshStack => "Over the Mesh Stack",
        Panel::ChannelsList => "Over the Channels panel",
        Panel::Schematic => "Over a Schematic",
    };
    let modes: Vec<&str> = MODES
        .iter()
        .zip(MODE_NAMES)
        .filter(|(m, _)| scope.when.has(**m, false) || scope.when.has(**m, true))
        .map(|(_, name)| name)
        .collect();
    let modes = if modes.len() == MODES.len() {
        "any mode".to_owned()
    } else {
        modes.join(", ")
    };
    let idle = MODES.iter().any(|m| scope.when.has(*m, false));
    let live = MODES.iter().any(|m| scope.when.has(*m, true));
    let mut words = format!("{panel} · {modes}");
    if !live {
        words.push_str(" · no active tool");
    } else if !idle {
        words.push_str(" · while a tool is active");
    }
    if !scope.tools.is_empty() {
        words.push_str(&format!(" · with {} active", scope.tools.join(" or ")));
    }
    words
}

/// What `key`'s chord already does where `key` works (IM-34): one line
/// per other command, saying which key wins there (IM-22).
pub fn already_does(
    rows: &BTreeMap<String, String>,
    extras: &[Binding],
    key: &Binding,
) -> Vec<String> {
    if key.chord.is_empty() {
        return vec![];
    }
    let mut lines: Vec<String> = KeyMap::new(rows, extras)
        .bindings
        .into_iter()
        .filter(|other| {
            other.command != key.command
                && same_chord(&other.chord, &key.chord)
                && other.scope.overlaps(&key.scope)
        })
        .map(|other| {
            let (mine, theirs) = (key.scope.specificity(), other.scope.specificity());
            let who = if mine > theirs {
                "this key wins where both apply"
            } else if mine < theirs {
                "that key wins where both apply"
            } else {
                "a clash: both are kept, and your own key runs instead of a factory one"
            };
            format!("{} ({}): {who}", other.command, scope_words(&other.scope))
        })
        .collect();
    lines.dedup();
    lines
}

/// With a hold on a key, its tap waits for the release: one line per
/// command the same key runs on a tap where `key` works.
fn tap_lines(rows: &BTreeMap<String, String>, extras: &[Binding], key: &Binding) -> Vec<String> {
    let Some(tap) = hold_keys::held_key(&key.chord) else {
        return vec![];
    };
    let mut lines: Vec<String> = KeyMap::new(rows, extras)
        .bindings
        .into_iter()
        .filter(|other| same_chord(&other.chord, tap) && other.scope.overlaps(&key.scope))
        .map(|other| {
            format!(
                "A tap still does {} ({}), when you let go",
                other.command,
                scope_words(&other.scope)
            )
        })
        .collect();
    lines.dedup();
    lines
}

/// Whether `command`'s row can take extra keys: not pies and pop-overs,
/// which the app opens outside the key map, nor the Render window's own
/// keys.
fn takes_extra_keys(command: &str) -> bool {
    !crate::pie_menu::is_pie(command)
        && command != crate::mini_properties::ACTION
        && !crate::image_viewer_ui::is_viewer_action(command)
}

impl Operandi {
    /// The row's "+" button: opens the Add Key form for `command`.
    pub(crate) fn input_map_add_key_button(&mut self, ui: &mut egui::Ui, command: &str) {
        if !takes_extra_keys(command) {
            return;
        }
        if ui
            .small_button("+")
            .on_hover_text("Add another key for this command, with its own panel and modes")
            .clicked()
        {
            self.input_map_ui.adding = Some(NewKey::new(command));
            self.input_map_ui.recording = Some(Recording::NewKey);
            self.input_map_ui.clash = None;
        }
    }

    /// The extra keys of `command`, one grid row each, under its row.
    pub(crate) fn input_map_extra_rows(&mut self, ui: &mut egui::Ui, command: &str) {
        let extras = self.input_map_ui.extra_keys_draft.clone();
        for (index, key) in extras.iter().enumerate() {
            if key.command != command {
                continue;
            }
            ui.label(RichText::new("    ↳ also").color(theme::weak_text()));
            ui.label(
                RichText::new(scope_words(&key.scope))
                    .small()
                    .color(theme::weak_text()),
            );
            let others = crate::settings::input_map_editor::clashes_with(
                &self.input_map_ui.bindings_draft,
                &extras,
                key,
            );
            let chord = input::display_chord(&key.chord);
            if others.is_empty() {
                ui.label(&chord);
            } else {
                ui.label(RichText::new(format!("⚠ {chord}")).color(theme::orange()))
                    .on_hover_text(format!(
                        "Also does {} at the same time. Both are kept; your own key runs instead of a factory one.",
                        others.join(", ")
                    ));
            }
            ui.horizontal(|ui| {
                if ui
                    .small_button("Remove")
                    .on_hover_text("Remove this extra key (nothing is saved until Save Input Map)")
                    .clicked()
                {
                    self.input_map_ui.extra_keys_draft.remove(index);
                    self.status = format!("{command}: {chord} removed (not saved yet)");
                } else if key.scope.panel != Panel::Any
                    && ui
                        .small_button("Reassign as Global")
                        .on_hover_text(
                            "Make this key work anywhere, replacing an app-wide key it would \
                             clash with (G10, IM-36). Nothing is saved until Save Input Map.",
                        )
                        .clicked()
                {
                    self.input_map_reassign_global(index);
                }
            });
            ui.end_row();
        }
    }

    /// The Add Key form in the notice slot; false when it isn't open.
    pub(crate) fn input_map_new_key_form(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(mut form) = self.input_map_ui.adding.clone() else {
            return false;
        };
        let mut done = None;
        egui::Frame::group(ui.style())
            .stroke(egui::Stroke::new(1.0_f32, theme::cyan()))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                self.new_key_chord_row(ui, &mut form);
                new_key_scope_row(ui, &mut form);
                let key = form.binding();
                let lines = already_does(
                    &self.input_map_ui.bindings_draft,
                    &self.input_map_ui.extra_keys_draft,
                    &key,
                );
                for line in &lines {
                    ui.label(RichText::new(format!("Already does {line}")).small());
                }
                for line in tap_lines(
                    &self.input_map_ui.bindings_draft,
                    &self.input_map_ui.extra_keys_draft,
                    &key,
                ) {
                    ui.label(RichText::new(line).small());
                }
                done = self.new_key_buttons(ui, &key);
            });
        self.input_map_ui.adding = match done {
            Some(()) => None,
            None => Some(form),
        };
        true
    }

    /// "New key for X:" and the button that records it.
    fn new_key_chord_row(&mut self, ui: &mut egui::Ui, form: &mut NewKey) {
        ui.horizontal(|ui| {
            ui.label(format!("New key for {}:", self.action_label(&form.command)));
            let recording = self.input_map_ui.recording == Some(Recording::NewKey);
            let text = if recording {
                RichText::new("Press keys…").color(theme::on_orange())
            } else if form.chord.is_empty() {
                RichText::new("Click to press a key")
            } else {
                RichText::new(input::display_chord(&form.chord))
            };
            if ui
                .add(shortcut_button(text, recording, 130.))
                .on_hover_text("Click, then press the keys; Esc cancels")
                .clicked()
            {
                self.input_map_ui.recording = (!recording).then_some(Recording::NewKey);
            }
            // Only a tool has something to do when the key comes up again.
            if !hold_keys::hold_only(&form.command) && hold_keys::starts_a_tool(&form.command) {
                ui.selectable_value(&mut form.hold, false, "On a tap")
                    .on_hover_text("The key turns the tool on, and it stays on");
                ui.selectable_value(&mut form.hold, true, "While held")
                    .on_hover_text(
                        "The tool is on only while the key is down; letting go brings back the \
                     tool before it. A tap of the key can do something else.",
                    );
            }
        });
    }

    /// Add Key and Cancel; `Some` when the form is done.
    fn new_key_buttons(&mut self, ui: &mut egui::Ui, key: &Binding) -> Option<()> {
        let mut done = None;
        ui.horizontal(|ui| {
            let duplicate = self.input_map_ui.extra_keys_draft.contains(key)
                || (key.scope == KeyScope::of_action(&key.command)
                    && self
                        .input_map_ui
                        .bindings_draft
                        .get(&key.command)
                        .is_some_and(|row| same_chord(row, &key.chord)));
            let gate = if key.chord.is_empty() {
                crate::unavailable::unless(false, "Press a key first")
            } else if input::chord(&key.chord).is_none()
                || input::reserved_file_chord(&key.command, &key.chord)
            {
                crate::unavailable::unless(false, "Operandi can't use this key here")
            } else if key.scope.when.0 == 0 {
                crate::unavailable::unless(false, "Pick at least one mode where the command works")
            } else {
                crate::unavailable::unless(!duplicate, "The command already has this key")
            };
            if ui.gated(gate, egui::Button::new("Add Key")).clicked() {
                self.input_map_ui.extra_keys_draft.push(key.clone());
                self.input_map_ui.recording = None;
                self.status = format!(
                    "{}: also {} ({}) (not saved yet)",
                    self.action_label(&key.command),
                    input::display_chord(&key.chord),
                    scope_words(&key.scope)
                );
                done = Some(());
            }
            if ui.button("Cancel").clicked() {
                self.input_map_ui.recording = None;
                done = Some(());
            }
        });
        done
    }
}

/// The panel, modes and tool pickers.
fn new_key_scope_row(ui: &mut egui::Ui, form: &mut NewKey) {
    let works = When::of_action(&form.command);
    ui.horizontal(|ui| {
        let panel = PANELS
            .iter()
            .find(|(p, _)| *p == form.panel)
            .map_or("Anywhere", |(_, name)| name);
        crate::controls::dropdown::ComboBox::from_id_salt("input-map-new-key-panel")
            .selected_text(panel)
            .show_ui(ui, |ui| {
                for (value, name) in PANELS {
                    ui.selectable_value(&mut form.panel, value, name);
                }
            });
        for ((mode, name), on) in MODES.iter().zip(MODE_NAMES).zip(form.modes.iter_mut()) {
            let possible = works.has(*mode, false) || works.has(*mode, true);
            ui.gated(
                crate::unavailable::unless(possible, "The command doesn't work in this mode"),
                egui::Checkbox::new(on, name),
            );
        }
        let tool = TOOL_STATES
            .iter()
            .find(|(t, _)| *t == form.tool)
            .map_or("", |(_, name)| name);
        crate::controls::dropdown::ComboBox::from_id_salt("input-map-new-key-tool")
            .selected_text(tool)
            .show_ui(ui, |ui| {
                for (value, name) in TOOL_STATES {
                    ui.selectable_value(&mut form.tool, value, name);
                }
            });
        if form.tool == ToolState::Live {
            active_tool_picker(ui, form);
        }
    });
}

/// Which tool must be active (G11, IM-04): any, or one by name.
fn active_tool_picker(ui: &mut egui::Ui, form: &mut NewKey) {
    let mut labels: Vec<&str> = operandi_core::Tool::ALL.iter().map(|t| t.label()).collect();
    labels.sort_unstable();
    labels.dedup();
    crate::controls::dropdown::ComboBox::from_id_salt("input-map-new-key-active-tool")
        .selected_text(form.active_tool.as_deref().unwrap_or("Any tool"))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut form.active_tool, None, "Any tool");
            for label in labels {
                ui.selectable_value(&mut form.active_tool, Some(label.to_owned()), label);
            }
        })
        .response
        .on_hover_text(
            "The key works only while this tool is active, and wins there over other keys",
        );
}

impl Operandi {
    /// Keys for command lines that aren't Input Map rows (Map Command to
    /// Key, `operandi.key.bind`): a row per line, then its keys.
    pub(crate) fn input_map_line_rows(&mut self, ui: &mut egui::Ui, rows: &[String]) {
        let mut lines: Vec<String> = self
            .input_map_ui
            .extra_keys_draft
            .iter()
            .filter(|key| !rows.contains(&key.command))
            .filter(|key| {
                crate::settings::input_map_editor::visible(
                    &self.input_map_ui,
                    &key.command,
                    &key.chord,
                )
            })
            .map(|key| key.command.clone())
            .collect();
        lines.sort();
        lines.dedup();
        for line in lines {
            ui.label(RichText::new(&line).monospace());
            ui.label(
                RichText::new("A command line")
                    .small()
                    .color(theme::weak_text()),
            );
            ui.label("");
            ui.horizontal(|ui| self.input_map_add_key_button(ui, &line));
            ui.end_row();
            self.input_map_extra_rows(ui, &line);
        }
    }
}
