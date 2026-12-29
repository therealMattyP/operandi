//! The + IN of a node on a Node Material's graph (S3, #2726; NG-311e,
//! NG-115, NG-178): the list of the inputs the node doesn't show, those in
//! use being its rows already. A wire let go on it goes into the input
//! picked; with no wire, the input joins the node's rows with its default
//! value, to be changed or wired there. The look is the rig's channel list.
use super::material_wires::node;
use super::schematic_channel_pick::PickRow;
use super::schematic_menu_list::{
    MENU_BESIDE, MENU_MARGIN, RowLook, menu_frame, menu_row, scrolled_rows,
};
use crate::Operandi;
use crate::node_canvas::model::{PortRef, Side};
use crate::nodes::material_level::{InputPick, unlisted};
use eframe::egui::{self, Align2, Ui, vec2};
use operandi_core::nodes::graph_layer_edit::GraphEdit;
use operandi_core::nodes::graph_model;

/// Wide enough for a surface's longest input names.
const LIST_W: f32 = 210.;
/// Why an input can't be listed with no wire.
const NO_VALUE: &str = "This input has no value of its own: drop a wire on + IN to use it";

impl Operandi {
    /// Opens the list of node `key`'s other inputs at the pointer, for
    /// `wire` when one was let go there.
    pub(super) fn material_pick_input(
        &mut self,
        key: String,
        wire: Option<(PortRef, Option<PortRef>)>,
    ) {
        if !self.material_editable() {
            return;
        }
        let level = &mut self.graph_window.level;
        level.pick = Some(InputPick {
            node: key,
            wire,
            at: level.shell.pointer,
            search: String::new(),
        });
    }

    /// The list's rows, in the node's own order; those that can't be picked
    /// have the reason.
    pub(super) fn material_input_rows(&mut self, pick: &InputPick) -> Vec<PickRow> {
        let rows = self.material_wires(|w| {
            let n = node(w.level, &pick.node)?;
            let row = |name: &str| {
                let refused = match &pick.wire {
                    Some((from, _)) => {
                        let to = PortRef::new(pick.node.as_str(), name, Side::Input);
                        w.refusal(from, &to)
                    }
                    None => {
                        let own = graph_model::PortRef::new(n.key.clone(), name);
                        let has = w.level.values.contains_key(&own);
                        (!has).then(|| NO_VALUE.to_owned())
                    }
                };
                PickRow {
                    name: name.to_owned(),
                    refused,
                }
            };
            Some(unlisted(w.level, n).map(row).collect())
        });
        rows.ok().flatten().unwrap_or_default()
    }

    /// Draws the open list; a pick or a cancel closes it.
    pub(super) fn material_input_list(&mut self, ui: &Ui) {
        let Some(mut pick) = self.graph_window.level.pick.take() else {
            return;
        };
        let all = self.material_input_rows(&pick);
        if all.is_empty() {
            return;
        }
        let mut chosen = None;
        // Left of the button, or right of it when there's no room.
        let room = LIST_W + MENU_BESIDE + 2. * MENU_MARGIN;
        let fits = pick.at.x - room >= ui.ctx().content_rect().left();
        let (pivot, beside) = if fits {
            (Align2::RIGHT_CENTER, -MENU_BESIDE)
        } else {
            (Align2::LEFT_CENTER, MENU_BESIDE)
        };
        let shown = egui::Area::new(egui::Id::new("material-inputs"))
            .pivot(pivot)
            .fixed_pos(pick.at + vec2(beside, 0.))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                menu_frame(ui).show(ui, |ui| {
                    ui.set_width(LIST_W);
                    let field = ui.add(
                        crate::controls::field_edit::singleline(&mut pick.search)
                            .hint_text("Search")
                            .frame(false)
                            .desired_width(f32::INFINITY),
                    );
                    crate::controls::numeric_tab::register(ui, &field, Some(&pick.search));
                    field.request_focus();
                    ui.separator();
                    let search = pick.search.trim().to_lowercase();
                    let rows = || all.iter().filter(|r| r.name.contains(&search));
                    // Enter takes the first input that fits.
                    if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        chosen = rows().find(|r| r.refused.is_none()).cloned();
                    }
                    let look = RowLook {
                        input: true,
                        held: false,
                        pointer: None,
                        dot: None,
                    };
                    scrolled_rows(ui, all.len(), |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        for row in rows() {
                            if menu_row(ui, row, &look).clicked {
                                chosen = Some(row.clone());
                            }
                        }
                    });
                });
            });
        if let Some(row) = chosen {
            self.material_input_picked(&pick, &row.name);
            return;
        }
        let menu = shown.response.rect;
        let close = ui.input(|i| {
            let outside = i.pointer.latest_pos().is_none_or(|p| !menu.contains(p));
            i.key_pressed(egui::Key::Escape) || (i.pointer.any_pressed() && outside)
        });
        if !close {
            self.graph_window.level.pick = Some(pick);
        }
    }

    /// Input `name` was picked: wires it, or lists it on the node.
    pub(super) fn material_input_picked(&mut self, pick: &InputPick, name: &str) {
        let to = PortRef::new(pick.node.as_str(), name, Side::Input);
        if let Some((from, lifted)) = &pick.wire {
            self.material_connect(from, &to, lifted.clone());
            return;
        }
        let read = self.material_wires(|w| {
            let n = node(w.level, &pick.node)?;
            let own = graph_model::PortRef::new(n.key.clone(), name);
            Some((w.end(&to).ok()?.0, w.level.values.get(&own)?.text.clone()))
        });
        let Ok(Some((node, text))) = read else {
            self.status = NO_VALUE.into();
            return;
        };
        let edit = GraphEdit::SetValue {
            node,
            input: name.to_owned(),
            value: Some(text),
        };
        self.material_steps(&format!("Show Input {name}"), vec![edit]);
    }
}
