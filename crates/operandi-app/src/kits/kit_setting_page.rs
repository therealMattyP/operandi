//! Preferences > Kits > a kit's name: the page a kit's `[[setting]]` rows
//! make (core `kit_setting_rows`; KIT-4: kits describe forms, the app draws
//! them). The rows are drawn by the shared form (UIC-125), and each edit
//! runs `pref.value kit.<kit id>.<key>` (UIC-165), so the page, scripts and
//! the bridge set a kit's preferences the same way. A page is there while
//! its kit is on (`sync_kit_ui`).
use crate::file_chooser::{Choose, Purpose, panel_start};
use crate::kit_import_ui::{option_values, rows};
use crate::settings::preferences::Page;
use crate::*;
use operandi_core::kits::kit_setting_rows::{self, KitSettings, SettingDecl};
use serde_json::Value;
use std::collections::BTreeMap;

/// What `pref.value` names of kits start with.
const PREFIX: &str = "kit.";

/// The key of the Browse… button under file row `key`.
const BROWSE: &str = "browse:";

/// Edits of a press that isn't over (a dragged number), by kit and key:
/// they are kept once it ends, not on every move.
pub(crate) type Edits = BTreeMap<(String, String), form::Value>;

/// A form value from a row's kept value ([`rows`] has the units).
pub(super) fn form_value(row: &SettingDecl, value: &Value) -> form::Value {
    let number = value.as_f64().unwrap_or(0.);
    match row.kind.as_str() {
        "check" => form::Value::Bool(value.as_bool().unwrap_or(false)),
        "choice" => form::Value::Choice(value.as_u64().unwrap_or(0) as usize),
        "text" | "file" => form::Value::Text(value.as_str().unwrap_or("").to_owned()),
        "angle" => form::Value::Number(number.to_degrees()),
        "percent" => form::Value::Number(number * 100.),
        _ => form::Value::Number(number),
    }
}

/// The value a row's form value is kept as.
pub(super) fn kept_value(row: &SettingDecl, value: form::Value) -> Option<Value> {
    let field = [row.field()];
    let mut values = form::Values::defaults(&rows(&field));
    values.set(&row.key, value);
    option_values(&field, &values).remove(&row.key)
}

/// `row`'s form row, with the range of a number that isn't whole.
fn form_row(row: &SettingDecl) -> Option<form::Row> {
    let made = rows(&[row.field()]).pop()?;
    if row.kind == "count" || (row.min.is_none() && row.max.is_none()) {
        return Some(made);
    }
    let shown = |limit: f64| match row.kind.as_str() {
        "angle" => limit.to_degrees(),
        "percent" => limit * 100.,
        _ => limit,
    };
    Some(made.range(
        row.min.map_or(f64::NEG_INFINITY, shown),
        row.max.map_or(f64::INFINITY, shown),
    ))
}

/// The page's sections: rows without one first, then each in the order the
/// kit first names it (UIC-105).
fn sections(settings: &KitSettings) -> Vec<form::panel::Section> {
    let mut plain = Vec::new();
    let mut named: Vec<(&str, Vec<form::Row>)> = Vec::new();
    for row in &settings.rows {
        let into = match row.section.as_deref() {
            None => &mut plain,
            Some(name) => {
                let at = named.iter().position(|(n, _)| *n == name);
                let at = at.unwrap_or_else(|| {
                    named.push((name, Vec::new()));
                    named.len() - 1
                });
                &mut named[at].1
            }
        };
        into.extend(form_row(row));
        if row.kind == "file" {
            let button = form::Row::button(&format!("{BROWSE}{}", row.key), "Browse…");
            into.push(button);
        }
    }
    let mut all = vec![form::panel::Section::plain(plain)];
    all.extend(
        named
            .into_iter()
            .map(|(name, rows)| form::panel::Section::new(name, rows)),
    );
    all
}

/// `text` as one word of a command line, whatever is in it: in quotes, a
/// quote itself in braces.
pub(super) fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"{\"}\""))
}

impl Operandi {
    /// The pages this app's kits have, by name: kit ids and names.
    pub(crate) fn kit_setting_pages(&self) -> Vec<(String, String)> {
        let mut pages: Vec<(String, String)> = self
            .kit_ui
            .panel_kits
            .iter()
            .filter_map(|id| kit_setting_rows::kit(id))
            .map(|settings| (settings.kit, settings.name))
            .collect();
        pages.sort_by_key(|(_, name)| name.to_lowercase());
        pages
    }

    /// The Kits group of the Preferences window's list, while a kit has a
    /// page.
    pub(crate) fn kit_setting_page_list(&mut self, ui: &mut egui::Ui, pages: &[(String, String)]) {
        if pages.is_empty() {
            return;
        }
        ui.label("Kits");
        ui.indent("preferences-kits", |ui| {
            for (id, name) in pages {
                let shown = &mut self.preferences_ui;
                let here = shown.page == Page::Kit && shown.kit == *id;
                ui.push_id(id, |ui| {
                    if ui.selectable_label(here, name).clicked() {
                        shown.page = Page::Kit;
                        shown.kit.clone_from(id);
                    }
                });
            }
        });
    }

    /// The chosen kit's page.
    pub(crate) fn kit_setting_page(&mut self, ui: &mut egui::Ui) {
        let id = self.preferences_ui.kit.clone();
        let Some(settings) = kit_setting_rows::kit(&id) else {
            form::rows::note(ui, "This kit is off.");
            return;
        };
        // Read as it is drawn, so what the kit sets meanwhile shows.
        let kept = match settings.values(&self.environment.paths().kit_settings()) {
            Ok(kept) => kept,
            Err(error) => {
                form::rows::note(ui, &error);
                return;
            }
        };
        let sections = sections(&settings);
        let all: Vec<form::Row> = sections.iter().flat_map(|s| s.rows.clone()).collect();
        let mut values = form::Values::defaults(&all);
        for row in &settings.rows {
            let edit = self
                .kit_ui
                .setting_edits
                .get(&(id.clone(), row.key.clone()));
            let value = edit
                .cloned()
                .unwrap_or_else(|| form_value(row, &kept[&row.key]));
            values.set(&row.key, value);
        }
        let tabs = [form::panel::Tab::new(&settings.name, sections)];
        let changed = self.kept_form_panel(
            ui,
            &format!("kit-settings/{id}"),
            &tabs,
            &mut values,
            |_| {},
        );
        for key in changed {
            if let Some(file) = key.strip_prefix(BROWSE) {
                self.browse_kit_setting(&settings, file, values.text(file));
            } else if let Some(value) = values.get(&key) {
                self.kit_ui
                    .setting_edits
                    .insert((id.clone(), key), value.clone());
            }
        }
    }

    /// Keeps the page's edits once the press that makes them is over.
    pub(crate) fn keep_kit_setting_edits(&mut self, pressed: bool) {
        if pressed {
            return;
        }
        for ((kit, key), value) in std::mem::take(&mut self.kit_ui.setting_edits) {
            let settings = kit_setting_rows::kit(&kit);
            if let Some(row) = settings.as_ref().and_then(|s| s.row(&key))
                && let Some(value) = kept_value(row, value)
            {
                self.set_kit_setting(&kit, row, &value);
            }
        }
    }

    fn set_kit_setting(&mut self, kit: &str, row: &SettingDecl, value: &Value) {
        let text = quoted(&row.text(value));
        self.execute(&format!(
            "pref.value {PREFIX}{kit}.{} value:{text}",
            row.key
        ));
    }

    /// Browse… under file row `key`: a file panel that starts where the
    /// path points.
    fn browse_kit_setting(&mut self, settings: &KitSettings, key: &str, current: &str) {
        let Some(row) = settings.row(key) else {
            return;
        };
        let (folder, name) = panel_start(current);
        let request = Choose::KitFile {
            folder,
            name,
            title: row.label.clone(),
            extensions: row.extensions.clone(),
            save: false,
            pick_folder: row.folder,
        };
        let purpose = Purpose::KitSettingFile(settings.kit.clone(), row.key.clone());
        if !self.choose(request, purpose) {
            self.status = format!("No file panel here: type the path into {}", row.label);
        }
    }

    /// The path chosen with Browse….
    pub(crate) fn kit_setting_file_chosen(&mut self, kit: &str, key: &str, path: &std::path::Path) {
        let settings = kit_setting_rows::kit(kit);
        if let Some(row) = settings.as_ref().and_then(|s| s.row(key)) {
            self.set_kit_setting(kit, row, &Value::from(path.to_string_lossy()));
        }
    }

    /// `pref.value kit.<kit id>.<key> <value|?>`; false when `name` isn't a
    /// kit's.
    pub(crate) fn kit_pref_value(&mut self, name: &str, value: &str) -> bool {
        let ours = name.get(..PREFIX.len());
        if !ours.is_some_and(|p| p.eq_ignore_ascii_case(PREFIX)) {
            return false;
        }
        match self.kit_pref_answer(&name[PREFIX.len()..], value) {
            Ok(status) => self.status = status,
            Err(error) => {
                self.status.clone_from(&error);
                self.last_failure = Some(error);
            }
        }
        true
    }

    fn kit_pref_answer(&mut self, name: &str, value: &str) -> Result<String> {
        let (settings, row) = self.kit_pref_row(name)?;
        let folder = self.environment.paths().kit_settings();
        if value == "?" {
            return Ok(row.text(&settings.values(&folder)?[&row.key]));
        }
        if kit_setting_rows::set(&folder, &settings.kit, &row.key, Some(row.parse(value)?))? {
            let changes = &mut self.kit_pythons.changes;
            changes.setting_changed(&settings.kit, &row.key);
        }
        Ok("Ready".into())
    }

    /// The value of preference `kit.<kit id>.<key>`, a choice by its name;
    /// `None` when `name` isn't a kit's.
    pub(crate) fn kit_pref_read(&self, name: &str) -> Option<Result<Value>> {
        let ours = name.get(..PREFIX.len())?.eq_ignore_ascii_case(PREFIX);
        ours.then(|| {
            let (settings, row) = self.kit_pref_row(&name[PREFIX.len()..])?;
            let folder = self.environment.paths().kit_settings();
            let value = settings.values(&folder)?[&row.key].clone();
            Ok(match row.kind.as_str() {
                "choice" => row.text(&value).into(),
                _ => value,
            })
        })
    }

    /// The kit and the row that `<kit id>.<key>` names.
    fn kit_pref_row(&self, name: &str) -> Result<(KitSettings, SettingDecl)> {
        let (kit, key) = name.split_once('.').unwrap_or((name, ""));
        let settings = kit_setting_rows::kit(&kit.to_ascii_lowercase())
            .filter(|s| self.kit_ui.panel_kits.contains(&s.kit))
            .ok_or_else(|| format!("No kit \"{kit}\" that is on has preferences"))?;
        let row = settings.row(key).cloned().ok_or_else(|| {
            let names: Vec<String> = settings
                .rows
                .iter()
                .map(|r| format!("{PREFIX}{}.{}", settings.kit, r.key))
                .collect();
            format!(
                "No preference \"{PREFIX}{name}\"; the kit has {}",
                names.join(", ")
            )
        })?;
        Ok((settings, row))
    }

    /// Puts kit `kit`'s page back to the kit's defaults (Reset Panel).
    pub(crate) fn reset_kit_settings(&mut self, kit: &str) -> std::io::Result<()> {
        self.kit_ui.setting_edits.clear();
        let folder = self.environment.paths().kit_settings();
        if let Some(settings) = kit_setting_rows::kit(kit) {
            for key in settings.reset(&folder).map_err(std::io::Error::other)? {
                self.kit_pythons.changes.setting_changed(kit, &key);
            }
        }
        Ok(())
    }
}
