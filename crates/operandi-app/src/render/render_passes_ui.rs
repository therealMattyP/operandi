//! The Render Passes panel and pass batch renders (render_passes.rs in
//! core holds the data and commands).
//!
//! The panel follows Leonard Billeke's PassMonkey kit: a table with one column per
//! pass and one row per channel. A cell is bright when the pass stores a
//! value and dim and italic when it inherits the base. Typing into a cell
//! stores the value in that pass without switching passes. The Active row
//! switches passes, the Render row picks what a batch render includes.
//! A second view lists the pass groups with their passes, items and
//! channels and no values (pass_list_ui.rs); a third builds combinations
//! of passes across groups.
//!
//! Every edit runs as a command line, so it lands in the Command History
//! and undoes like any other.
use crate::Operandi;
use crate::pass_list_ui::{CsvPreview, PassView};
use crate::unavailable::Gate;
use eframe::egui::{self, RichText, Ui};
use operandi_core::render_camera_channel;
use operandi_core::render_passes::{self, ChannelAddr, PassBatch, PassGroup, PassRequest};
use operandi_core::shots::shot_activate;
use std::path::PathBuf;

/// The panel's view state (not saved with the scene).
#[derive(Default)]
pub(crate) struct PassesUi {
    /// The table, the list or the combinations.
    pub view: PassView,
    /// The List view's tree (pass_list_ui.rs).
    pub list: Box<crate::tree_list::TreeState<crate::groups_ui::GroupKey>>,
    /// A CSV import waiting for OK.
    pub csv_preview: Option<CsvPreview>,
    pub filter: String,
    /// Hide channels no pass stores.
    pub overrides_only: bool,
    /// Hide rows where every pass shows the same value.
    pub differences_only: bool,
    /// Tint cells whose value differs from the base.
    pub highlight: bool,
    /// ▶ Render renders each pass over the current frame range.
    pub frames: bool,
    /// Passes down the side, channels across.
    pub as_rows: bool,
    /// The cell being typed into: pass, channel, text.
    editing: Option<(u64, ChannelAddr, String)>,
    /// The pass header being renamed: pass, text.
    renaming: Option<(u64, String)>,
    /// A copied cell value.
    clipboard: Option<String>,
    /// The name fields of the small forms.
    new_group: String,
    to_group: String,
    /// The custom combination being built: a pass per category.
    picks: Vec<Option<u64>>,
    /// The running batch render.
    pub job: Option<PassJob>,
}

/// A pass batch render in progress (one picture per run).
pub(crate) struct PassJob {
    batch: PassBatch,
    folder: PathBuf,
    next: usize,
    /// `RenderState::finished` when the current picture started.
    started: Option<u64>,
    /// The passes active before, put back at the end.
    restore: Vec<(u64, Option<u64>)>,
    /// History mark at the start: the batch's switches fold into one step.
    mark: u64,
    pub written: Vec<PathBuf>,
    cancel: bool,
    /// The time to go back to when the batch rendered frames.
    restore_time: Option<operandi_core::time_tick::Tick>,
    /// Before a shot list batch: the shot entered (entered again at the
    /// end; `None`: the batch leaves its shot) and the selected row.
    restore_shot: Option<(Option<u64>, Option<u64>)>,
    /// The action each actor played before a shot list batch.
    restore_actions: Vec<(u64, Option<u64>)>,
}

impl PassJob {
    /// Pictures done and in all.
    pub fn progress(&self) -> (usize, usize) {
        (self.next, self.batch.pictures())
    }
}

/// `{text}` when the command line needs grouping marks.
fn arg(text: &str) -> String {
    if text.is_empty() || text.contains([' ', '{', '}', '"', '\t']) {
        format!("{{{}}}", text.replace(['{', '}'], ""))
    } else {
        text.to_owned()
    }
}

/// One table row's channel and its values across `passes`.
struct Row {
    addr: ChannelAddr,
    label: String,
    owner: String,
    /// Per pass: value and whether the pass stores it.
    cells: Vec<Option<(String, bool)>>,
    base: Option<String>,
    /// Enum names, when the channel is one.
    choices: Option<&'static [&'static str]>,
    boolean: bool,
}

impl Operandi {
    // ------------------------------------------------------------ panel

    /// The Render Passes panel (PanelKind::RenderPasses).
    pub(crate) fn render_passes_panel(&mut self, ui: &mut Ui, _area: egui::Rect) {
        let mut lines: Vec<String> = Vec::new();
        self.passes_toolbar(ui, &mut lines);
        ui.separator();
        self.pass_csv_preview(ui, &mut lines);
        match self.passes_ui.view {
            PassView::Table => self.pass_table(ui, &mut lines),
            PassView::List => self.pass_list_view(ui),
            PassView::Combinations => self.combinations_view(ui, &mut lines),
        }
        for line in lines {
            self.execute(&line);
        }
    }

    fn passes_toolbar(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let scene = &self.editor.scene;
        let groups: Vec<(u64, String, bool)> = scene
            .render_passes
            .groups
            .iter()
            .map(|g| (g.id, g.name.clone(), g.output))
            .collect();
        let current = scene.current_pass_group().map(|g| (g.id, g.name.clone()));
        let busy = self.passes_ui.job.is_some();
        ui.horizontal_wrapped(|ui| {
            let view = &mut self.passes_ui.view;
            ui.selectable_value(view, PassView::Table, "Passes")
                .on_hover_text("The pass table: channels down, passes across, with values");
            ui.selectable_value(view, PassView::List, "List")
                .on_hover_text(
                    "Every pass group with its passes, items and channels, without values; \
                     drag items and channels onto a group to add them",
                );
            ui.selectable_value(view, PassView::Combinations, "Combinations")
                .on_hover_text("Combine one pass of each of several groups and render them");
            ui.separator();
            crate::controls::dropdown::ComboBox::from_id_salt("passes-group")
                .selected_text(current.as_ref().map_or("(no group)", |c| c.1.as_str()))
                .show_ui(ui, |ui| {
                    for (id, name, output) in &groups {
                        let label = if *output {
                            format!("{name} (output)")
                        } else {
                            name.clone()
                        };
                        if ui
                            .selectable_label(current.as_ref().is_some_and(|c| c.0 == *id), label)
                            .clicked()
                        {
                            lines.push(format!("operandi.passGroup.current group:{id}"));
                        }
                    }
                })
                .response
                .on_hover_text("Pass group: the table shows its passes");
            let draft = &mut self.passes_ui.new_group;
            if draft.is_empty() {
                *draft = "Passes".into();
            }
            let field = ui.add(crate::controls::field_edit::singleline(draft).desired_width(90.));
            self.text_editors.insert(field.id);
            crate::numeric_tab::register(ui, &field, Some(draft.as_str()));
            let selected = self.editor.anim.selected_channels.len();
            if ui
                .button("New Group")
                .on_hover_text(format!(
                    "A pass group with the selected channels ({selected}); add more later"
                ))
                .clicked()
            {
                lines.push(format!(
                    "operandi.passGroup.create name:{}",
                    arg(self.passes_ui.new_group.trim())
                ));
            }
            if let Some((gid, _)) = &current {
                self.pass_group_actions(ui, *gid, selected, lines);
            }
            ui.separator();
            self.passes_render_buttons(ui, busy, current.as_ref().map(|(g, _)| *g), lines);
        });
        if self.passes_ui.view == PassView::Table {
            ui.horizontal_wrapped(|ui| {
                ui.label("Filter");
                let f = ui.add(
                    crate::controls::field_edit::singleline(&mut self.passes_ui.filter)
                        .desired_width(110.)
                        .hint_text("channel or pass"),
                );
                self.text_editors.insert(f.id);
                crate::numeric_tab::register(ui, &f, Some(self.passes_ui.filter.as_str()));
                ui.checkbox(&mut self.passes_ui.overrides_only, "overrides only")
                    .on_hover_text("Hide channels no pass stores");
                ui.checkbox(&mut self.passes_ui.differences_only, "differences only")
                    .on_hover_text("Hide rows where every pass shows the same value");
            });
        }
    }

    /// The current pass group's ⋯ menu and Channels picker.
    fn pass_group_actions(
        &mut self,
        ui: &mut Ui,
        gid: u64,
        selected: usize,
        lines: &mut Vec<String>,
    ) {
        let gid = &gid;
        ui.menu_button("⋯", |ui| {
            if ui
                .gated(
                    crate::unavailable::unless(
                        selected > 0,
                        "Select channels first (click their labels)",
                    ),
                    egui::Button::new(format!("Add Selected Channels ({selected})")),
                )
                .clicked()
            {
                lines.push(format!("operandi.passGroup.addChannels group:{gid}"));
                ui.close();
            }
            if ui
                .gated(
                    crate::unavailable::unless(
                        selected > 0,
                        "Select channels first (click their labels)",
                    ),
                    egui::Button::new(format!("Remove Selected Channels ({selected})")),
                )
                .clicked()
            {
                lines.push(format!("operandi.passGroup.removeChannels group:{gid}"));
                ui.close();
            }
            // #188: the group's own item list (also in the Groups panel).
            let items = self.editor.scene.selected_items();
            let ids = items
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let n = items.len();
            if ui
                .gated(
                    crate::unavailable::unless(n > 0, "Select some items first"),
                    egui::Button::new(format!("Add Selected Items ({n})")),
                )
                .on_hover_text("Add the selected items to the group's Items")
                .clicked()
            {
                lines.push(format!(
                    "operandi.passGroup.addItems group:{gid} items:{ids}"
                ));
                ui.close();
            }
            if ui
                .gated(
                    crate::unavailable::unless(n > 0, "Select some items first"),
                    egui::Button::new(format!("Remove Selected Items ({n})")),
                )
                .on_hover_text("Take the selected items out of the group's Items")
                .clicked()
            {
                lines.push(format!(
                    "operandi.passGroup.removeItems group:{gid} items:{ids}"
                ));
                ui.close();
            }
            ui.separator();
            self.pass_group_extras(ui, *gid, lines);
            ui.separator();
            if ui.button("Sort Passes A–Z (changes the scene)").clicked() {
                lines.push(format!("operandi.pass.sort group:{gid}"));
                ui.close();
            }
            if ui.button("Make Pass Names Unique").clicked() {
                lines.push(format!("operandi.pass.uniqueNames group:{gid}"));
                ui.close();
            }
            if ui.button("Deactivate Passes").clicked() {
                lines.push(format!("operandi.pass.activate group:{gid} pass:none"));
                ui.close();
            }
            ui.separator();
            ui.checkbox(&mut self.passes_ui.as_rows, "Passes as Rows");
            ui.checkbox(&mut self.passes_ui.highlight, "Highlight Differences");
            ui.separator();
            if ui.button("Shared Channels…").clicked() {
                let shared = self.editor.scene.shared_pass_channels();
                self.status = if shared.is_empty() {
                    "No channel is in more than one pass group".into()
                } else {
                    shared
                        .iter()
                        .map(|(a, g)| {
                            format!("{} in {}", a.label(&self.editor.scene), g.join(", "))
                        })
                        .collect::<Vec<_>>()
                        .join(" · ")
                };
                ui.close();
            }
            if ui.button("Delete Group").clicked() {
                lines.push(format!("operandi.passGroup.delete group:{gid}"));
                ui.close();
            }
        });
        if ui
            .button("+ Pass")
            .on_hover_text("A new pass; it stores nothing yet")
            .clicked()
        {
            lines.push(format!("operandi.pass.create group:{gid}"));
        }
        let gid = *gid;
        self.pass_rec_button(ui, gid, lines);
        ui.menu_button("Channels ▾", |ui| self.channel_picker(ui, gid, lines))
            .response
            .on_hover_text(
                "Every channel of the selected items, the selected shader layers \
                 and the scene: tick one to add it to the group, untick to remove it",
            );
    }

    /// The toolbar's Render (or Stop) button and its Frames switch.
    fn passes_render_buttons(
        &mut self,
        ui: &mut Ui,
        busy: bool,
        current: Option<u64>,
        lines: &mut Vec<String>,
    ) {
        if busy {
            let (done, all) = self
                .passes_ui
                .job
                .as_ref()
                .map_or((0, 0), PassJob::progress);
            ui.label(format!("Rendering {done}/{all}"));
            if ui
                .button("Stop")
                .on_hover_text("Stop after the current picture")
                .clicked()
            {
                lines.push("operandi.pass.render cancel:true".into());
            }
        } else if self.passes_ui.view == PassView::Combinations {
            let n = self
                .editor
                .scene
                .render_passes
                .combinations
                .iter()
                .filter(|c| c.render)
                .count();
            if ui
                .gated(
                    crate::unavailable::unless(n > 0, "Tick Render for at least one"),
                    egui::Button::new(format!("▶ Render ({n})")),
                )
                .on_hover_text("Render every ticked combination, one picture each")
                .clicked()
            {
                let frames = if self.passes_ui.frames {
                    " frames:true"
                } else {
                    ""
                };
                lines.push(format!("operandi.pass.render combinations:true{frames}"));
            }
            ui.checkbox(&mut self.passes_ui.frames, "Frames")
                .on_hover_text(
                    "Render each combination over the current frame range, one picture per frame",
                );
        } else if let Some(gid) = &current {
            let n = self
                .editor
                .scene
                .pass_group(*gid)
                .map_or(0, |g| g.render_list().len());
            if ui
                .gated(
                    crate::unavailable::unless(n > 0, "Tick Render for at least one"),
                    egui::Button::new(format!("▶ Render ({n})")),
                )
                .on_hover_text(
                    "Render every pass whose Render box is ticked, one picture each \
                     (<name>_<pass>.png in the renders folder)",
                )
                .clicked()
            {
                let frames = if self.passes_ui.frames {
                    " frames:true"
                } else {
                    ""
                };
                lines.push(format!("operandi.pass.render group:{gid}{frames}"));
            }
            ui.checkbox(&mut self.passes_ui.frames, "Frames")
                .on_hover_text("Render each pass over the current frame range, one picture per frame (<name>_<pass>_<frame>.png)");
        }
    }

    /// Channels ▾: every channel of the selected items, the selected
    /// shader layers and the scene, ticked when the group has it. The
    /// Channels panel only picks keyable rows; this reaches the rest
    /// (choices, colours, text, material settings).
    fn channel_picker(&mut self, ui: &mut Ui, gid: u64, lines: &mut Vec<String>) {
        use operandi_core::channels::Target;
        let scene = &self.editor.scene;
        let Some(g) = scene.pass_group(gid) else {
            return;
        };
        // The selected items, then the group's own items (#188).
        let mut ids = scene.selected_items();
        for id in &g.items {
            if !ids.contains(id) {
                ids.push(*id);
            }
        }
        let mut owners: Vec<(String, Target)> = ids
            .into_iter()
            .filter_map(|id| scene.item(id).map(|i| (i.name.clone(), Target::Item(id))))
            .collect();
        let tree = scene.render_shader_tree();
        for id in &self.shading.selected {
            if let Some(n) = tree.get(*id) {
                owners.push((format!("{} (layer)", n.name), Target::Layer(*id)));
            }
        }
        drop(tree);
        let nothing_picked = owners.is_empty();
        let render = Target::Layer(operandi_core::render_channels::RENDER_LAYER);
        owners.push(("Render".into(), render));
        owners.push(("Scene".into(), Target::Scene));
        if nothing_picked {
            ui.weak("Select items (or shader layers) to list their channels");
        }
        for (name, target) in owners {
            let addr = |c: &str| match target {
                Target::Item(id) => ChannelAddr::item(id, c),
                Target::Layer(id) => ChannelAddr::layer(id, c),
                Target::Scene => ChannelAddr::scene(c),
            };
            let names: Vec<String> = render_passes::channel_names(scene, target)
                .into_iter()
                .filter(|c| render_passes::carriable(scene, &addr(c)))
                .collect();
            let held = names
                .iter()
                .filter(|c| g.channels.contains(&addr(c)))
                .count();
            ui.menu_button(format!("{name} ({held}/{})", names.len()), |ui| {
                egui::ScrollArea::vertical()
                    .max_height(420.)
                    .show(ui, |ui| {
                        for c in &names {
                            let a = addr(c);
                            let mut on = g.channels.contains(&a);
                            if ui.checkbox(&mut on, c.as_str()).changed() {
                                let verb = if on { "addChannels" } else { "removeChannels" };
                                lines.push(format!(
                                    "operandi.passGroup.{verb} group:{gid} channels:{}",
                                    arg(&a.text())
                                ));
                            }
                        }
                    });
            });
        }
    }

    /// The table's rows for group `g` (filters applied) and its passes.
    fn pass_rows(&self, g: &PassGroup) -> (Vec<u64>, Vec<Row>) {
        let scene = &self.editor.scene;
        let needle = self.passes_ui.filter.trim().to_lowercase();
        let pass_hit = |name: &str| needle.is_empty() || name.to_lowercase().contains(&needle);
        let any_pass_named = g
            .passes
            .iter()
            .any(|p| !needle.is_empty() && p.name.to_lowercase().contains(&needle));
        // A filter naming a pass narrows the columns, else the rows.
        let passes: Vec<u64> = g
            .passes
            .iter()
            .filter(|p| !any_pass_named || pass_hit(&p.name))
            .map(|p| p.id)
            .collect();
        let mut rows = Vec::new();
        for a in &g.channels {
            let label = a.label(scene);
            if !any_pass_named && !needle.is_empty() && !label.to_lowercase().contains(&needle) {
                continue;
            }
            let cells: Vec<Option<(String, bool)>> =
                passes.iter().map(|p| g.value(scene, *p, a)).collect();
            if self.passes_ui.overrides_only && !cells.iter().flatten().any(|c| c.1) {
                continue;
            }
            if self.passes_ui.differences_only {
                let first = cells.first().cloned().flatten().map(|c| c.0);
                if cells
                    .iter()
                    .all(|c| c.as_ref().map(|c| &c.0) == first.as_ref())
                {
                    continue;
                }
            }
            let ty =
                operandi_core::channels::find(scene, a.channel_target(), &a.name).map(|c| c.ty);
            rows.push(Row {
                addr: a.clone(),
                label: a.name.clone(),
                owner: a.owner(scene),
                cells,
                base: g.base_value(scene, a),
                choices: match ty {
                    Some(operandi_core::channels::ChannelType::Enum(names)) => Some(names),
                    _ => None,
                },
                boolean: ty == Some(operandi_core::channels::ChannelType::Bool),
            });
        }
        (passes, rows)
    }

    fn pass_table(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let Some(g) = self.editor.scene.current_pass_group().cloned() else {
            ui.weak(
                "No pass group yet. Select channels (click their labels in the Channels \
                 panel or a channel set), name the group and press New Group.",
            );
            return;
        };
        if g.channels.is_empty() {
            ui.weak("This group has no channels: select some and use ⋯ › Add Selected Channels.");
        }
        if g.passes.is_empty() {
            ui.weak("No passes yet: press + Pass.");
            return;
        }
        let twice = g.duplicate_names();
        if !twice.is_empty() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!(
                    "Passes share a name ({}): renders and combinations can't tell them apart. ⋯ › Make Pass Names Unique.",
                    twice.join(", ")
                ),
            );
        }
        let (passes, rows) = self.pass_rows(&g);
        let gid = g.id;
        egui::ScrollArea::both()
            .id_salt("passes-table")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new(("passes-grid", gid, self.passes_ui.as_rows))
                    .striped(true)
                    .spacing([6., 3.])
                    .show(ui, |ui| {
                        if self.passes_ui.as_rows {
                            self.table_as_rows(ui, &g, &passes, &rows, lines);
                        } else {
                            self.table_as_columns(ui, &g, &passes, &rows, lines);
                        }
                    });
            });
    }

    fn table_as_columns(
        &mut self,
        ui: &mut Ui,
        g: &PassGroup,
        passes: &[u64],
        rows: &[Row],
        lines: &mut Vec<String>,
    ) {
        ui.label(RichText::new("Pass").strong());
        for p in passes {
            self.pass_header(ui, g, *p, lines);
        }
        ui.end_row();
        ui.label("Active")
            .on_hover_text("Exactly one pass of the group is active; click again to deactivate");
        for p in passes {
            self.active_cell(ui, g, *p, lines);
        }
        ui.end_row();
        ui.label("Render")
            .on_hover_text("Ticked passes are part of ▶ Render");
        for p in passes {
            self.render_cell(ui, g, *p, lines);
        }
        ui.end_row();
        let mut owner = String::new();
        for row in rows {
            if row.owner != owner {
                owner = row.owner.clone();
                ui.label(RichText::new(&owner).weak().small());
                ui.end_row();
            }
            self.channel_label(ui, g, row, lines);
            for (k, p) in passes.iter().enumerate() {
                self.value_cell(ui, g, *p, row, k, lines);
            }
            ui.end_row();
        }
    }

    fn table_as_rows(
        &mut self,
        ui: &mut Ui,
        g: &PassGroup,
        passes: &[u64],
        rows: &[Row],
        lines: &mut Vec<String>,
    ) {
        ui.label(RichText::new("Pass").strong());
        ui.label("Active");
        ui.label("Render");
        for row in rows {
            self.channel_label(ui, g, row, lines);
        }
        ui.end_row();
        for (k, p) in passes.iter().enumerate() {
            self.pass_header(ui, g, *p, lines);
            self.active_cell(ui, g, *p, lines);
            self.render_cell(ui, g, *p, lines);
            for row in rows {
                self.value_cell(ui, g, *p, row, k, lines);
            }
            ui.end_row();
        }
    }

    fn pass_header(&mut self, ui: &mut Ui, g: &PassGroup, pid: u64, lines: &mut Vec<String>) {
        let Some(p) = g.pass(pid) else {
            ui.label("?");
            return;
        };
        if let Some((rid, text)) = &mut self.passes_ui.renaming
            && *rid == pid
        {
            let r = ui.add(crate::controls::field_edit::singleline(text).desired_width(90.));
            self.text_editors.insert(r.id);
            crate::numeric_tab::register(ui, &r, Some(text.as_str()));
            r.request_focus();
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if esc {
                self.passes_ui.renaming = None;
            } else if enter || r.lost_focus() {
                let name = text.trim().to_owned();
                if !name.is_empty() && name != p.name {
                    lines.push(format!(
                        "operandi.pass.rename pass:{pid} name:{}",
                        arg(&name)
                    ));
                }
                self.passes_ui.renaming = None;
            }
            return;
        }
        let active = g.active == Some(pid);
        let mut text = RichText::new(&p.name).strong();
        if active {
            text = text.color(crate::theme::orange());
        }
        let r = ui
            .add(egui::Label::new(text).sense(egui::Sense::click()))
            .on_hover_text("Double-click to rename; right-click for more");
        if r.double_clicked() {
            self.passes_ui.renaming = Some((pid, p.name.clone()));
        }
        r.context_menu(|ui| {
            if ui.button("Activate").clicked() {
                lines.push(format!("operandi.pass.activate pass:{pid}"));
                ui.close();
            }
            if ui.button("Rename").clicked() {
                self.passes_ui.renaming = Some((pid, p.name.clone()));
                ui.close();
            }
            if ui.button("Duplicate").clicked() {
                lines.push(format!("operandi.pass.duplicate pass:{pid}"));
                ui.close();
            }
            if ui.button("Render This Pass").clicked() {
                lines.push(format!("operandi.pass.render group:{} passes:{pid}", g.id));
                ui.close();
            }
            ui.separator();
            if ui.button("Move Earlier").clicked() {
                lines.push(format!("operandi.pass.move pass:{pid} by:-1"));
                ui.close();
            }
            if ui.button("Move Later").clicked() {
                lines.push(format!("operandi.pass.move pass:{pid} by:1"));
                ui.close();
            }
            ui.separator();
            if ui.button("Delete Pass").clicked() {
                lines.push(format!("operandi.pass.delete pass:{pid}"));
                ui.close();
            }
        });
    }

    fn active_cell(&mut self, ui: &mut Ui, g: &PassGroup, pid: u64, lines: &mut Vec<String>) {
        let on = g.active == Some(pid);
        if ui.radio(on, "").clicked() {
            lines.push(if on {
                format!("operandi.pass.activate group:{} pass:none", g.id)
            } else {
                format!("operandi.pass.activate pass:{pid}")
            });
        }
    }

    fn render_cell(&mut self, ui: &mut Ui, g: &PassGroup, pid: u64, lines: &mut Vec<String>) {
        let mut on = g.pass(pid).is_some_and(|p| p.render);
        if ui.checkbox(&mut on, "").changed() {
            lines.push(format!("operandi.pass.setRender pass:{pid} value:{on}"));
        }
    }

    fn channel_label(&mut self, ui: &mut Ui, g: &PassGroup, row: &Row, lines: &mut Vec<String>) {
        let r = ui
            .add(egui::Label::new(&row.label).sense(egui::Sense::click()))
            .on_hover_text(format!(
                "{} · base {}",
                row.addr.label(&self.editor.scene),
                row.base.as_deref().unwrap_or("—")
            ));
        r.context_menu(|ui| {
            if ui.button("Remove From Group").clicked() {
                lines.push(format!(
                    "operandi.passGroup.removeChannels group:{} channels:{}",
                    g.id,
                    arg(&row.addr.text())
                ));
                ui.close();
            }
        });
    }

    /// A pass's render camera: a menu of the scene's cameras by name.
    /// Returns a picked camera, or `Some(None)` to inherit the base.
    fn camera_cell(
        &self,
        ui: &mut Ui,
        (pid, row): (u64, &Row),
        value: &str,
        held: bool,
    ) -> Option<Option<u64>> {
        let cameras = self.camera_items();
        let current: Option<u64> = value.parse().ok();
        let name = cameras.iter().find(|(id, _)| Some(*id) == current);
        let mut text = RichText::new(name.map_or("(missing)", |(_, n)| n.as_str()));
        if !held {
            text = text.weak().italics();
        }
        let differs = row.base.as_deref().is_some_and(|b| b != value);
        let mut button = egui::Button::new(text).frame(false);
        if self.passes_ui.highlight && differs {
            button = button
                .fill(crate::theme::orange().gamma_multiply(0.5))
                .frame(true);
        }
        let mut picked = None;
        let tip = if held {
            "The camera this pass renders through. Click to pick another"
        } else {
            "Inherited from the base (this pass stores no camera). Click to pick one"
        };
        ui.push_id(("pass-camera", pid), |ui| {
            let menu = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
                for (id, name) in &cameras {
                    if (ui.selectable_label(held && Some(*id) == current, name)).clicked() {
                        picked = Some(Some(*id));
                        ui.close();
                    }
                }
                ui.separator();
                let inherit = egui::Button::new("Clear (Inherit Base)");
                let gate =
                    crate::unavailable::unless(held, "This pass stores nothing here already");
                if ui.gated(gate, inherit).clicked() {
                    picked = Some(None);
                    ui.close();
                }
            });
            menu.0.on_hover_text(tip);
        });
        picked
    }

    fn value_cell(
        &mut self,
        ui: &mut Ui,
        g: &PassGroup,
        pid: u64,
        row: &Row,
        k: usize,
        lines: &mut Vec<String>,
    ) {
        let set = |pid: u64, v: &str| {
            format!(
                "operandi.pass.setValue pass:{pid} channel:{} value:{}",
                arg(&row.addr.text()),
                arg(v)
            )
        };
        let clear = |pid: u64| {
            format!(
                "operandi.pass.clearValue pass:{pid} channel:{}",
                arg(&row.addr.text())
            )
        };
        if let Some((epid, eaddr, text)) = &mut self.passes_ui.editing
            && *epid == pid
            && *eaddr == row.addr
        {
            let r = ui.add(crate::controls::field_edit::singleline(text).desired_width(80.));
            self.text_editors.insert(r.id);
            crate::numeric_tab::register(ui, &r, Some(text.as_str()));
            r.request_focus();
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if esc {
                self.passes_ui.editing = None;
            } else if enter || r.lost_focus() {
                let v = text.trim().to_owned();
                let old = row.cells.get(k).cloned().flatten();
                if old.as_ref().map(|o| o.0.as_str()) != Some(v.as_str())
                    || !old.is_some_and(|o| o.1)
                {
                    lines.push(set(pid, &v));
                }
                self.passes_ui.editing = None;
            }
            return;
        }
        let Some((value, held)) = row.cells.get(k).cloned().flatten() else {
            ui.weak("—");
            return;
        };
        if row.addr == render_camera_channel::addr() {
            match self.camera_cell(ui, (pid, row), &value, held) {
                Some(Some(id)) => lines.push(set(pid, &id.to_string())),
                Some(None) => lines.push(clear(pid)),
                None => {}
            }
            return;
        }
        let mut text = RichText::new(&value);
        if !held {
            text = text.weak().italics();
        }
        let differs = row.base.as_deref().is_some_and(|b| b != value);
        let mut label = egui::Button::new(text).frame(false);
        if self.passes_ui.highlight && differs {
            label = label
                .fill(crate::theme::orange().gamma_multiply(0.5))
                .frame(true);
        }
        let tip = if held {
            "Stored in this pass. Click to type a value; right-click for more"
        } else {
            "Inherited from the base (this pass stores nothing). Click to type a value"
        };
        let r = ui.add(label).on_hover_text(tip);
        if r.clicked() {
            if row.boolean {
                let flip = if value == "true" { "false" } else { "true" };
                lines.push(set(pid, flip));
            } else {
                self.passes_ui.editing = Some((pid, row.addr.clone(), value.clone()));
            }
        }
        r.context_menu(|ui| {
            if let Some(names) = row.choices {
                for n in names {
                    if ui.selectable_label(*n == value, *n).clicked() {
                        lines.push(set(pid, n));
                        ui.close();
                    }
                }
                ui.separator();
            }
            if ui
                .gated(
                    crate::unavailable::unless(held, "This pass stores nothing here already"),
                    egui::Button::new("Clear (Inherit Base)"),
                )
                .clicked()
            {
                lines.push(clear(pid));
                ui.close();
            }
            if ui.button("Set This Value on the Whole Row").clicked() {
                for p in &g.passes {
                    if p.id != pid {
                        lines.push(set(p.id, &value));
                    }
                }
                ui.close();
            }
            ui.separator();
            if ui.button("Copy").clicked() {
                self.passes_ui.clipboard = Some(value.clone());
                ui.ctx().copy_text(value.clone());
                ui.close();
            }
            let paste = self.passes_ui.clipboard.clone();
            if ui
                .gated(
                    crate::unavailable::unless(paste.is_some(), "Copy a cell first"),
                    egui::Button::new("Paste"),
                )
                .clicked()
            {
                if let Some(v) = paste {
                    lines.push(set(pid, &v));
                }
                ui.close();
            }
        });
    }

    // ------------------------------------------------------------ combinations

    fn combinations_view(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let scene = &self.editor.scene;
        let rp = &scene.render_passes;
        if rp.groups.is_empty() {
            ui.weak(
                "Combinations need pass groups: every group is a category, its passes the options.",
            );
            return;
        }
        let cats = render_passes::categories(scene);
        ui.label(RichText::new("Categories").strong())
            .on_hover_text("The pass groups a combination picks one pass from, in this order");
        ui.horizontal_wrapped(|ui| {
            for g in &rp.groups {
                let mut on = cats.contains(&g.id);
                let label = if g.output {
                    format!("{} (output)", g.name)
                } else {
                    g.name.clone()
                };
                if ui.checkbox(&mut on, label).changed() {
                    let mut next: Vec<u64> = cats.clone();
                    if on {
                        next.push(g.id);
                    } else {
                        next.retain(|x| *x != g.id);
                    }
                    let list: Vec<String> = next.iter().map(u64::to_string).collect();
                    lines.push(if list.is_empty() {
                        "operandi.passCombo.categories groups:all".into()
                    } else {
                        format!("operandi.passCombo.categories groups:{}", list.join(","))
                    });
                }
            }
        });
        // Custom: one pick per category.
        self.passes_ui.picks.resize(cats.len(), None);
        ui.horizontal_wrapped(|ui| {
            for (i, gid) in cats.iter().enumerate() {
                let Some(g) = scene.pass_group(*gid) else {
                    continue;
                };
                let pick = &mut self.passes_ui.picks[i];
                if pick.is_none_or(|p| g.pass(p).is_none()) {
                    *pick = g.passes.first().map(|p| p.id);
                }
                crate::controls::dropdown::ComboBox::from_id_salt(("combo-pick", *gid))
                    .selected_text(
                        pick.and_then(|p| g.pass(p))
                            .map_or("—", |p| p.name.as_str()),
                    )
                    .show_ui(ui, |ui| {
                        for p in &g.passes {
                            ui.selectable_value(pick, Some(p.id), &p.name);
                        }
                    });
            }
            let picks: Vec<u64> = self.passes_ui.picks.iter().flatten().copied().collect();
            if ui
                .gated(
                    crate::unavailable::unless(!picks.is_empty(), "Pick a pass in each category"),
                    egui::Button::new("Add Combination"),
                )
                .clicked()
            {
                let ids: Vec<String> = picks.iter().map(u64::to_string).collect();
                lines.push(format!("operandi.passCombo.add passes:{}", ids.join(",")));
            }
            let n: usize = cats
                .iter()
                .filter_map(|g| scene.pass_group(*g))
                .map(|g| g.passes.len())
                .product();
            if ui
                .gated(
                    crate::unavailable::unless(
                        !cats.is_empty() && n > 0,
                        "The categories need passes",
                    ),
                    egui::Button::new(format!("Add Cross Product ({n})")),
                )
                .on_hover_text("Every combination of the categories' passes")
                .clicked()
            {
                lines.push("operandi.passCombo.addCross".into());
            }
        });
        ui.separator();
        let list = rp.combinations.clone();
        ui.horizontal_wrapped(|ui| {
            Self::combinations_bar(
                ui,
                &mut self.passes_ui,
                &mut self.text_editors,
                &list,
                lines,
            );
        });
        egui::ScrollArea::vertical()
            .id_salt("combo-list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, c) in list.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let mut on = c.render;
                        if ui.checkbox(&mut on, "").changed() {
                            lines
                                .push(format!("operandi.passCombo.setRender index:{i} value:{on}"));
                        }
                        let name = render_passes::combination_name(scene, c);
                        match render_passes::check_combination(scene, c) {
                            Ok(_) => ui.label(name),
                            Err(e) => ui
                                .label(RichText::new(name).strikethrough().weak())
                                .on_hover_text(e),
                        };
                        if ui.small_button("×").on_hover_text("Remove").clicked() {
                            lines.push(format!("operandi.passCombo.remove index:{i}"));
                        }
                    });
                }
            });
    }

    /// The row above the combinations list: counts, Tick All, Clear and
    /// To Pass Group with its name field.
    fn combinations_bar(
        ui: &mut Ui,
        passes_ui: &mut PassesUi,
        text_editors: &mut std::collections::HashSet<egui::Id>,
        list: &[render_passes::Combination],
        lines: &mut Vec<String>,
    ) {
        let ticked = list.iter().filter(|c| c.render).count();
        ui.label(format!("{} combinations, {ticked} ticked", list.len()));
        if ui
            .gated(
                crate::unavailable::unless(!list.is_empty(), "The list is empty"),
                egui::Button::new("Tick All / None"),
            )
            .clicked()
        {
            lines.push("operandi.passCombo.setRender all:true".into());
        }
        if ui
            .gated(
                crate::unavailable::unless(!list.is_empty(), "The list is empty"),
                egui::Button::new("Clear List"),
            )
            .clicked()
        {
            lines.push("operandi.passCombo.remove all:true".into());
        }
        let draft = &mut passes_ui.to_group;
        if draft.is_empty() {
            *draft = "Combinations".into();
        }
        let f = ui.add(crate::controls::field_edit::singleline(draft).desired_width(100.));
        text_editors.insert(f.id);
        crate::numeric_tab::register(ui, &f, Some(draft.as_str()));
        if ui
            .gated(
                crate::unavailable::unless(ticked > 0, "Tick at least one combination"),
                egui::Button::new("To Pass Group"),
            )
            .on_hover_text(
                "Write the ticked combinations as passes of this group, so the table \
                 and anything else that knows passes can use them",
            )
            .clicked()
        {
            lines.push(format!(
                "operandi.passCombo.toGroup name:{}",
                arg(passes_ui.to_group.trim())
            ));
        }
    }

    // ------------------------------------------------------------ batch

    /// Once a frame: starts asked-for pass batches and steps the running one.
    pub(crate) fn pass_frame(&mut self) {
        for request in std::mem::take(&mut self.editor.anim.pass_requests) {
            match request {
                PassRequest::Cancel => match &mut self.passes_ui.job {
                    Some(job) => job.cancel = true,
                    None => self.status = "No pass render is running".into(),
                },
                PassRequest::Render(batch) => self.start_pass_job(batch),
            }
        }
        self.pass_step();
    }

    fn start_pass_job(&mut self, batch: PassBatch) {
        if self.passes_ui.job.is_some() {
            self.status = "A pass render is already running".into();
            return;
        }
        if self.render.busy() {
            self.status = "A render is already running".into();
            return;
        }
        let folder = match &batch.folder {
            Some(f) => Ok(PathBuf::from(f)),
            None => self
                .project_folder(crate::project_files::RENDERS)
                .map(Ok)
                .unwrap_or_else(crate::render_ui::render_folder),
        };
        let folder = match folder {
            Ok(f) => f,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        if let Err(e) = std::fs::create_dir_all(&folder) {
            self.status = format!("{}: {e}", folder.display());
            return;
        }
        let restore = self
            .editor
            .scene
            .render_passes
            .groups
            .iter()
            .map(|g| (g.id, g.active))
            .collect();
        let shots = batch.runs.iter().any(|r| r.shot.is_some());
        let frames = !batch.frames.is_empty() || batch.runs.iter().any(|r| r.frames.is_some());
        let restore_time = frames.then_some(self.editor.scene.time.current);
        let restore_shot = shots.then(|| {
            let s = &self.editor.scene.shots;
            (s.active.as_ref().map(|a| a.shot), s.current)
        });
        let actors = &self.editor.scene.animation.actors.list;
        let restore_actions = match shots {
            true => actors.iter().map(|a| (a.id, a.active)).collect(),
            false => Vec::new(),
        };
        self.passes_ui.job = Some(PassJob {
            restore_time,
            restore_shot,
            restore_actions,
            batch,
            folder,
            next: 0,
            started: None,
            restore,
            mark: self.editor.history_mark(),
            written: Vec::new(),
            cancel: false,
        });
    }

    fn pass_step(&mut self) {
        let Some(mut job) = self.passes_ui.job.take() else {
            return;
        };
        if self.render.busy() {
            self.passes_ui.job = Some(job);
            return;
        }
        if let Some(started) = job.started.take()
            && self.render.finished > started
        {
            if let Some(Err(e)) = &self.render.last {
                let e = e.clone();
                return self.finish_pass_job(job, Some(e));
            }
            job.written.push(job.batch.path(&job.folder, job.next));
            job.next += 1;
        }
        if job.cancel || job.next >= job.batch.pictures() {
            return self.finish_pass_job(job, None);
        }
        let (run, frame) = job.batch.picture(job.next);
        let run = run.clone();
        // A run's passes switch once, at its first frame.
        let first_of_run = job.batch.first_of_run(job.next);
        if first_of_run && let Some(shot) = run.shot {
            // A shot run enters its shot: its passes, camera and range.
            if let Err(e) = shot_activate::enter(&mut self.editor, shot, &run.activate) {
                return self.finish_pass_job(job, Some(format!("{}: {e}", run.label)));
            }
        } else if first_of_run {
            for (gid, pid) in &run.activate {
                if let Err(e) = render_passes::activate(&mut self.editor, *gid, Some(*pid)) {
                    return self.finish_pass_job(job, Some(format!("{}: {e}", run.label)));
                }
            }
        }
        if let Some(frame) = frame {
            let t = self.editor.scene.time.rate.tick_of(frame);
            let _ = self.editor.set_current_time(t, true);
        }
        let path = job.batch.path(&job.folder, job.next);
        self.render.overrides = Some(crate::render_ui::RenderOverrides {
            size: job.batch.size,
            samples: job.batch.samples,
            path: Some(path),
            camera: job.batch.camera,
            pass: Some(run.label.clone()),
        });
        let before = self.render.finished;
        self.begin_render(self.render.pixels_per_point, false);
        self.render.overrides = None;
        if !self.render.busy() {
            let why = self.status.clone();
            return self.finish_pass_job(job, Some(format!("{}: {why}", run.label)));
        }
        self.status = match frame {
            Some(f) => format!(
                "Rendering picture {} of {}: {}, frame {f}",
                job.next + 1,
                job.batch.pictures(),
                run.label
            ),
            None => format!(
                "Rendering pass {} of {}: {}",
                job.next + 1,
                job.batch.pictures(),
                run.label
            ),
        };
        job.started = Some(before);
        self.passes_ui.job = Some(job);
    }

    /// Puts the passes back as they were and folds the batch's switches
    /// into one undo step (none when the scene ends as it started).
    fn finish_pass_job(&mut self, job: PassJob, error: Option<String>) {
        if let Some((entered, current)) = job.restore_shot {
            let _ = match entered {
                Some(shot) => shot_activate::enter(&mut self.editor, shot, &[]),
                None => shot_activate::leave(&mut self.editor),
            };
            self.editor.scene.shots.current = current;
        }
        if let Some(t) = job.restore_time {
            let _ = self.editor.set_current_time(t, false);
        }
        // One picked by hand inside the entered shot isn't the shot's.
        for (actor, action) in &job.restore_actions {
            let _ = self.editor.activate_action(*actor, *action);
        }
        for (gid, pid) in &job.restore {
            if self.editor.scene.pass_group(*gid).is_some() {
                let _ = render_passes::activate(&mut self.editor, *gid, *pid);
            }
        }
        let steps = self.editor.steps_since(job.mark);
        if steps > 0 {
            operandi_core::command_exec::fold_steps(&mut self.editor, job.mark, "Render Passes");
            if let Some(last) = self.editor.history.undo.last()
                && last.before == last.after
            {
                self.editor.history.undo.pop();
            }
        }
        let done = job.written.len();
        self.status = match error {
            Some(e) => format!("Pass render stopped after {done}: {e}"),
            None if job.cancel => format!("Pass render stopped after {done}"),
            None if job.restore_time.is_some() => {
                format!("Rendered {done} pictures to {}", job.folder.display())
            }
            None => format!("Rendered {done} passes to {}", job.folder.display()),
        };
    }
}
