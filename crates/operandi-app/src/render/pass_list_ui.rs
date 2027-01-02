//! The Render Passes panel's List view and its file and capture tools
//! (#2009).
//!
//! - **List**: every pass group as a tree, with **Passes**, **Items** and
//!   **Channels** under it and no values, for an overview of what each
//!   group is made of. It is the Groups panel's pass group rows
//!   (pass_group_tree_ui.rs, #188) in the Render Passes panel: the same
//!   clicks, menus and renames, and items or channels dragged onto a
//!   group's rows join it.
//! - **⋯ › Export CSV… / Import CSV…** on the file panel. Import shows
//!   what would change first (a dry run) and imports on OK.
//! - **Rec**, **Snapshot** and **Passes From Selected Items** as buttons:
//!   they were commands only until now.
use crate::Operandi;
use crate::file_chooser::{Choose, Purpose};
use crate::groups_ui::GroupKey;
use crate::tree_list::{self, Column, Heading, TreeEvent, TreeHooks, TreeSpec};
use crate::unavailable::Gate;
use eframe::egui::{self, RichText, Ui};
use std::path::{Path, PathBuf};

/// What the Render Passes panel shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PassView {
    /// One column per pass, one row per channel, with values.
    #[default]
    Table,
    /// Pass groups with their passes, items and channels, no values.
    List,
    /// Combinations of passes across groups.
    Combinations,
}

/// A CSV import waiting for OK: the dry run's report.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CsvPreview {
    pub group: u64,
    pub path: PathBuf,
    /// What would change, or why it can't be imported.
    pub report: Result<String, String>,
}

/// `{text}` when the command line needs grouping marks.
fn arg(text: &str) -> String {
    if text.is_empty() || text.contains([' ', '{', '}', '"', '\t', ',']) {
        format!("{{{}}}", text.replace(['{', '}'], ""))
    } else {
        text.to_owned()
    }
}

/// The List view's columns: the active pass's eye, then Name.
fn list_spec() -> TreeSpec {
    TreeSpec {
        id: "passes-list-tree",
        columns: vec![
            Column::state(
                Heading::Eye,
                "The active pass · click to switch, again to deactivate the group",
            ),
            Column::name(),
        ],
        own_search: false,
        last_fills: false,
    }
}

/// The List view's right-click menus: the Groups panel's pass group menus.
struct ListHooks<'a> {
    app: &'a mut Operandi,
    selection: Vec<u64>,
}

impl TreeHooks<GroupKey> for ListHooks<'_> {
    fn has_row_menu(&self, _key: GroupKey) -> bool {
        self.app.editor.session.live.is_none()
    }
    fn row_menu(&mut self, ui: &mut Ui, key: GroupKey, rename: &mut dyn FnMut()) {
        self.app.menu_owned_input = true;
        let selection = self.selection.clone();
        self.app.pass_group_menu(ui, key, &selection, rename);
    }
}

impl Operandi {
    /// The List view: pass groups, their passes, items and channels.
    pub(crate) fn pass_list_view(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.editor.scene.render_passes.groups.is_empty() {
            ui.weak(
                "No pass group yet. Name one and press New Group, then drag items \
                 and channel labels onto it here.",
            );
            return;
        }
        ui.weak("Drag items (Items list, 3D view) or channel labels onto a group to add them.");
        let selection = self.editor.scene.picked_items();
        let rows = self.pass_group_rows(&ctx, &selection);
        let mut state = std::mem::take(&mut self.passes_ui.list);
        let mut editors = std::mem::take(&mut self.text_editors);
        let mut hooks = ListHooks {
            app: self,
            selection,
        };
        let events = tree_list::show(
            ui,
            &list_spec(),
            &mut state,
            &rows,
            &mut hooks,
            &mut editors,
        );
        self.text_editors = editors;
        self.passes_ui.list = state;
        self.pass_group_drops(ui);
        for event in events {
            match event {
                TreeEvent::Click { key, how } => self.pass_group_click(key, how),
                TreeEvent::Disclosure { key, .. } => Operandi::pass_group_disclosure(&ctx, key),
                TreeEvent::Rename { key, name } => self.pass_group_rename(key, &name),
                TreeEvent::Toggle { key, .. } => self.pass_group_toggle(key),
                TreeEvent::DoubleClick(_)
                | TreeEvent::Attributes(_)
                | TreeEvent::Sweep { .. }
                | TreeEvent::Drop { .. }
                | TreeEvent::Delete(_) => {}
            }
        }
    }

    /// The pass group under `pos` in the List view, while it shows.
    pub(crate) fn pass_list_row_at(&self, pos: egui::Pos2) -> Option<(u64, egui::Rect)> {
        if self.passes_ui.view != PassView::List
            || !self.front_panel(crate::panel_registry::PanelKind::RenderPasses)
        {
            return None;
        }
        let rects = &self.passes_ui.list.rects;
        let (key, _) = rects
            .iter()
            .find(|(key, rect)| Operandi::is_pass_key(*key) && rect.contains(pos))?;
        let gid = key.pass_group();
        let group = rects
            .iter()
            .find(|(k, _)| *k == GroupKey::PassGroup(gid))
            .map(|(_, r)| *r)?;
        Some((gid, group))
    }

    /// Rec in the toolbar: on, every channel you change joins the group.
    pub(crate) fn pass_rec_button(&mut self, ui: &mut Ui, gid: u64, lines: &mut Vec<String>) {
        let anim = &self.editor.anim;
        let on = anim.pass_recording.is_some();
        let text = if on {
            RichText::new(format!("⏺ Rec ({})", anim.pass_recorded)).color(egui::Color32::RED)
        } else {
            RichText::new("⏺ Rec")
        };
        if ui
            .selectable_label(on, text)
            .on_hover_text(
                "While on, every channel you change joins the pass group. With a pass \
                 active your change goes into that pass and the old value stays the base. \
                 Press again to stop.",
            )
            .clicked()
        {
            lines.push(format!("operandi.pass.record group:{gid} enable:{}", !on));
        }
    }

    /// The ⋯ menu's file and capture entries for group `gid`.
    pub(crate) fn pass_group_extras(&mut self, ui: &mut Ui, gid: u64, lines: &mut Vec<String>) {
        if ui
            .button("Export CSV…")
            .on_hover_text("One row per channel, one column per pass (comma separated)")
            .clicked()
        {
            self.ask_pass_csv(gid, true, false);
            ui.close();
        }
        if ui
            .button("Export CSV for Excel (Semicolons)…")
            .on_hover_text(
                "Semicolons and decimal commas: what a spreadsheet set to German opens as columns",
            )
            .clicked()
        {
            self.ask_pass_csv(gid, true, true);
            ui.close();
        }
        if ui
            .button("Import CSV…")
            .on_hover_text(
                "Read values back as a patch: an empty cell or ~ leaves a value, ! clears it. \
                 Shows what changes before importing.",
            )
            .clicked()
        {
            self.ask_pass_csv(gid, false, false);
            ui.close();
        }
        ui.separator();
        let items = self.editor.scene.picked_items();
        let channels = self.editor.anim.selected_channels.len();
        if ui
            .gated(
                crate::unavailable::unless(
                    items.len() > 1
                        || self
                            .editor
                            .scene
                            .pass_group(gid)
                            .is_some_and(|g| g.items.len() > 1),
                    "Select two or more items (or give the group Items)",
                ),
                egui::Button::new("Passes From Selected Items"),
            )
            .on_hover_text(
                "One pass per item, named after it, showing that item and hiding the others",
            )
            .clicked()
        {
            lines.push(format!("operandi.pass.fromItems group:{gid}"));
            ui.close();
        }
        if ui
            .gated(
                crate::unavailable::unless(
                    !items.is_empty() || channels > 0,
                    "Select channels or items first",
                ),
                egui::Button::new("Snapshot"),
            )
            .on_hover_text(
                "A new pass in the Snapshots group holding the current values of the \
                 selected channels and the selected items' position, rotation and scale",
            )
            .clicked()
        {
            lines.push("operandi.pass.snapshot".into());
            ui.close();
        }
    }

    /// Opens the file panel for a CSV of group `gid`: where to export it
    /// (`semicolon`: for a German spreadsheet), or which file to import.
    pub(crate) fn ask_pass_csv(&mut self, gid: u64, export: bool, semicolon: bool) {
        let Some(g) = self.editor.scene.pass_group(gid) else {
            return;
        };
        let (folder, _) = crate::file_chooser::split(&self.save_dialog_default());
        let name = export.then(|| format!("{}.csv", render_passes_file_part(&g.name)));
        let title = if export {
            "Export Pass Group as CSV"
        } else {
            "Import Pass Values from CSV"
        };
        let request = Choose::PassCsv {
            folder,
            title,
            name,
        };
        let purpose = Purpose::PassCsv {
            group: gid,
            export,
            semicolon,
        };
        if !self.choose(request, purpose) {
            self.status = format!(
                "{title}: no file panel here; type operandi.passGroup.{} path:<file>",
                if export { "exportCsv" } else { "importCsv" }
            );
        }
    }

    /// The file panel's answer: export now, or dry-run the import and
    /// wait for OK in the panel.
    pub(crate) fn pass_csv_chosen(
        &mut self,
        group: u64,
        export: bool,
        semicolon: bool,
        path: &Path,
    ) {
        let file = arg(&path.display().to_string());
        if export {
            let semi = if semicolon { " semicolon:true" } else { "" };
            self.execute(&format!(
                "operandi.passGroup.exportCsv group:{group} path:{file}{semi}"
            ));
            return;
        }
        if self.refuse_empty_file("Import CSV", path) {
            return;
        }
        let line = format!(
            "operandi.passGroup.importCsv group:{group} path:{file} create:true dryRun:true"
        );
        let report = match self.execute_reporting(self.history.ui_source, &line) {
            Ok(()) => Ok(self
                .editor
                .anim
                .note
                .take()
                .unwrap_or_else(|| "Nothing changes".into())),
            Err(e) => Err(e),
        };
        self.passes_ui.csv_preview = Some(CsvPreview {
            group,
            path: path.to_path_buf(),
            report,
        });
    }

    /// The import waiting for OK, above the table: what changes, Import
    /// and Cancel.
    pub(crate) fn pass_csv_preview(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let Some(p) = self.passes_ui.csv_preview.clone() else {
            return;
        };
        let group = self
            .editor
            .scene
            .pass_group(p.group)
            .map(|g| g.name.clone());
        let file = p
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "Import {file} into {}",
                    group.as_deref().unwrap_or("(group gone)")
                ))
                .strong(),
            );
            match &p.report {
                Ok(report) => {
                    ui.label(report.trim_start_matches("Dry run: "));
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().warn_fg_color, e);
                }
            }
            ui.horizontal(|ui| {
                let can = p.report.is_ok() && group.is_some();
                if ui
                    .gated(
                        crate::unavailable::unless(can, "The file can't be imported"),
                        egui::Button::new("Import"),
                    )
                    .on_hover_text("One undo step; passes the file names are made")
                    .clicked()
                {
                    lines.push(format!(
                        "operandi.passGroup.importCsv group:{} path:{} create:true",
                        p.group,
                        arg(&p.path.display().to_string())
                    ));
                    self.passes_ui.csv_preview = None;
                }
                if ui.button("Cancel").clicked() {
                    self.passes_ui.csv_preview = None;
                }
            });
        });
    }
}

/// A group name as a file name.
fn render_passes_file_part(name: &str) -> String {
    let part = operandi_core::render_passes::safe_file_part(name);
    if part.is_empty() {
        "Passes".into()
    } else {
        part
    }
}
