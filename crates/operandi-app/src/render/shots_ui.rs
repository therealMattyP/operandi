//! The Shots panel (PanelKind::Shots): one row per shot with its camera,
//! frames, the passes it picks in each pass group column, the action it
//! plays in each actor column, status and renders, and below it the selected shot's note. Every edit is a typed
//! `operandi.shot.*` command, so buttons, the command line and scripts
//! share one path (UIC-225). Shot logic lives in operandi-core `shots/`;
//! this file only draws and sends lines.

use crate::Operandi;
use crate::unavailable::Gate;
use eframe::egui::{self, RichText, Ui};
use operandi_core::scene::Scene;
use operandi_core::shots::shot_commands::LIST_SEPARATOR;
use operandi_core::shots::shot_list::Shot;
use operandi_core::shots::{shot_args, shot_render};
use std::path::{Path, PathBuf};

/// Width of the narrow text columns (code, frames, status).
const NARROW: f32 = 64.0;
/// Width of the name column.
const WIDE: f32 = 120.0;
/// Width of the name template field.
const TEMPLATE_WIDTH: f32 = 160.0;
/// Height of the note field, in rows.
const NOTE_ROWS: usize = 3;

/// The panel's own state; everything else lives in the scene.
#[derive(Default)]
pub(crate) struct ShotsUi {
    /// A CSV import waiting for OK: the file and its dry-run report.
    pub csv_preview: Option<(PathBuf, Result<String, String>)>,
}

/// `{text}` when the command line needs grouping marks.
fn arg(text: &str) -> String {
    if text.is_empty() || text.contains([' ', '{', '}', '"', '\t', ',', ':']) {
        format!("{{{}}}", text.replace(['{', '}'], ""))
    } else {
        text.to_owned()
    }
}

/// One shot row as drawn: copied out so the scene can change while drawing.
struct Row {
    id: u64,
    code: String,
    name: String,
    frames: String,
    camera: Option<u64>,
    status: String,
    render: bool,
    /// Per shown pass group: (group, passes picked).
    picks: Vec<(u64, Vec<u64>)>,
    /// Per shown actor: (actor, action picked; `Some(None)` is "(none)").
    actions: Vec<(u64, Option<Option<u64>>)>,
    /// Renders a Render makes of this shot (pass combinations).
    renders: usize,
}

fn row_of(scene: &Scene, sh: &Shot) -> Row {
    Row {
        id: sh.id,
        code: sh.code.clone(),
        name: sh.name.clone(),
        frames: shot_args::frames_text(sh.frames),
        camera: sh.camera,
        status: sh.status.clone(),
        render: sh.render,
        picks: scene
            .shots
            .groups
            .iter()
            .map(|g| (*g, sh.passes.get(g).cloned().unwrap_or_default()))
            .collect(),
        actions: (scene.shots.actors.iter())
            .map(|a| (*a, sh.actions.get(a).copied()))
            .collect(),
        renders: shot_render::combinations(scene, sh).len(),
    }
}

/// Names of `picks` in group `g`, joined for a cell.
fn pass_names(scene: &Scene, g: u64, picks: &[u64]) -> String {
    let names: Vec<String> = picks
        .iter()
        .filter_map(|p| scene.pass_group(g)?.pass(*p).map(|p| p.name.clone()))
        .collect();
    names.join(", ")
}

impl Operandi {
    /// The Shots panel (PanelKind::Shots).
    pub(crate) fn shots_panel(&mut self, ui: &mut Ui, _area: egui::Rect) {
        let mut lines: Vec<String> = Vec::new();
        self.shots_toolbar(ui, &mut lines);
        ui.separator();
        self.shot_csv_preview(ui, &mut lines);
        egui::ScrollArea::both()
            .id_salt("shots-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.shot_table(ui, &mut lines);
                if let Some(id) = self.editor.scene.shots.current {
                    ui.separator();
                    self.shot_details(ui, id, &mut lines);
                }
            });
        for line in lines {
            self.execute(&line);
        }
    }

    fn shots_toolbar(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let scene = &self.editor.scene;
        let marked = scene.shots.shots.iter().filter(|s| s.render).count();
        let busy = self.passes_ui.job.is_some();
        let hidden: Vec<(u64, String)> = scene
            .render_passes
            .groups
            .iter()
            .filter(|g| !scene.shots.groups.contains(&g.id))
            .map(|g| (g.id, g.name.clone()))
            .collect();
        let actors = &scene.animation.actors.list;
        let hidden_actors: Vec<(u64, String)> = actors
            .iter()
            .filter(|a| !scene.shots.actors.contains(&a.id))
            .map(|a| (a.id, a.name.clone()))
            .collect();
        let no_actors = actors.is_empty();
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Add Shot")
                .on_hover_text("A new shot below the selected one, coded SH010, SH020 ...")
                .clicked()
            {
                lines.push("operandi.shot.add".into());
            }
            crate::controls::dropdown::ComboBox::from_id_salt("shots-show-group")
                .selected_text("Show Pass Group")
                .show_ui(ui, |ui| {
                    if hidden.is_empty() {
                        ui.label("Every pass group is shown");
                    }
                    for (id, name) in &hidden {
                        if ui.selectable_label(false, name).clicked() {
                            lines.push(format!("operandi.shot.showGroup group:{id}"));
                        }
                    }
                })
                .response
                .on_hover_text("Show a pass group as a column: each shot picks its passes there");
            crate::controls::dropdown::ComboBox::from_id_salt("shots-show-actor")
                .selected_text("Show Actor")
                .show_ui(ui, |ui| {
                    if no_actors {
                        ui.label("The scene has no actors");
                    } else if hidden_actors.is_empty() {
                        ui.label("Every actor is shown");
                    }
                    for (id, name) in &hidden_actors {
                        if ui.selectable_label(false, name).clicked() {
                            lines.push(format!("operandi.shot.showActor actor:{id}"));
                        }
                    }
                })
                .response
                .on_hover_text("Show an actor as a column: each shot picks the action it plays");
            ui.separator();
            let why = if busy {
                "A pass render is running"
            } else {
                "Tick shots to render first"
            };
            if ui
                .gated(
                    crate::unavailable::unless(marked > 0 && !busy, why),
                    egui::Button::new(format!("Render Marked ({marked})")),
                )
                .on_hover_text("Each ticked shot over its frames; once per pass combination")
                .clicked()
            {
                lines.push("operandi.shot.render".into());
            }
            if busy && ui.button("Stop").clicked() {
                lines.push("operandi.shot.render cancel:true".into());
            }
            ui.separator();
            self.shot_csv_menu(ui);
            self.shot_template_field(ui, lines);
        });
    }

    fn shot_csv_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("CSV", |ui| {
            if ui.button("Export CSV…").clicked() {
                self.ask_shot_csv(true, false);
                ui.close();
            }
            if ui
                .button("Export CSV for German Spreadsheet…")
                .on_hover_text("Fields separated with ;")
                .clicked()
            {
                self.ask_shot_csv(true, true);
                ui.close();
            }
            if ui
                .button("Import CSV…")
                .on_hover_text("Rows are matched by code; shows what changes before it does")
                .clicked()
            {
                self.ask_shot_csv(false, false);
                ui.close();
            }
        });
    }

    /// The render name template, committed when the field loses focus.
    fn shot_template_field(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let current = self.editor.scene.shots.template.clone();
        ui.label("Names").on_hover_text(
            "{code}, {name}, {status}, {passes}, a pass group's or actor's name, or a CSV column",
        );
        let hint = shot_render::DEFAULT_TEMPLATE;
        if let Some(t) = self.shot_text(ui, "shots-template", &current, TEMPLATE_WIDTH, hint) {
            lines.push(format!("operandi.shot.template template:{}", arg(&t)));
        }
    }

    /// A text field showing `value`; the typed text once the user commits.
    fn shot_text(
        &mut self,
        ui: &mut Ui,
        salt: impl std::hash::Hash,
        value: &str,
        width: f32,
        hint: &str,
    ) -> Option<String> {
        let key = ui.id().with(salt);
        let mut text = ui.data_mut(|d| d.get_temp(key).unwrap_or_else(|| value.to_owned()));
        let r = ui.add(
            crate::controls::field_edit::singleline(&mut text)
                .desired_width(width)
                .hint_text(hint),
        );
        self.text_editors.insert(r.id);
        crate::numeric_tab::register(ui, &r, Some(&text));
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(key, text.clone()));
        }
        if r.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(key));
            if crate::numeric_tab::accepted(&r) && text.trim() != value {
                return Some(text.trim().to_owned());
            }
        }
        None
    }

    /// The shot rows under a header with one column per shown group.
    fn shot_table(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let scene = &self.editor.scene;
        if scene.shots.shots.is_empty() {
            ui.weak("No shots yet. Add Shot makes the first, or import a CSV.");
            return;
        }
        let groups: Vec<(u64, String)> = scene
            .shots
            .groups
            .iter()
            .map(|g| {
                (
                    *g,
                    scene.pass_group(*g).map_or("?".into(), |g| g.name.clone()),
                )
            })
            .collect();
        let actors: Vec<(u64, String)> = (scene.shots.actors.iter())
            .filter_map(|id| scene.animation.actors.actor(*id))
            .map(|a| (a.id, a.name.clone()))
            .collect();
        let rows: Vec<Row> = scene
            .shots
            .shots
            .iter()
            .map(|sh| row_of(scene, sh))
            .collect();
        let current = scene.shots.current;
        let active = scene.shots.active.as_ref().map(|a| a.shot);
        egui::Grid::new("shots-grid")
            .striped(true)
            .spacing([6.0, 2.0])
            .show(ui, |ui| {
                shot_header(ui, &groups, &actors, lines);
                for row in &rows {
                    self.shot_row(
                        ui,
                        row,
                        current == Some(row.id),
                        active == Some(row.id),
                        lines,
                    );
                }
            });
    }

    fn shot_row(
        &mut self,
        ui: &mut Ui,
        row: &Row,
        current: bool,
        active: bool,
        lines: &mut Vec<String>,
    ) {
        let id = row.id;
        let mut render = row.render;
        if ui
            .checkbox(&mut render, "")
            .on_hover_text("Ticked shots render with Render Marked")
            .changed()
        {
            lines.push(format!("operandi.shot.set shot:{id} render:{render}"));
        }
        let (glyph, tip) = if active {
            (
                "●",
                "Leave this shot: the frame range, render camera and actions come back",
            )
        } else {
            (
                "▶",
                "Enter this shot: its passes, actions, camera and frames",
            )
        };
        if crate::theme::lit::label(ui, active, glyph)
            .on_hover_text(tip)
            .clicked()
        {
            lines.push(if active {
                "operandi.shot.leave".into()
            } else {
                format!("operandi.shot.enter shot:{id}")
            });
        }
        if ui
            .selectable_label(current, RichText::new(&row.code).monospace())
            .clicked()
        {
            lines.push(format!("operandi.shot.current shot:{id}"));
        }
        if let Some(n) = self.shot_text(ui, ("name", id), &row.name, WIDE, "") {
            lines.push(format!("operandi.shot.set shot:{id} name:{}", arg(&n)));
        }
        if let Some(f) = self.shot_text(ui, ("frames", id), &row.frames, NARROW, "scene") {
            lines.push(format!("operandi.shot.set shot:{id} frames:{}", arg(&f)));
        }
        self.shot_camera_cell(ui, id, row.camera, lines);
        for (g, picks) in &row.picks {
            self.shot_pass_cell(ui, id, *g, picks, lines);
        }
        for (actor, pick) in &row.actions {
            self.shot_action_cell(ui, id, *actor, *pick, lines);
        }
        if let Some(s) = self.shot_text(ui, ("status", id), &row.status, NARROW, "") {
            lines.push(format!("operandi.shot.set shot:{id} status:{}", arg(&s)));
        }
        ui.label(row.renders.to_string())
            .on_hover_text("Renders this shot makes: one per pass combination");
        ui.end_row();
    }

    fn shot_camera_cell(
        &mut self,
        ui: &mut Ui,
        id: u64,
        camera: Option<u64>,
        lines: &mut Vec<String>,
    ) {
        let scene = &self.editor.scene;
        let cameras: Vec<(u64, String)> = scene
            .items
            .iter()
            .filter(|i| i.camera.is_some())
            .map(|i| (i.id, i.name.clone()))
            .collect();
        let shown = camera
            .and_then(|c| cameras.iter().find(|x| x.0 == c))
            .map_or("(scene)", |c| c.1.as_str());
        crate::controls::dropdown::ComboBox::from_id_salt(("shot-camera", id))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                if ui.selectable_label(camera.is_none(), "(scene)").clicked() {
                    lines.push(format!("operandi.shot.set shot:{id} camera:none"));
                }
                for (cid, name) in &cameras {
                    if ui.selectable_label(camera == Some(*cid), name).clicked() {
                        lines.push(format!("operandi.shot.set shot:{id} camera:{cid}"));
                    }
                }
            })
            .response
            .on_hover_text("The render camera while the shot is entered");
    }

    /// Group `g`'s cell of shot `id`: tick passes (several render each).
    fn shot_pass_cell(
        &mut self,
        ui: &mut Ui,
        id: u64,
        g: u64,
        picked: &[u64],
        lines: &mut Vec<String>,
    ) {
        let scene = &self.editor.scene;
        let passes: Vec<(u64, String)> = scene
            .pass_group(g)
            .map(|grp| grp.passes.iter().map(|p| (p.id, p.name.clone())).collect())
            .unwrap_or_default();
        let text = pass_names(scene, g, picked);
        let shown = if text.is_empty() {
            "(as is)".to_owned()
        } else {
            text
        };
        crate::controls::dropdown::ComboBox::from_id_salt(("shot-passes", id, g))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.weak("Tick several to render each");
                for (pid, name) in &passes {
                    let mut on = picked.contains(pid);
                    if ui.checkbox(&mut on, name).changed() {
                        let mut next: Vec<u64> = picked.to_vec();
                        if on {
                            next.push(*pid);
                        } else {
                            next.retain(|p| p != pid);
                        }
                        let list: Vec<String> = next.iter().map(u64::to_string).collect();
                        let joined = list.join(&LIST_SEPARATOR.to_string());
                        lines.push(format!(
                            "operandi.shot.set shot:{id} group:{g} passes:{}",
                            arg(&joined)
                        ));
                    }
                }
            })
            .response
            .on_hover_text("The pass this shot picks; none leaves the group as it is");
    }

    /// Actor `actor`'s cell of shot `id`: the action it plays there.
    fn shot_action_cell(
        &mut self,
        ui: &mut Ui,
        id: u64,
        actor: u64,
        pick: Option<Option<u64>>,
        lines: &mut Vec<String>,
    ) {
        let Some(row) = self.editor.scene.animation.actors.actor(actor) else {
            // Gone in a line this frame sent; the next one draws no column.
            ui.label("");
            return;
        };
        let shown = match pick {
            None => "(as is)",
            Some(None) => "(none)",
            Some(Some(x)) => row.action(x).map_or("?", |a| a.name.as_str()),
        };
        crate::controls::dropdown::ComboBox::from_id_salt(("shot-action", id, actor))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                let mut choice = |ui: &mut Ui, on: bool, name: &str, value: &str, tip: &str| {
                    let r = ui.selectable_label(on, name);
                    let r = if tip.is_empty() {
                        r
                    } else {
                        r.on_hover_text(tip)
                    };
                    if r.clicked() && !on {
                        lines.push(format!(
                            "operandi.shot.set shot:{id} actor:{actor} action:{value}"
                        ));
                    }
                };
                let tip = "It plays what it played before the shot";
                choice(ui, pick.is_none(), "(as is)", "{}", tip);
                let tip = "The animation outside every action";
                choice(ui, pick == Some(None), "(none)", "none", tip);
                for a in &row.actions {
                    let on = pick == Some(Some(a.id));
                    choice(ui, on, &a.name, &a.id.to_string(), "");
                }
            })
            .response
            .on_hover_text("The action this actor plays while the shot is entered");
    }

    /// The selected shot: move, duplicate, delete, and its note.
    fn shot_details(&mut self, ui: &mut Ui, id: u64, lines: &mut Vec<String>) {
        let scene = &self.editor.scene;
        let Some(i) = scene.shots.shots.iter().position(|s| s.id == id) else {
            return;
        };
        let count = scene.shots.shots.len();
        let sh = &scene.shots.shots[i];
        let (code, note) = (sh.code.clone(), sh.note.clone());
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Shot {code}")).strong());
            if ui
                .gated(
                    crate::unavailable::unless(i > 0, "Already the first row"),
                    egui::Button::new("Move Up"),
                )
                .clicked()
            {
                lines.push(format!("operandi.shot.move shot:{id} index:{}", i - 1));
            }
            if ui
                .gated(
                    crate::unavailable::unless(i + 1 < count, "Already the last row"),
                    egui::Button::new("Move Down"),
                )
                .clicked()
            {
                lines.push(format!("operandi.shot.move shot:{id} index:{}", i + 1));
            }
            if ui.button("Duplicate").clicked() {
                lines.push(format!("operandi.shot.duplicate shot:{id}"));
            }
            if ui.button("Delete").clicked() {
                lines.push(format!("operandi.shot.delete shot:{id}"));
            }
        });
        if let Some(n) = self.shot_note(ui, ("note", id), &note) {
            lines.push(format!("operandi.shot.set shot:{id} note:{}", arg(&n)));
        }
    }

    fn shot_note(
        &mut self,
        ui: &mut Ui,
        salt: impl std::hash::Hash,
        value: &str,
    ) -> Option<String> {
        let key = ui.id().with(salt);
        let mut text = ui.data_mut(|d| d.get_temp(key).unwrap_or_else(|| value.to_owned()));
        let r = ui.add(
            crate::controls::field_edit::multiline(&mut text)
                .desired_rows(NOTE_ROWS)
                .desired_width(ui.available_width())
                .hint_text("Note"),
        );
        self.text_editors.insert(r.id);
        crate::numeric_tab::register(ui, &r, Some(&text));
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(key, text.clone()));
        }
        if r.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(key));
            if text != value {
                return Some(text);
            }
        }
        None
    }

    // ------------------------------------------------------------ CSV

    /// Opens the file panel: where to export the shot list, or which CSV
    /// to import.
    pub(crate) fn ask_shot_csv(&mut self, export: bool, semicolon: bool) {
        use crate::file_chooser::{Choose, Purpose};
        let (folder, _) = crate::file_chooser::split(&self.save_dialog_default());
        let title = if export {
            "Export Shot List as CSV"
        } else {
            "Import Shot List from CSV"
        };
        let request = Choose::PassCsv {
            folder,
            title,
            name: export.then(|| "Shots.csv".to_owned()),
        };
        if !self.choose(request, Purpose::ShotCsv { export, semicolon }) {
            self.status = format!(
                "{title}: no file panel here; type operandi.shot.{} path:<file>",
                if export { "exportCsv" } else { "importCsv" }
            );
        }
    }

    /// The file panel's answer: export now, or dry-run the import and wait
    /// for OK.
    pub(crate) fn shot_csv_chosen(&mut self, export: bool, semicolon: bool, path: &Path) {
        let file = arg(&path.display().to_string());
        if export {
            let semi = if semicolon { " semicolon:true" } else { "" };
            self.execute(&format!("operandi.shot.exportCsv path:{file}{semi}"));
            return;
        }
        if self.refuse_empty_file("Import CSV", path) {
            return;
        }
        let line = format!("operandi.shot.importCsv path:{file} create:true dryRun:true");
        let report = match self.execute_reporting(self.history.ui_source, &line) {
            Ok(()) => Ok(self
                .editor
                .anim
                .note
                .take()
                .unwrap_or_else(|| "Nothing changes".into())),
            Err(e) => Err(e),
        };
        self.shots_ui.csv_preview = Some((path.to_path_buf(), report));
    }

    fn shot_csv_preview(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let Some((path, report)) = self.shots_ui.csv_preview.clone() else {
            return;
        };
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(RichText::new(format!("Import {file} into the shot list")).strong());
            match &report {
                Ok(r) => {
                    ui.label(r.as_str());
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().warn_fg_color, e);
                }
            }
            ui.horizontal(|ui| {
                if ui
                    .gated(
                        crate::unavailable::unless(report.is_ok(), "The file can't be imported"),
                        egui::Button::new("Import"),
                    )
                    .on_hover_text("One undo step")
                    .clicked()
                {
                    lines.push(format!(
                        "operandi.shot.importCsv path:{} create:true",
                        arg(&path.display().to_string())
                    ));
                    self.shots_ui.csv_preview = None;
                }
                if ui.button("Cancel").clicked() {
                    self.shots_ui.csv_preview = None;
                }
            });
        });
    }
}

/// The header row: fixed columns, then one per shown group and actor
/// (right-click hides it).
fn shot_header(
    ui: &mut Ui,
    groups: &[(u64, String)],
    actors: &[(u64, String)],
    lines: &mut Vec<String>,
) {
    for h in ["", "", "Code", "Name", "Frames", "Camera"] {
        ui.label(RichText::new(h).strong());
    }
    for (g, name) in groups {
        ui.label(RichText::new(name).strong())
            .on_hover_text("Pass group: each shot picks its pass here. Right-click to hide.")
            .context_menu(|ui| {
                if ui.button("Hide Column").clicked() {
                    lines.push(format!("operandi.shot.hideGroup group:{g}"));
                    ui.close();
                }
            });
    }
    for (actor, name) in actors {
        ui.label(RichText::new(name).strong())
            .on_hover_text("Actor: each shot picks the action it plays here. Right-click to hide.")
            .context_menu(|ui| {
                if ui.button("Hide Column").clicked() {
                    lines.push(format!("operandi.shot.hideActor actor:{actor}"));
                    ui.close();
                }
            });
    }
    ui.label(RichText::new("Status").strong());
    ui.label(RichText::new("Renders").strong());
    ui.end_row();
}
