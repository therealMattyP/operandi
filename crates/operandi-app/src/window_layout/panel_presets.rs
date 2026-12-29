//! Panel presets in the Properties panel's header (UIC-103 for every
//! panel, as Viewport Properties has it): Presets ⏷, One Tab ⏷ and All
//! Tabs ⏷ save the values of the tab on show, or of all (or chosen) tabs,
//! for the kind of thing shown (a Spot Light, a Material…), and load them
//! back onto whatever of that kind is selected, one undo step. The store
//! is operandi_core's `channel_presets` (by channel name), saved in the
//! user's data folder.
//!
//! What a tab holds is what its rows show: the tab is drawn unseen for a
//! moment and every keyable row (one with a status light) names its
//! channels (`rows::capture_channels`). So any panel tab whose rows are
//! channels takes part without its own preset code.
//!
//! Provisional: text and item-link settings, rows without a status light
//! (the Mesh Stack's ops, the Shader Tree's projection rows) and the Load
//! / Save Default pair are not covered yet.
use crate::unavailable::Gate;
use crate::*;
use operandi_core::animation::ChannelKey;
use operandi_core::preset::channel_presets::{self, ChannelPresets};

/// The header row's height.
pub(crate) const HEADER: f32 = 18.;
/// The three menus' text: one point under the UI font, the one place text
/// is smaller than the rest (UIC-103's exception to UIC-120).
pub(crate) const MENU_FONT_SIZE: f32 = crate::typography::STANDARD_SIZE - 1.;
/// The gap between the three menus, so their names don't run together.
pub(crate) const MENU_GAP: f32 = 12.;

/// One of the header row's menus: a small word plus ⏷. Viewport
/// Properties' header uses it too, so the two rows look the same.
pub(crate) fn menu_button(text: &str) -> Button<'_> {
    let text = RichText::new(text)
        .color(theme::text())
        .size(MENU_FONT_SIZE);
    Button::new(text).frame(false)
}

/// The panel presets and the header menus' state.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PanelPresets {
    pub(crate) store: ChannelPresets,
    /// A new preset's name being typed.
    pub(crate) naming: String,
    /// All Tabs ⏷'s find field.
    pub(crate) find: String,
    /// Tabs ticked for "(new, selected tabs …)".
    pub(crate) chosen_tabs: Vec<String>,
    /// What a menu asked for; done where the panel is drawn (it needs the
    /// panel's rows).
    pub(crate) pending: Option<Pending>,
    /// `store` was read from the data folder (on first use).
    pub(crate) loaded: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Pending {
    Save {
        name: String,
        one_tab: bool,
        tabs: Vec<String>,
    },
    Load(usize),
}

impl Operandi {
    /// The kind the shown Properties belong to: (store key, name for the
    /// menus). `None` where presets don't apply (nothing selected, a
    /// Mesh Stack op).
    pub(crate) fn panel_preset_kind(&self) -> Option<(String, String)> {
        if self.mesh_op_tab() {
            return None;
        }
        let first = *self.property_tabs().first()?;
        let area = if self.shader_properties_active() {
            "Shading"
        } else {
            "Item"
        };
        Some((format!("{area}/{first}"), first.to_owned()))
    }

    /// Draws `tab`'s rows unseen and returns the channels they stand for,
    /// with the tab each came from.
    fn panel_preset_channels(&mut self, ui: &mut Ui, tabs: &[String]) -> Vec<(String, ChannelKey)> {
        let shown = self.properties_tab.clone();
        let mut out = Vec::new();
        for tab in tabs {
            self.properties_tab = tab.clone();
            let mut unseen = ui.new_child(
                UiBuilder::new()
                    .id_salt(("panel-preset-capture", tab))
                    .max_rect(ui.max_rect())
                    .invisible(),
            );
            let seen = crate::form::rows::capture_channels(|| {
                crate::form::rows::scope(&mut unseen, &format!("preset-capture/{tab}"), |ui| {
                    self.properties_tab_rows(ui, tab);
                });
            });
            out.extend(
                seen.iter()
                    .filter_map(|text| ChannelKey::parse(text).ok())
                    .map(|k| (tab.clone(), k)),
            );
        }
        self.properties_tab = shown;
        out
    }

    /// Reads the saved presets the first time the panel needs them.
    fn load_panel_presets(&mut self) {
        let presets = &mut self.value_presets.panel;
        if !presets.loaded {
            presets.store = ChannelPresets::load(&self.environment.paths().panel_presets());
            presets.loaded = true;
        }
    }

    /// Does what a header menu asked for (Properties' draw calls it with
    /// the panel's `ui` and its tabs).
    pub(crate) fn run_panel_preset(&mut self, ui: &mut Ui, tabs: &[String]) {
        let Some(pending) = self.value_presets.panel.pending.take() else {
            return;
        };
        self.load_panel_presets();
        let Some((kind, label)) = self.panel_preset_kind() else {
            return;
        };
        match pending {
            Pending::Save {
                name,
                one_tab,
                tabs: wanted,
            } => {
                let wanted: Vec<String> = tabs
                    .iter()
                    .filter(|t| wanted.contains(t))
                    .cloned()
                    .collect();
                let keys = self.panel_preset_channels(ui, &wanted);
                // The primary item's (or layer's) values.
                let first = keys.first().map(|(_, k)| k.item);
                let keys: Vec<(String, ChannelKey)> = keys
                    .into_iter()
                    .filter(|(_, k)| Some(k.item) == first)
                    .collect();
                let values = channel_presets::capture(&self.editor.scene, &keys);
                match self
                    .value_presets
                    .panel
                    .store
                    .add(&kind, &name, one_tab, values)
                {
                    Ok(()) => {
                        self.save_panel_presets();
                        self.status = format!("Saved preset \"{}\" for {label}", name.trim());
                    }
                    Err(e) => self.status = e,
                }
            }
            Pending::Load(index) => {
                let Some(preset) = self.value_presets.panel.store.of(&kind).get(index).cloned()
                else {
                    return;
                };
                let wanted: Vec<String> =
                    tabs.iter().filter(|t| preset.holds(t)).cloned().collect();
                let keys: Vec<ChannelKey> = self
                    .panel_preset_channels(ui, &wanted)
                    .into_iter()
                    .map(|(_, k)| k)
                    .collect();
                let edit = channel_presets::resolve(&self.editor.scene, &preset, keys);
                self.execute_from(operandi_core::Source::Menu, &edit.line());
            }
        }
    }

    pub(crate) fn save_panel_presets(&mut self) {
        let path = self.environment.paths().panel_presets();
        if let Err(error) = self.value_presets.panel.store.save(&path) {
            self.status = format!("Could not save the panel presets: {error}");
        }
    }

    /// The header row above Properties' rows: Presets ⏷, One Tab ⏷ and All
    /// Tabs ⏷, right-aligned. `shown` are the picked tabs of `tabs`.
    pub(crate) fn panel_preset_header(&mut self, ui: &mut Ui, shown: &[String], tabs: &[String]) {
        let Some((kind, label)) = self.panel_preset_kind() else {
            return;
        };
        self.load_panel_presets();
        let all_tabs_gate = crate::unavailable::unless(
            self.panel_all_tabs_enabled(),
            "Select one item or shader layer to use All Tabs",
        );
        ui.horizontal(|ui| {
            ui.set_height(HEADER);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = MENU_GAP;
                ui.gated_ui(all_tabs_gate, |ui| {
                    self.panel_preset_menu(ui, "All Tabs ⏷", |a, ui| {
                        a.panel_all_tabs_menu(ui, &kind, &label, tabs)
                    })
                    .on_hover_text(format!(
                        "Presets for every tab (or chosen tabs) of a {label}"
                    ));
                });
                self.panel_preset_menu(ui, "One Tab ⏷", |a, ui| {
                    a.panel_one_tab_menu(ui, &kind, &label, shown)
                })
                .on_hover_text("Presets for the tab on show");
                self.panel_preset_menu(ui, "Presets ⏷", |a, ui| {
                    a.panel_presets_menu(ui, &kind, &label)
                })
                .on_hover_text(format!("Every saved preset for a {label}"));
            });
        });
    }

    /// UIC-103: All Tabs is available for exactly one Properties target.
    pub(crate) fn panel_all_tabs_enabled(&self) -> bool {
        if self.shading_tab() && !self.shading_light_selected() {
            return self.shading.environment.is_some()
                || self.render_item_selected()
                || self.shading.selected.len() == 1;
        }
        self.editor.scene.selected_items().len() == 1
    }

    /// Use the same app dispatch as other panel edits, including when a
    /// transform tool is open (the core channel edit settles and restarts it).
    pub(crate) fn apply_panel_preset_line(&mut self, line: &str) {
        match operandi_core::command_line::command_for_line(&mut self.editor, line) {
            Some(Ok(Some(command))) => {
                if self.run_ok(command)
                    && let Some(note) = self.editor.command_note.take()
                {
                    self.status = note;
                }
            }
            Some(Err(error)) => {
                self.last_failure = Some(error.clone());
                self.status = error;
            }
            _ => {}
        }
    }

    fn panel_preset_menu(
        &mut self,
        ui: &mut Ui,
        text: &str,
        menu: impl FnOnce(&mut Self, &mut Ui),
    ) -> Response {
        let response = egui::containers::menu::MenuButton::from_button(menu_button(text))
            .ui(ui, |ui| {
                ui.set_min_width(190.);
                menu(self, ui);
            })
            .0;
        #[cfg(test)]
        crate::ui_inventory::row_rect(&format!("panel preset {text}"), response.rect);
        response
    }

    /// A name field in a menu; Enter accepts. `rename` keeps its own draft
    /// starting from the old name.
    fn panel_preset_name(&mut self, ui: &mut Ui, rename: Option<(usize, &str)>) -> Option<String> {
        let draft_id = rename.map(|(i, _)| ui.id().with(("rename-panel-preset", i)));
        let pass = ui.ctx().cumulative_pass_nr();
        let draft = draft_id.and_then(|id| {
            ui.data(|d| d.get_temp::<(String, u64)>(id))
                .filter(|(_, last)| *last + 1 >= pass)
        });
        let mut opening = draft.is_none();
        let mut draft = rename.map(|(_, old)| draft.map_or_else(|| old.to_owned(), |(t, _)| t));
        let name = draft
            .as_mut()
            .unwrap_or(&mut self.value_presets.panel.naming);
        let hint = if rename.is_some() {
            "New name, then Enter"
        } else {
            "Preset name, then Enter"
        };
        let response = ui.add(
            crate::controls::field_edit::singleline(name)
                .hint_text(hint)
                .id_salt("panel-preset-name")
                .desired_width(170.),
        );
        self.text_editors.insert(response.id);
        crate::numeric_tab::register(ui, &response, Some(name));
        if draft_id.is_some() && opening {
            crate::numeric_tab::focus_and_select_on_open(&response, name, &mut opening);
        } else if !response.has_focus() && !response.lost_focus() {
            response.request_focus();
        }
        let accept = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let accepted = accept
            .then(|| std::mem::take(name))
            .filter(|n| !n.trim().is_empty());
        if let Some(id) = draft_id {
            if accepted.is_some() || ui.input(|i| i.key_pressed(Key::Escape)) {
                ui.data_mut(|d| d.remove::<(String, u64)>(id));
            } else {
                ui.data_mut(|d| d.insert_temp(id, (name.clone(), pass)));
            }
        }
        accepted
    }

    /// Buttons that load each of `saved` (index, name).
    fn panel_preset_loads(&mut self, ui: &mut Ui, saved: &[(usize, String)]) {
        for (i, name) in saved {
            if ui.button(name).clicked() {
                self.value_presets.panel.pending = Some(Pending::Load(*i));
                ui.close();
            }
        }
    }

    /// Presets ⏷: every preset saved for this kind; One Tab ones name
    /// their tab.
    fn panel_presets_menu(&mut self, ui: &mut Ui, kind: &str, label: &str) {
        let saved: Vec<(usize, String)> = self
            .value_presets
            .panel
            .store
            .of(kind)
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let name = if p.one_tab {
                    format!("{} ({})", p.name, p.tabs.join(", "))
                } else {
                    p.name.clone()
                };
                (i, name)
            })
            .collect();
        if saved.is_empty() {
            ui.weak(format!("No presets for a {label} yet"));
            ui.weak("Save one from One Tab ⏷ or All Tabs ⏷");
        }
        self.panel_preset_loads(ui, &saved);
    }

    /// One Tab ⏷: the shown tabs' presets, (new for …), (rename), (delete).
    fn panel_one_tab_menu(&mut self, ui: &mut Ui, kind: &str, label: &str, shown: &[String]) {
        let store = &self.value_presets.panel.store;
        let saved: Vec<(usize, String)> = shown
            .iter()
            .flat_map(|tab| store.one_tab(kind, tab))
            .map(|(i, p)| (i, p.name.clone()))
            .collect();
        self.panel_preset_loads(ui, &saved);
        if !saved.is_empty() {
            ui.separator();
        }
        // PT-Q2: which tab this saves with several on show isn't settled.
        let one_shown = crate::unavailable::unless(
            shown.len() == 1,
            "Show one tab on its own to save a preset of it",
        );
        ui.gated_ui(one_shown, |ui| {
            ui.menu_button(format!("(new for {label})"), |ui| {
                if let Some(name) = self.panel_preset_name(ui, None) {
                    self.value_presets.panel.pending = Some(Pending::Save {
                        name,
                        one_tab: true,
                        tabs: shown.to_vec(),
                    });
                    ui.close();
                }
            });
        });
        self.panel_rename_delete(ui, kind, &saved);
    }

    /// All Tabs ⏷: a find field, the saved presets, (new, all tabs …),
    /// (new, selected tabs …), (rename), (delete).
    fn panel_all_tabs_menu(&mut self, ui: &mut Ui, kind: &str, label: &str, tabs: &[String]) {
        let find = ui.add(
            crate::controls::field_edit::singleline(&mut self.value_presets.panel.find)
                .hint_text("Find")
                .id_salt("panel-preset-find")
                .desired_width(170.),
        );
        self.text_editors.insert(find.id);
        crate::numeric_tab::register(ui, &find, Some(&self.value_presets.panel.find));
        let needle = self.value_presets.panel.find.trim().to_lowercase();
        let saved: Vec<(usize, String)> = self
            .value_presets
            .panel
            .store
            .all_tabs(kind)
            .into_iter()
            .filter(|(_, p)| needle.is_empty() || p.name.to_lowercase().contains(&needle))
            .map(|(i, p)| (i, p.name.clone()))
            .collect();
        self.panel_preset_loads(ui, &saved);
        ui.separator();
        ui.menu_button(format!("(new, all tabs for {label})"), |ui| {
            if let Some(name) = self.panel_preset_name(ui, None) {
                self.value_presets.panel.pending = Some(Pending::Save {
                    name,
                    one_tab: false,
                    tabs: tabs.to_vec(),
                });
                ui.close();
            }
        });
        ui.menu_button(format!("(new, selected tabs for {label})"), |ui| {
            for tab in tabs {
                let mut on = self.value_presets.panel.chosen_tabs.contains(tab);
                if ui.checkbox(&mut on, tab.as_str()).changed() {
                    let chosen = &mut self.value_presets.panel.chosen_tabs;
                    chosen.retain(|t| t != tab);
                    if on {
                        chosen.push(tab.clone());
                    }
                }
            }
            let chosen: Vec<String> = tabs
                .iter()
                .filter(|t| self.value_presets.panel.chosen_tabs.contains(t))
                .cloned()
                .collect();
            ui.gated_ui(
                crate::unavailable::unless(
                    !chosen.is_empty(),
                    "Tick at least one tab to save first",
                ),
                |ui| {
                    if let Some(name) = self.panel_preset_name(ui, None) {
                        self.value_presets.panel.pending = Some(Pending::Save {
                            name,
                            one_tab: false,
                            tabs: chosen.clone(),
                        });
                        ui.close();
                    }
                },
            );
        });
        self.panel_rename_delete(ui, kind, &saved);
    }

    /// (rename) and (delete) over `saved` (index, name).
    fn panel_rename_delete(&mut self, ui: &mut Ui, kind: &str, saved: &[(usize, String)]) {
        ui.gated_ui(
            crate::unavailable::unless(!saved.is_empty(), "No saved presets yet"),
            |ui| {
                ui.menu_button("(rename)", |ui| {
                    for (i, name) in saved {
                        ui.menu_button(name, |ui| {
                            if let Some(new) = self.panel_preset_name(ui, Some((*i, name))) {
                                self.value_presets.panel.store.rename(kind, *i, &new);
                                self.save_panel_presets();
                                ui.close();
                            }
                        });
                    }
                });
                ui.menu_button("(delete)", |ui| {
                    for (i, name) in saved {
                        if ui.button(name).clicked() {
                            self.value_presets.panel.store.delete(kind, *i);
                            self.save_panel_presets();
                            self.status = format!("Deleted preset \"{name}\"");
                            ui.close();
                        }
                    }
                });
            },
        );
    }
}
