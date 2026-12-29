//! The Tool Presets panel (node graph plan 5.1, #1409; spec NG-294,
//! NG-83; Sylvain, 2026-12-19): every tool preset by group, and the
//! selected one's form, in recipe order (UIC-113 rows):
//!
//! - **Preset**: label, id, tooltip, icon, group, Auto-Activate;
//! - **Layers**, in pipe order: each layer's slot and values, moved up or
//!   down, removed, or added from the slots the recipe doesn't use yet;
//! - **Tool**: the tool it starts and the values it sets.
//!
//! Factory presets are read only (their form is greyed, UIC-117) and
//! **Duplicate** makes an editable copy; **Start** runs the preset as its
//! button does; **Delete** removes a user preset; **Graph** shows it on
//! the Schematic (plan 5.2, NG-295). Every change runs an
//! `operandi.toolPreset.*` line (UIC-01) and is one undo step (NG-299:
//! typing in one text field is one step), and the user presets are
//! written to `tool-presets.toml` in the data folder (core
//! tool_preset_user.rs).
//!
//! A user row's form edits a draft: a change is saved at once when the row
//! still checks, and otherwise kept in the form with the reason under it,
//! so typing a new id or label never loses keystrokes.
use crate::unavailable::Gate;
use crate::*;
use operandi_core::tool_preset::{self, PresetRow};
use operandi_core::tool_preset_user as user;

/// Why a factory preset's form is greyed (UIC: greyed controls say why).
const LOCKED: &str = "Factory presets are read only: Duplicate it to make your own";

/// The data folder file's name (`AppPaths::tool_presets`).
#[cfg(test)]
pub(crate) const FILE: &str = "tool-presets.toml";

/// The list's share of the panel's height, at most.
const LIST_SHARE: f32 = 0.4;

/// The panel's state (one per app: the panel shows the same table
/// wherever it docks).
#[derive(Default)]
pub(crate) struct ToolPresetsPanel {
    /// The preset the form shows, by id.
    pub(crate) selected: Option<String>,
    /// The list's search text.
    filter: String,
    /// A user row's edit that doesn't check yet, and why, made when the
    /// user rows were at this generation (an undo since drops it).
    draft: Option<(String, operandi_core::tool_preset_user::Table, String, u64)>,
    /// The user rows' generation last written to the data folder.
    saved: u64,
}

/// Where a user presets file that doesn't read is kept: beside it, under
/// a name no earlier one has taken.
fn unreadable_path(path: &std::path::Path) -> std::path::PathBuf {
    (1..)
        .map(|n: u32| {
            let suffix = if n == 1 {
                String::new()
            } else {
                format!("-{n}")
            };
            path.with_extension(format!("unreadable{suffix}.toml"))
        })
        .find(|p| !p.exists())
        .expect("a free name")
}

impl Operandi {
    /// Launch: the user's presets from the data folder. Rows that don't
    /// read stay in the file (core keeps them). A file that doesn't read
    /// at all is moved aside first, so saving never writes over it.
    pub(crate) fn load_tool_presets(&mut self) {
        let path = self.environment.paths().tool_presets();
        let Ok(bytes) = std::fs::read(&path) else {
            self.tool_presets.saved = user::generation();
            return;
        };
        let read = String::from_utf8(bytes)
            .map_err(|_| "The user tool presets aren't text".to_owned())
            .and_then(|text| user::load_file(&text));
        match read {
            Ok(problems) => {
                if let Some(first) = problems.first() {
                    self.status = format!("A user tool preset was left out: {first}");
                }
            }
            Err(why) => {
                let aside = unreadable_path(&path);
                self.status = match std::fs::rename(&path, &aside) {
                    Ok(()) => format!("{why}. The file was kept as {}", aside.display()),
                    Err(e) => format!("{why}, and it couldn't be moved aside: {e}"),
                };
            }
        }
        self.tool_presets.saved = user::generation();
    }

    /// Once a frame: write the user presets when they changed.
    pub(crate) fn sync_tool_presets(&mut self) {
        let generation = user::generation();
        if generation == self.tool_presets.saved {
            return;
        }
        let path = self.environment.paths().tool_presets();
        let temp = path.with_extension(format!("toml.tmp-{}", std::process::id()));
        match crate::resource_write::write_bytes(&path, &temp, user::file_text().as_bytes()) {
            Ok(()) => self.tool_presets.saved = generation,
            Err(e) => {
                self.status = format!("Couldn't save the user tool presets: {e}");
                // Not again every frame: the next change tries again.
                self.tool_presets.saved = generation;
            }
        }
    }

    /// The panel (`PanelKind::ToolPresets`).
    pub(crate) fn tool_presets_panel(&mut self, ui: &mut Ui, area: Rect) {
        let list_height = (area.height() * LIST_SHARE).max(120.);
        egui::ScrollArea::vertical()
            .id_salt("tool_presets_list")
            .max_height(list_height)
            .show(ui, |ui| self.tool_presets_list(ui));
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("tool_presets_form")
            .show(ui, |ui| self.tool_presets_form(ui));
    }

    /// Every preset, factory groups first, then the user's.
    fn tool_presets_list(&mut self, ui: &mut Ui) {
        let search = ui.add(
            egui::TextEdit::singleline(&mut self.tool_presets.filter)
                .hint_text("Search presets")
                .desired_width(f32::INFINITY),
        );
        crate::numeric_tab::register(ui, &search, None);
        let filter = self.tool_presets.filter.to_lowercase();
        let shown = |r: &PresetRow| {
            filter.is_empty() || r.phrases().any(|p| p.to_lowercase().contains(&filter))
        };
        let users = user::rows();
        let mut groups: Vec<(String, Vec<&PresetRow>)> = Vec::new();
        for row in tool_preset::factory().iter().filter(|r| shown(r)) {
            let group = group_name(&row.group);
            match groups.iter_mut().find(|(g, _)| *g == group) {
                Some((_, rows)) => rows.push(row),
                None => groups.push((group, vec![row])),
            }
        }
        let mut picked = None;
        let mut start = None;
        let mut list = |ui: &mut Ui, title: &str, rows: &[&PresetRow], open: bool| {
            egui::CollapsingHeader::new(title)
                .id_salt(("tool_presets_group", title))
                .default_open(open)
                .show(ui, |ui| {
                    for row in rows {
                        let on = self.tool_presets.selected.as_deref() == Some(row.id.as_str());
                        let r = ui
                            .selectable_label(on, &row.label)
                            .on_hover_text(format!("{}\ntool.set {} on", row.tooltip, row.id));
                        if r.clicked() {
                            picked = Some(row.id.clone());
                        }
                        if r.double_clicked() {
                            start = Some(row.id.clone());
                        }
                    }
                });
        };
        let mine: Vec<&PresetRow> = users.iter().filter(|r| shown(r)).collect();
        list(ui, "User", &mine, true);
        for (group, rows) in &groups {
            list(ui, group, rows, !filter.is_empty());
        }
        if let Some(id) = picked {
            // NG-295: an open Schematic shows it in its unpinned preset tab.
            self.schematics.preset_picked(&id);
            self.tool_presets.selected = Some(id);
            self.tool_presets.draft = None;
        }
        if let Some(id) = start {
            self.execute(&format!("tool.set {id} on"));
        }
    }

    /// The selected preset's buttons and form.
    fn tool_presets_form(&mut self, ui: &mut Ui) {
        use crate::form::rows;
        let Some(id) = self.tool_presets.selected.clone() else {
            rows::note(
                ui,
                "Pick a preset above to see its recipe. Factory presets are read only: \
                 Duplicate one to make your own.",
            );
            return;
        };
        let Some(source) = user::source(&id) else {
            self.tool_presets.selected = None;
            return;
        };
        let editable = user::is_user(&id);
        ui.horizontal(|ui| {
            if ui
                .button("Start")
                .on_hover_text(format!(
                    "Start the preset, as its button does\ntool.set {id} on"
                ))
                .clicked()
            {
                self.execute(&format!("tool.set {id} on"));
            }
            if ui
                .button("Duplicate")
                .on_hover_text("Make your own editable copy\noperandi.toolPreset.duplicate")
                .clicked()
            {
                self.execute(&format!("operandi.toolPreset.duplicate preset:{id}"));
            }
            if ui
                .button("Graph")
                .on_hover_text(format!(
                    "Show the preset's graph on the Schematic\noperandi.graph.openLevel level:preset:{id}"
                ))
                .clicked()
            {
                self.tool_preset_open_graph(&id);
            }
            if editable
                && ui
                    .button("Delete")
                    .on_hover_text("Delete this user preset\noperandi.toolPreset.delete")
                    .clicked()
            {
                self.execute(&format!("operandi.toolPreset.delete preset:{id}"));
            }
        });
        if self
            .tool_presets
            .draft
            .as_ref()
            .is_some_and(|d| d.3 != user::generation())
        {
            self.tool_presets.draft = None;
        }
        let mut table = match &self.tool_presets.draft {
            Some((d, t, _, _)) if *d == id => t.clone(),
            _ => source,
        };
        let before = table.clone();
        ui.gated_ui((!editable).then_some(LOCKED), |ui| {
            crate::presets::tool_presets_form::form(ui, &mut table);
        });
        if let Some((d, _, why, _)) = &self.tool_presets.draft
            && *d == id
        {
            ui.colored_label(ui.visuals().error_fg_color, why);
        }
        if editable && table != before {
            self.tool_preset_edit(&id, table);
        }
    }

    /// Saves a form edit of user row `id` as one undo step, or keeps it
    /// as a draft with the reason it doesn't check yet. Typing in one text
    /// field joins one step (NG-299).
    fn tool_preset_edit(&mut self, id: &str, table: operandi_core::tool_preset_user::Table) {
        let fold = user::source(id).and_then(|old| typed_field(&old, &table));
        let before = user::placed(id);
        // The same function `operandi.toolPreset.save` runs (UIC-01).
        let json = serde_json::to_string(&table).unwrap_or_default();
        match self.tool_preset_save(id, &json) {
            Ok(new_id) => {
                let after = user::placed(&new_id);
                self.tool_presets.draft = None;
                self.tool_presets.selected = Some(new_id);
                let fold = fold.map(|f| format!("{id}:{f}"));
                self.editor
                    .record_tool_presets(EDIT_LABEL, before, after, fold.as_deref());
            }
            Err(why) => {
                self.tool_presets.draft = Some((id.to_owned(), table, why, user::generation()));
            }
        }
    }

    /// `operandi.toolPreset.duplicate / save / delete` (UIC-01: the panel
    /// runs the same lines).
    pub(crate) fn tool_preset_command(&mut self, command: &str, rest: &str) {
        let (preset, row) = split_args(rest);
        let Some(preset) = preset else {
            self.status = format!("{command} needs preset:<id>");
            return;
        };
        // NG-299: the one row the line changes, before and after.
        let duplicating = command == "operandi.toolpreset.duplicate";
        let before = (!duplicating).then(|| user::placed(&preset)).flatten();
        let label = match command {
            "operandi.toolpreset.duplicate" => "Duplicate Tool Preset",
            "operandi.toolpreset.save" => EDIT_LABEL,
            _ => "Delete Tool Preset",
        };
        let mut after = None;
        let result = match command {
            "operandi.toolpreset.duplicate" => user::duplicate(&preset).map(|new_id| {
                self.status = format!("Duplicated {preset} as {new_id}");
                after = user::placed(&new_id);
                self.tool_presets.selected = Some(new_id);
            }),
            "operandi.toolpreset.save" => match row {
                Some(json) => self.tool_preset_save(&preset, &json).map(|new_id| {
                    after = user::placed(&new_id);
                    self.tool_presets.selected = Some(new_id);
                }),
                None => Err("operandi.toolPreset.save needs row:{…} (the whole preset)".into()),
            },
            _ => {
                self.drop_open_preset(&preset);
                user::delete(&preset).map(|()| {
                    self.status = format!("Deleted the tool preset {preset}");
                    if self.tool_presets.selected.as_deref() == Some(preset.as_str()) {
                        self.tool_presets.selected = None;
                    }
                })
            }
        };
        match result {
            // NG-299: one undo step, whichever view made it.
            Ok(()) => {
                self.editor.record_tool_presets(label, before, after, None);
            }
            Err(e) => self.status = e,
        }
    }

    /// Replaces user row `id` with the row `json` gives; returns its id
    /// (an edit may rename it).
    fn tool_preset_save(&mut self, id: &str, json: &str) -> std::result::Result<String, String> {
        let value: serde_json::Value =
            serde_json::from_str(json).map_err(|e| format!("row: isn't a preset: {e}"))?;
        let operandi_core::tool_preset_user::Value::Table(table) =
            operandi_core::tool_preset_user::Value::try_from(value)
                .map_err(|e| format!("row: isn't a preset: {e}"))?
        else {
            return Err("row: is a preset, written {…}".into());
        };
        let new_id = table
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or(id)
            .to_owned();
        if !new_id.eq_ignore_ascii_case(id) {
            // The open preset's session names it by id.
            self.drop_open_preset(id);
        }
        user::save(id, table)?;
        Ok(new_id)
    }

    /// Drops the live tool when it was started by preset `id` (before that
    /// preset goes or changes its id).
    fn drop_open_preset(&mut self, id: &str) {
        if self
            .editor
            .session
            .preset
            .as_ref()
            .is_some_and(|p| p.id.eq_ignore_ascii_case(id))
        {
            self.run(Command::Drop);
        }
    }
}

/// The undo step's name for a change of a preset's row.
const EDIT_LABEL: &str = "Edit Tool Preset";

/// The one text field (`label`, `tooltip`, …) an edit of `old` into `new`
/// changed, when that is all it changed: typing joins one undo step.
fn typed_field(
    old: &operandi_core::tool_preset_user::Table,
    new: &operandi_core::tool_preset_user::Table,
) -> Option<&'static str> {
    const TEXT: [&str; 5] = ["label", "id", "tooltip", "icon", "group"];
    let changed: Vec<&String> = old
        .keys()
        .chain(new.keys())
        .filter(|k| old.get(*k) != new.get(*k))
        .collect();
    match changed.as_slice() {
        [k, ..] if changed.iter().all(|c| c == k) => {
            TEXT.iter().find(|t| **t == k.as_str()).copied()
        }
        _ => None,
    }
}

/// `preset:<id>` and `row:<json to the end of the line>`.
fn split_args(rest: &str) -> (Option<String>, Option<String>) {
    let (head, row) = match rest.find("row:") {
        Some(at) => (&rest[..at], Some(rest[at + 4..].trim().to_owned())),
        None => (rest, None),
    };
    let preset = head
        .split_whitespace()
        .find_map(|w| w.strip_prefix("preset:"))
        .or_else(|| head.split_whitespace().next())
        .map(str::to_owned);
    (preset, row)
}

/// A factory group's heading: its tab, e.g. `deform.soft` → "Deform".
fn group_name(group: &str) -> String {
    let tab = group.split('.').next().unwrap_or(group);
    let mut chars = tab.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => "Other".to_owned(),
    }
}
