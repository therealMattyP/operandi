//! The Bake Items panel (bake items spec v2, sections 3, 8 and 9): the
//! scene's bake items as a list on the shared tree list (UIC-130), the
//! buttons that bake them, and the picked one's settings
//! (bake_items_form.rs).
//!
//! - Every change runs an `operandi.bake.item.*` line (UIC-160) and is one
//!   undo step.
//! - What is wrong with the picked item shows above its settings, and the
//!   bake buttons ask first when something is wrong with an item they are
//!   about to bake. A bake started by a command never asks.
use super::bake_items_form::{Draft, Facts};
use crate::icons::Icon;
use crate::tree_list::{self, ClickHow, Column, RowIcon, Selected, TreeEvent, TreeHooks};
use crate::tree_list::{TreeRow, TreeSpec};
use crate::unavailable::{Gate, unless};
use crate::*;
use operandi_core::bake_items::BakeKind;
use operandi_core::bake_items::checks::bake_problems;
use operandi_core::evaluate::Purpose;

/// The list's share of the panel's height, at most.
const LIST_SHARE: f32 = 0.3;
/// The list's least height: a few rows with their header.
const LIST_MIN: f32 = 90.;
const DIALOG: &str = "Bake Items";

/// The panel's view state (not part of the document, not undone).
#[derive(Default)]
pub(crate) struct BakeItemsPanel {
    pub(crate) tree: tree_list::TreeState<u64>,
    /// The picked bake items, in the order they were picked: Bake Selected
    /// bakes them in it. The form shows the last one.
    pub(crate) picked: Vec<u64>,
    anchor: Option<u64>,
    /// The form's edit that isn't a command yet (text being typed).
    pub(super) draft: Option<Draft>,
    /// What the form reads from the whole scene, kept until it changes.
    pub(super) facts: Option<Facts>,
    /// The question a bake button asks before it bakes.
    pub(crate) question: Option<Question>,
}

/// Something is wrong with the items about to be baked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Question {
    items: Vec<u64>,
    pub(crate) text: String,
    /// Some item can bake; otherwise there is only something to read.
    pub(crate) can_bake: bool,
}

fn spec() -> TreeSpec {
    TreeSpec {
        id: "bake-items-tree",
        columns: vec![Column::name()],
        own_search: false,
        last_fills: false,
    }
}

/// `ids` as a command's list.
pub(super) fn id_list(ids: &[u64]) -> String {
    let ids: Vec<String> = ids.iter().map(u64::to_string).collect();
    ids.join(",")
}

/// The list's right-click menu.
struct Hooks<'a> {
    app: &'a mut Operandi,
}

impl TreeHooks<u64> for Hooks<'_> {
    fn has_row_menu(&self, _key: u64) -> bool {
        true
    }
    fn row_menu(&mut self, ui: &mut Ui, key: u64, rename: &mut dyn FnMut()) {
        self.app.menu_owned_input = true;
        if ui.button("Rename…").clicked() {
            rename();
            ui.close();
        }
        if ui
            .button("Delete")
            .on_hover_text("Delete this bake item; pictures it saved stay on disk")
            .clicked()
        {
            self.app
                .execute(&format!("operandi.bake.item.delete items:{key}"));
            ui.close();
        }
    }
}

impl Operandi {
    /// The panel (`PanelKind::BakeItems`).
    pub(crate) fn bake_items_panel(&mut self, ui: &mut Ui, area: Rect) {
        let mut panel = std::mem::take(&mut self.bake_items);
        let there = |id: &u64| self.editor.scene.bake_item(*id).is_some();
        panel.picked.retain(there);
        self.bake_items_tools(ui, &mut panel);
        let list_height = (area.height() * LIST_SHARE).max(LIST_MIN);
        ui.allocate_ui(vec2(ui.available_width(), list_height), |ui| {
            self.bake_items_list(ui, &mut panel);
        });
        self.bake_buttons(ui, &mut panel);
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("bake-items-form")
            .show(ui, |ui| self.bake_item_form(ui, &mut panel));
        self.bake_question(ui.ctx(), &mut panel);
        self.bake_items = panel;
    }

    /// The row above the list (UIC-132): add and delete.
    fn bake_items_tools(&mut self, ui: &mut Ui, panel: &mut BakeItemsPanel) {
        let (mut add, mut delete) = (None, false);
        let picked = !panel.picked.is_empty();
        tree_list::tool_row(ui, &mut panel.tree, true, |ui, side| {
            if side != tree_list::Side::Left {
                return;
            }
            for (label, kind, tip) in [
                (
                    "Add Bake Item",
                    BakeKind::Outputs,
                    "Add a bake of render outputs into pictures to the scene",
                ),
                (
                    "Add Texture Bake Item",
                    BakeKind::Textures,
                    "Add a bake into textures of the Shader Tree, such as colour or normal maps",
                ),
            ] {
                if ui.button(label).on_hover_text(tip).clicked() {
                    add = Some(kind);
                }
            }
            delete = ui
                .gated(
                    unless(picked, "Pick a bake item first"),
                    egui::Button::new("Delete"),
                )
                .on_hover_text("Delete the picked bake items; pictures they saved stay on disk")
                .clicked();
        });
        if let Some(kind) = add {
            self.execute(&format!("operandi.bake.item.add kind:{}", kind.word()));
            panel.picked = self
                .editor
                .scene
                .bake_items
                .last()
                .map(|b| b.id)
                .into_iter()
                .collect();
        }
        if delete {
            let items = id_list(&panel.picked);
            self.execute(&format!("operandi.bake.item.delete items:{items}"));
        }
    }

    fn bake_items_list(&mut self, ui: &mut Ui, panel: &mut BakeItemsPanel) {
        if self.editor.scene.bake_items.is_empty() {
            crate::form::rows::note(
                ui,
                "No bake items in this scene. Click Add Bake Item to make one.",
            );
            return;
        }
        let rows: Vec<TreeRow<u64>> = (self.editor.scene.bake_items.iter())
            .map(|item| {
                let mut row = TreeRow::new(item.id, 0, item.name.clone(), 1);
                row.icon = RowIcon::Icon(match item.kind {
                    BakeKind::Outputs => Icon::ListBake,
                    BakeKind::Textures => Icon::ListBakeTextures,
                });
                row.renamable = true;
                row.selected = match panel.picked.iter().position(|&id| id == item.id) {
                    None => Selected::No,
                    Some(k) if k + 1 == panel.picked.len() => Selected::Primary,
                    Some(_) => Selected::Yes,
                };
                row
            })
            .collect();
        let mut editors = std::mem::take(&mut self.text_editors);
        let events = tree_list::show(
            ui,
            &spec(),
            &mut panel.tree,
            &rows,
            &mut Hooks { app: self },
            &mut editors,
        );
        self.text_editors = editors;
        for event in events {
            self.bake_items_event(panel, event);
        }
    }

    pub(super) fn bake_items_event(&mut self, panel: &mut BakeItemsPanel, event: TreeEvent<u64>) {
        match event {
            TreeEvent::Click { key, how } => {
                let order: Vec<u64> = self.editor.scene.bake_items.iter().map(|b| b.id).collect();
                tree_list::click_select(&mut panel.picked, &mut panel.anchor, &order, key, how);
                // The form shows the row just clicked.
                if how == ClickHow::Range
                    && let Some(at) = panel.picked.iter().position(|&id| id == key)
                {
                    let last = panel.picked.remove(at);
                    panel.picked.push(last);
                }
            }
            TreeEvent::Rename { key, name } => self.execute(&format!(
                "operandi.bake.item.set item:{key} name:{}",
                super::bake_items_form::arg(name.trim())
            )),
            _ => {}
        }
    }

    /// Bake Selected and Bake All, or Cancel while they run.
    fn bake_buttons(&mut self, ui: &mut Ui, panel: &mut BakeItemsPanel) {
        use crate::form::rows::button;
        if self.render.bakes.is_some() {
            if button(ui, "Cancel Bake")
                .on_hover_text("Stop baking; pictures already finished are kept")
                .clicked()
            {
                self.execute("operandi.bake.item.bake cancel:true");
            }
            return;
        }
        let no_cycles = unless(
            operandi_cycles::available(),
            crate::command_handlers::NO_CYCLES,
        );
        let mut bake = None;
        let why = no_cycles.or(unless(!panel.picked.is_empty(), "Pick a bake item first"));
        ui.gated_ui(why, |ui| {
            let tip = "Bake the picked bake items, in the order they were picked";
            if button(ui, "Bake Selected").on_hover_text(tip).clicked() {
                bake = Some(panel.picked.clone());
            }
        });
        let all = &self.editor.scene.bake_items;
        let why = no_cycles.or(unless(!all.is_empty(), "The scene has no bake items"));
        ui.gated_ui(why, |ui| {
            let tip = "Bake every bake item in the scene";
            if button(ui, "Bake All").on_hover_text(tip).clicked() {
                bake = Some(all.iter().map(|b| b.id).collect());
            }
        });
        if let Some(items) = bake {
            self.ask_bake(panel, items);
        }
    }

    /// Bakes `items`, after a question when something is wrong with them.
    pub(super) fn ask_bake(&mut self, panel: &mut BakeItemsPanel, items: Vec<u64>) {
        self.commit_bake_draft(panel);
        panel.question = self.bake_doubts(&items);
        if panel.question.is_none() {
            let items = id_list(&items);
            self.execute(&format!("operandi.bake.item.bake items:{items}"));
        }
    }

    /// The question about `items`; none when all is well with them.
    fn bake_doubts(&self, items: &[u64]) -> Option<Question> {
        let scene = self.editor.evaluated(Purpose::Final);
        let mut lines = Vec::new();
        let (mut can_bake, mut folders) = (false, false);
        for item in items.iter().filter_map(|&id| scene.bake_item(id)) {
            let problems = bake_problems(&scene, item);
            // A missing folder is no obstacle: OK makes it.
            let bakes = !problems.iter().any(|p| p.stops && !p.needs_folder);
            folders |= bakes && problems.iter().any(|p| p.needs_folder);
            can_bake |= bakes;
            for problem in &problems {
                lines.push(format!("{}: {}.", item.name, problem.text));
            }
            if !bakes {
                lines.push(format!("{} won't be baked.", item.name));
            }
        }
        if lines.is_empty() {
            return None;
        }
        if can_bake {
            lines.push(match folders {
                true => "Create the folder and bake?".into(),
                false => "Bake anyway?".into(),
            });
        }
        Some(Question {
            items: items.to_vec(),
            text: lines.join("\n"),
            can_bake,
        })
    }

    fn bake_question(&mut self, ctx: &Context, panel: &mut BakeItemsPanel) {
        let Some(question) = &panel.question else {
            return;
        };
        let outcome = match question.can_bake {
            true => self.show_confirm(ctx, DIALOG, &question.text, &[]),
            false => self.show_notice(ctx, DIALOG, &question.text),
        };
        if outcome == form::Outcome::Open {
            return;
        }
        if outcome == form::Outcome::Ok && question.can_bake {
            let items = id_list(&question.items);
            self.execute(&format!(
                "operandi.bake.item.bake items:{items} createFolder:true"
            ));
        }
        panel.question = None;
    }
}
