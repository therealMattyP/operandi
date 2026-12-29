//! A kit's own keys (`[[keymap]]`, docs/KITS.md; IM-22, IM-35).
//!
//! They sit below every key Operandi ships and every key the person has
//! set: a kit key works only while nothing else uses that chord where it
//! would work. Whether it does is worked out when a key is pressed or the
//! Input Map is drawn, so a kit key steps aside the moment the person
//! gives its chord to something else, and comes back when they take it
//! away again. The Input Map lists each kit's keys under the kit, with
//! what holds a taken one and a button to pick another.
use crate::Operandi;
use crate::input_devices::input;
use crate::input_devices::keymap::{Binding, Here, KeyMap, Panel};
use crate::pie_menu;
use crate::settings::input_map_editor::visible;
use crate::settings::input_map_extra_keys::scope_words;
use crate::settings::key_commands::scoped_key;
use crate::theme;
use eframe::egui::{self, RichText};
use operandi_core::kit_folder::{FoundKit, KitState};
use operandi_core::kits::kit_interface::KeymapDecl;

/// Turns one of a kit's own keys on or off.
pub(crate) const KEY_ON: &str = "operandi.kit.keyOn";

/// One `[[keymap]]` of a kit that is on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KitKey {
    pub kit: String,
    pub kit_name: String,
    pub binding: Binding,
    /// It works only in this layout.
    pub layout: Option<String>,
    /// The person turned it off.
    pub off: bool,
}

/// What a kit key does now.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum KitKeyState {
    Works,
    Off,
    /// It waits for its layout.
    OtherLayout(String),
    /// Its chord belongs to this action, line or kit.
    Taken(String),
}

/// The words `panel` and `tool` take in a `[[keymap]]`.
const PANEL_WORDS: [&str; 5] = ["anywhere", "view", "itemsList", "meshStack", "channelsList"];
const TOOL_WORDS: [&str; 3] = ["any", "idle", "live"];

fn check_word(name: &str, word: Option<&String>, words: &[&str]) -> Result<(), String> {
    match word {
        Some(word) if !words.contains(&word.as_str()) => Err(format!(
            "{name} \"{word}\" must be one of {}",
            words.join(", ")
        )),
        _ => Ok(()),
    }
}

/// The key a `[[keymap]]` asks for, or why it can't be one.
fn read_key(decl: &KeymapDecl) -> Result<Binding, String> {
    check_word("panel", decl.panel.as_ref(), &PANEL_WORDS)?;
    check_word("tool", decl.tool.as_ref(), &TOOL_WORDS)?;
    let binding = scoped_key(&[
        Some(decl.chord.clone()),
        Some(decl.line.clone()),
        decl.panel.clone(),
        decl.modes.clone(),
        decl.tool.clone(),
        decl.active_tool.clone(),
    ])?;
    let escape = input::chord(&binding.chord)
        .is_some_and(|(mods, key)| key == egui::Key::Escape && mods.is_none());
    if escape {
        return Err("Escape is Operandi's own".into());
    }
    if pie_menu::is_pie(&binding.command)
        && !matches!(binding.scope.panel, Panel::Any | Panel::View)
    {
        return Err("a pie's key works anywhere or over a view".into());
    }
    Ok(binding)
}

/// Two bindings that could answer the same key press.
fn meet(a: &Binding, b: &Binding) -> bool {
    input::same_chord(&a.chord, &b.chord) && a.scope.overlaps(&b.scope)
}

impl Operandi {
    /// The keys of the kits that show, after the Kits folder was read.
    /// Returns those that can't be used, as (kit id, problem).
    pub(crate) fn sync_kit_keys(
        &mut self,
        found: &[FoundKit],
        state: &KitState,
    ) -> Vec<(String, String)> {
        let mut problems = Vec::new();
        self.kit_ui.keys.clear();
        for (_, manifest) in super::kit_forms::showing(found, state) {
            let kit = &manifest.kit;
            for decl in &manifest.keymaps {
                match read_key(decl) {
                    Ok(binding) => self.kit_ui.keys.push(KitKey {
                        off: state
                            .keys_off
                            .get(&kit.id)
                            .is_some_and(|lines| lines.contains(&binding.command)),
                        kit: kit.id.clone(),
                        kit_name: kit.name.clone(),
                        binding,
                        layout: decl.layout.clone(),
                    }),
                    Err(why) => problems.push((
                        kit.id.clone(),
                        format!("Key {} for {}: {why}", decl.chord, decl.line),
                    )),
                }
            }
        }
        problems
    }

    /// What each kit key does now, in the kits' order. Of two kits asking
    /// for one chord, the first has it.
    pub(crate) fn kit_keys(&self) -> Vec<(&KitKey, KitKeyState)> {
        if self.kit_ui.keys.is_empty() {
            return Vec::new();
        }
        let map = KeyMap::new(&self.bindings, &self.global_keys.extras);
        let mut out: Vec<(&KitKey, KitKeyState)> = Vec::new();
        for key in &self.kit_ui.keys {
            let state = self.kit_key_state(key, &map, &out);
            out.push((key, state));
        }
        out
    }

    fn kit_key_state(
        &self,
        key: &KitKey,
        map: &KeyMap,
        earlier: &[(&KitKey, KitKeyState)],
    ) -> KitKeyState {
        if key.off {
            return KitKeyState::Off;
        }
        if input::reserved_file_chord(&key.binding.command, &key.binding.chord) {
            return KitKeyState::Taken("the File menu".into());
        }
        if let Some(holder) = map.bindings.iter().find(|b| meet(b, &key.binding)) {
            return KitKeyState::Taken(self.action_label(&holder.command));
        }
        if let Some(layout) = &key.layout
            && !layout.eq_ignore_ascii_case(&self.layouts.current)
        {
            return KitKeyState::OtherLayout(layout.clone());
        }
        let first = earlier
            .iter()
            .find(|(k, state)| *state == KitKeyState::Works && meet(&k.binding, &key.binding));
        match first {
            Some((k, _)) => KitKeyState::Taken(format!("{} ({})", k.binding.command, k.kit_name)),
            None => KitKeyState::Works,
        }
    }

    /// What `chord` runs for kits, in words (`operandi.key.query`).
    pub(crate) fn kit_key_words(&self, chord: &str) -> Vec<String> {
        self.kit_keys()
            .into_iter()
            .filter(|(key, state)| {
                *state == KitKeyState::Works && input::same_chord(&key.binding.chord, chord)
            })
            .map(|(key, _)| format!("{} (from the {} kit)", key.binding.command, key.kit_name))
            .collect()
    }

    /// The kit keys that work now.
    pub(crate) fn working_kit_keys(&self) -> impl Iterator<Item = &Binding> {
        self.kit_keys()
            .into_iter()
            .filter(|(_, state)| *state == KitKeyState::Works)
            .map(|(key, _)| &key.binding)
    }

    /// The pie line of the working kit key this press fits, with the
    /// selection mode and whether a tool is active; `keypad` is whether a
    /// digit came from the keypad.
    pub(crate) fn kit_pie_line(
        &self,
        (key, modifiers): (egui::Key, egui::Modifiers),
        (mode, live): (operandi_core::Mode, bool),
        over_view: bool,
        keypad: Option<bool>,
    ) -> Option<&String> {
        if self.kit_ui.keys.is_empty() {
            return None;
        }
        let here = Here {
            panel: if over_view { Panel::View } else { Panel::Any },
            mode,
            live,
            tool: self.editor.session.live.as_ref().map(|l| l.tool.label()),
            region: None,
        };
        let digit = input::physical_digit(key).is_some();
        self.working_kit_keys()
            .find(|b| {
                pie_menu::is_pie(&b.command)
                    && (!digit || keypad == Some(b.chord.contains("Numpad")))
                    && b.matches(key, modifiers)
                    && b.scope.applies(&here)
            })
            .map(|b| &b.command)
    }

    /// The chord a kit gave `line`, while it works: what a button or menu
    /// entry shows when the line has no key of its own.
    pub(crate) fn kit_chord(&self, line: &str) -> Option<&String> {
        // Asked for every entry drawn, so look for the line first.
        if !self.kit_ui.keys.iter().any(|k| k.binding.command == line) {
            return None;
        }
        self.working_kit_keys()
            .find(|b| b.command == line)
            .map(|b| &b.chord)
    }

    /// The key a control running `line` shows: the Input Map's, else a
    /// kit's.
    pub(crate) fn shown_chord(&self, line: &str) -> Option<&String> {
        self.bindings
            .get(line)
            .filter(|chord| !chord.is_empty())
            .or_else(|| self.kit_chord(line))
    }

    /// `operandi.kit.keyOn id: command: on:`.
    pub(super) fn turn_kit_key(&mut self, rest: &str) -> Result<String, String> {
        let words = crate::command::tokens(rest).map_err(str::to_owned)?;
        let args = operandi_core::command_args::bind(KEY_ON, &words, &["id", "command", "on"])?;
        let id = args[0].map(str::trim).unwrap_or_default().to_owned();
        let line = args[1].map(str::trim).unwrap_or_default().to_owned();
        let on = args[2].is_none_or(|v| v.eq_ignore_ascii_case("true"));
        let known = |k: &KitKey| k.kit == id && k.binding.command == line;
        if !self.kit_ui.keys.iter().any(known) {
            return Err(format!("Kit {id} has no key for {line}"));
        }
        self.change_kit_state(&id, |state| {
            let lines = state.keys_off.entry(id.clone()).or_default();
            if on {
                lines.remove(&line);
            } else {
                lines.insert(line.clone());
            }
            state.keys_off.retain(|_, lines| !lines.is_empty());
        })?;
        Ok(format!(
            "{id}'s key for {line} is {}",
            if on { "on" } else { "off" }
        ))
    }

    /// The Input Map's rows for kits' keys, under each kit's name.
    pub(crate) fn input_map_kit_rows(&mut self, ui: &mut egui::Ui) {
        let rows: Vec<(KitKey, KitKeyState)> = self
            .kit_keys()
            .into_iter()
            .filter(|(key, _)| {
                visible(&self.input_map_ui, &key.binding.command, &key.binding.chord)
            })
            .map(|(key, state)| (key.clone(), state))
            .collect();
        let mut heading = None;
        for (key, state) in rows {
            if heading.as_ref() != Some(&key.kit) {
                ui.label(RichText::new(format!("{} (kit)", key.kit_name)).strong());
                ui.label("");
                ui.label("");
                ui.label("");
                ui.end_row();
                heading = Some(key.kit.clone());
            }
            self.input_map_kit_row(ui, &key, &state);
            ui.end_row();
        }
    }

    fn input_map_kit_row(&mut self, ui: &mut egui::Ui, key: &KitKey, state: &KitKeyState) {
        let line = &key.binding.command;
        ui.label(RichText::new(line).monospace());
        let works_in = match state {
            KitKeyState::Works => scope_words(&key.binding.scope),
            KitKeyState::Off => "Off".into(),
            KitKeyState::OtherLayout(layout) => format!("Only in the {layout} layout"),
            KitKeyState::Taken(holder) => format!("Not used: the key belongs to {holder}"),
        };
        ui.label(RichText::new(works_in).small().color(theme::weak_text()));
        let chord = RichText::new(input::display_chord(&key.binding.chord));
        ui.label(match state {
            KitKeyState::Works => chord,
            _ => chord.color(theme::weak_text()),
        });
        ui.horizontal(|ui| {
            let off = *state == KitKeyState::Off;
            let (turn, tip) = if off {
                ("Turn On", "Uses this kit's key again")
            } else {
                ("Turn Off", "Stops this kit's key; its command still works")
            };
            if ui.small_button(turn).on_hover_text(tip).clicked() {
                let command = operandi_core::command_record::quote(line);
                self.execute(&format!(
                    "{KEY_ON} id:{} command:{command} on:{off}",
                    key.kit
                ));
            }
            if ui
                .small_button("Assign…")
                .on_hover_text("Press a key of your own for this command")
                .clicked()
            {
                self.map_command_to_key(line);
            }
        });
    }
}
