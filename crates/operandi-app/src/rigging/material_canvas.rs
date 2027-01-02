//! A Node Material's graph on the shared Schematic level (node graph plan
//! 3.6 step 2, #2548; spec page 05 section 3, NG-311): draws what
//! `nodes/material_level.rs` reads, selects on it and goes into its groups.
//! Its values edit in the nodes and in the side panel
//! (`material_values.rs`) and its nodes move (NG-311d). Wires are
//! `material_wires.rs`, new nodes `material_add.rs` and Arrange
//! `material_arrange.rs` (NG-311e), and groups `material_groups.rs`
//! (NG-311g). The level's own ends are the columns at
//! the canvas's edges (NG-272, `nodes/material_columns.rs`).
use super::material_group_panel::{self as group_panel, group_view};
use super::material_groups::{self, GROUP_TIP, UNGROUP_TIP};
use super::material_state::node_problem;
use super::material_values::{self, Edits};
use super::material_wires::Wires;
use super::schematic_canvas::{PresetNav, rig_style};
use crate::Operandi;
use crate::controls::unavailable::Gate;
use crate::node_canvas::canvas::{BoxFrame, CanvasInput};
use crate::node_canvas::events::{CanvasEvent, MoveEnd};
use crate::node_canvas::model::{CanvasModel, PortRef};
use crate::nodes::material_columns::{end_key, event_on_level, on_level};
use crate::nodes::material_level::{
    AddTo, VIEW_ONLY, address, blender_scope, closed_sizes, inside, step_into,
};
use crate::nodes::node_material_ui::node_values;
use crate::nodes::schematic_banks::{COLUMNS, column_at, pin};
use crate::nodes::schematic_level::{FitWords, level_style};
use crate::theme;
use eframe::egui::{self, Ui};
use operandi_core::Command;
use operandi_core::materialx::source::NodeAt;
use operandi_core::nodes::graph_layer_edit::{Gesture, GraphEdit};
use operandi_core::nodes::mtlx_graph::{self, GraphLevel, to_mtlx_place};
use operandi_core::schematic_layout::ADD;
use operandi_core::shader_tree::{NodeKind, ShaderTreeEdit};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The side panel's width when first shown, in points.
const VALUES_W: f32 = 220.;

/// The toolbar's Fit group on a material graph.
const FIT_WORDS: FitWords = FitWords {
    select_first: "Select a node first",
    fit_selected: "Fit Selected: frame the selected nodes (Frame Selection)",
};

/// `node` at page point `at`, drawn `width` wide, as the graph saves it.
pub(super) fn placed(node: NodeAt, [x, y]: [f32; 2], width: f32) -> (NodeAt, [f64; 2], f64) {
    let [width, _] = to_mtlx_place([width.into(), 0.]);
    (node, to_mtlx_place([x.into(), y.into()]), width)
}

/// The edit saving `level` as `model` draws it, but for the nodes `moved`.
/// `at` names a node as the graph's edits do.
pub(super) fn level_places(
    level: &GraphLevel,
    model: &CanvasModel,
    moved: &[(String, [f32; 2])],
    at: impl Fn(&str) -> Result<NodeAt, String>,
) -> Result<Option<GraphEdit>, String> {
    let mut places = Vec::new();
    let nodes = level.graph.nodes.iter().map(|n| n.key.to_string());
    let widths: BTreeMap<String, f32> = nodes
        .zip(closed_sizes(level, None).into_iter().map(|size| size.x))
        .collect();
    for b in model.boxes.iter().filter(|b| b.movable) {
        let width = widths.get(&b.id.0).copied().unwrap_or(b.rect[2]);
        let own = moved.iter().find(|(key, _)| *key == b.id.0);
        let to = own.map_or([b.rect[0], b.rect[1]], |(_, to)| *to);
        places.push(placed(at(&b.id.0)?, to, width));
    }
    Ok((!places.is_empty()).then_some(GraphEdit::Arrange(places)))
}

impl Operandi {
    /// The Node Material level's body on the current Schematic panel.
    pub(crate) fn material_level_body(&mut self, ui: &mut Ui) {
        let level = match self.material_level() {
            Ok(level) => level,
            Err(e) => {
                ui.colored_label(theme::error(), e);
                return;
            }
        };
        let mut edits = Edits::new();
        self.material_values_panel(ui, &level, &mut edits);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                self.material_state_lines(ui, &level);
                self.material_canvas(ui, &level, &mut edits);
            });
        self.material_values_edit(&level, edits);
        self.material_input_list(ui);
        self.material_node_menu(ui, &level);
        self.graph_window.level.shell.show_no_add(ui);
        self.material_add_browser(ui.ctx());
        self.material_replace_dialog(ui.ctx());
        self.material_release_held(ui);
    }

    /// The panel on the right: the graph's name, and the selected node's
    /// values and problem.
    fn material_values_panel(&mut self, ui: &mut Ui, level: &GraphLevel, edits: &mut Edits) {
        let id = self.schematic_salt("node-graph-values");
        let mut naming = self.graph_window.level.naming.take();
        let w = &self.graph_window;
        let tree = &self.editor.scene.shader_tree;
        let Some(graph) = w.graph.and_then(|g| tree.node_graphs.get(g)) else {
            return;
        };
        let layer = (w.layer.and_then(|l| tree.get(l))).and_then(|n| match &n.kind {
            NodeKind::NodeMaterial(m) if m.graph == w.graph => Some(m),
            _ => None,
        });
        let selected = &w.level.shell.selected;
        let one = selected.first().filter(|_| selected.len() == 1);
        let node = one.and_then(|key| {
            let nodes = level.graph.nodes.iter();
            nodes.into_iter().find(|n| n.key.to_string() == *key)
        });
        let own = one.map(String::as_str);
        let group = (selected.len() < 2)
            .then(|| group_view(level, &w.inside, own))
            .flatten()
            .filter(|_| graph.materialx.is_some());
        let can = material_groups::can(level, selected);
        let fixed = level.read_only.is_some();
        let mut asks = Vec::new();
        let (mut make, mut undo) = (false, false);
        egui::SidePanel::right(id)
            .default_width(VALUES_W)
            .resizable(true)
            .show_inside(ui, |ui| {
                ui.strong(&level.name);
                if let Some(why) = node.and_then(|n| node_problem(level, &n.key)) {
                    ui.colored_label(theme::error(), why);
                }
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| match node {
                    _ if selected.len() > 1 => {
                        ui.weak(format!("{} nodes selected", selected.len()));
                        let button = ui.gated(can.group.as_deref(), egui::Button::new("Group"));
                        make = button.on_hover_text(GROUP_TIP).clicked();
                        if can.ungroup.is_none() {
                            let button = ui.button("Ungroup");
                            undo = button.on_hover_text(UNGROUP_TIP).clicked();
                        }
                    }
                    Some(n) if graph.materialx.is_some() => {
                        if let Some(g) = &group {
                            group_panel::heading(ui, g, &mut naming, fixed, &mut asks);
                        }
                        material_values::panel(ui, level, n, w.level.held.as_ref(), edits);
                        if let Some(g) = &group {
                            group_panel::ports(ui, g, &mut naming, fixed, &mut asks);
                        }
                    }
                    None if group.is_some() => {
                        let g = group.as_ref().expect("checked");
                        group_panel::heading(ui, g, &mut naming, fixed, &mut asks);
                        group_panel::ports(ui, g, &mut naming, fixed, &mut asks);
                    }
                    // A Blender-style node also has settings, ramps and
                    // pictures; with no node, the graph's exposed inputs.
                    n => {
                        let shown = blender_scope(graph, &address(graph.id, &w.inside));
                        let nodes = &shown.material.nodes;
                        let at = n.and_then(|n| nodes.iter().position(|m| m.name == n.label));
                        node_values(ui, &shown, at, layer);
                    }
                });
            });
        self.graph_window.level.naming = naming.filter(|_| group.is_some());
        if let Some(g) = group {
            self.material_group_asks(&g, asks);
        }
        if make {
            self.material_group();
        }
        if undo {
            self.material_ungroup();
        }
    }

    fn material_canvas(&mut self, ui: &mut Ui, level: &Arc<GraphLevel>, edits: &mut Edits) {
        let mut style = level_style(rig_style(ui), self.wire_spread_of());
        style.group_moves = true;
        style.locked_drag = level.read_only.is_some().then_some(VIEW_ONLY);
        let tool = self
            .graph_window
            .level
            .shell
            .tool(self.ui_preferences.graph_lasso);
        self.graph_window.level_view_in();
        let model = self.graph_window.level.model(level);
        let fields = self.graph_window.level.fields();
        let checks = self.graph_window.level.checks(level);
        let wires = Wires {
            tree: &self.editor.scene.shader_tree,
            at: address(
                self.graph_window.graph.unwrap_or_default(),
                &self.graph_window.inside,
            ),
            level,
            checks: &checks,
        };
        let refuses = |a: &PortRef, b: &PortRef| wires.refusal(&on_level(a), &on_level(b));
        let accepts = |a: &PortRef, b: &PortRef| refuses(a, b).is_none();
        let shell = &mut self.graph_window.level.shell;
        let pinned = pin(ui.available_rect_before_wrap());
        let input = CanvasInput {
            model: &model,
            style: &style,
            nav: &PresetNav(&self.input_preferences),
            accepts: &accepts,
            refuses: Some(&refuses),
            tool: Some(tool),
            outside_wire: None,
            pinned: Some(pinned.clone()),
        };
        let mut extras =
            |ui: &mut Ui, f: BoxFrame| material_values::show_fields(ui, &f, &fields, edits);
        let out = shell.show(ui, &input, &mut extras);
        self.graph_window.level_view_out();
        // Why the graph stops at the node under the pointer (NG-311f).
        let hovered = (out.hover.node.as_ref())
            .filter(|_| !ui.input(|i| i.pointer.any_down()))
            .and_then(|id| level.graph.nodes.iter().find(|n| n.key.to_string() == id.0));
        if let Some(why) = hovered.and_then(|n| node_problem(level, &n.key)) {
            egui::Tooltip::always_open(
                ui.ctx().clone(),
                ui.layer_id(),
                egui::Id::new("material-node-problem"),
                egui::PopupAnchor::Pointer,
            )
            .show(|ui| ui.colored_label(theme::error(), why));
        }
        let banks = model.boxes.iter().find(|b| b.id.0 == COLUMNS);
        let banks = banks.and_then(|b| b.banks);
        let pointer = self.graph_window.level.shell.pointer;
        let column = banks.and_then(|b| column_at(pinned.1, &b, out.transform.zoom, pointer));
        let node = out.hover.node.map(|n| n.0);
        self.graph_window.level.over = column.map(|c| end_key(c).to_owned()).or(node);
        for event in out.events {
            self.material_canvas_event(event);
        }
        // Tab adds at the pointer, or into the selected wire (NG-170).
        if ui.rect_contains_pointer(out.response.rect)
            && column.is_none()
            && self.graph_window.level.adding.is_none()
            && self.take_add_key(ui)
        {
            self.material_add_key();
        }
        if out.response.hovered() {
            self.material_group_keys(ui);
        }
    }

    /// What the canvas reported: the selection first, as every level does,
    /// then the rest with the columns' ports named as the level names them.
    pub(super) fn material_canvas_event(&mut self, event: CanvasEvent) {
        let shell = &mut self.graph_window.level.shell;
        let event = shell.take_selection(event);
        // The columns are no node: a box round everything leaves them out.
        shell.selected.remove(COLUMNS);
        if let Some(event) = event {
            self.material_event(event_on_level(event));
        }
    }

    pub(super) fn material_event(&mut self, event: CanvasEvent) {
        match event {
            CanvasEvent::Clicked(hits) => {
                if let Some(plus) = hits.port.as_ref().filter(|p| p.port == ADD) {
                    self.material_pick_input(plus.node.0.clone(), None);
                    return;
                }
                let wire = hits.wire.filter(|_| hits.node.is_none());
                let node = hits.node.map(|n| n.0);
                self.graph_window.level.shell.clicked(node, wire);
            }
            // Reported only for a box that opens a group (NG-153).
            CanvasEvent::OpenLevel(id) => self.material_go_in(&id.0),
            CanvasEvent::Cut { wires } if wires.is_empty() => {}
            CanvasEvent::Cut { wires } => self.material_cut(&wires),
            CanvasEvent::DeleteKey { .. } => self.material_delete(),
            CanvasEvent::WireDropped { from, lifted, drop } => {
                self.material_wire_dropped(&from, lifted, drop);
            }
            // Nothing is added under a column.
            CanvasEvent::ContextMenu { .. } if self.material_over_column() => {}
            // On empty space, or into the wire under it (NG-457, NG-458).
            CanvasEvent::ContextMenu { hits, page, screen } if hits.node.is_none() => {
                let to = hits.wire.map_or(AddTo::At(page), AddTo::Into);
                self.material_add_open(to, screen);
            }
            CanvasEvent::ContextMenu { hits, screen, .. } => {
                if let Some(node) = hits.node {
                    self.material_open_menu(node.0, screen);
                }
            }
            CanvasEvent::MovedWith { boxes, end } => {
                let boxes = boxes.into_iter().filter(|_| end == MoveEnd::Finished);
                self.graph_window.level.moved_with = boxes.map(|(id, _, to)| (id.0, to)).collect();
            }
            CanvasEvent::MoveEnded { id, from, to, end } => {
                let mut moved = std::mem::take(&mut self.graph_window.level.moved_with);
                if end == MoveEnd::Finished && from != to {
                    moved.push((id.0, to));
                    self.material_move(&moved);
                }
            }
            CanvasEvent::Refused(why) => self.material_refused(why),
            _ => {}
        }
    }

    /// The canvas refused a gesture: a graph that can't be edited gives its
    /// own reason and lights its line.
    fn material_refused(&mut self, why: String) {
        if self.material_editable() {
            self.status = why;
        }
    }

    /// Whether the pointer is on one of the two columns.
    fn material_over_column(&self) -> bool {
        let over = self.graph_window.level.over.as_deref();
        over.is_some_and(|key| [true, false].map(end_key).contains(&key))
    }

    /// Nodes let go at new places (NG-311d), one undo step.
    fn material_move(&mut self, moved: &[(String, [f32; 2])]) {
        match self.material_places(moved) {
            Ok(Some(places)) => self.material_edit(places),
            Ok(None) => {}
            Err(why) => self.status = why,
        }
    }

    /// The edit saving the level as it is drawn, but for the nodes `moved`:
    /// each node gets its place and its width, so that only a node that
    /// grows later makes room. `None` when no node has a place to save.
    pub(super) fn material_places(
        &mut self,
        moved: &[(String, [f32; 2])],
    ) -> Result<Option<GraphEdit>, String> {
        let level = self.material_level()?;
        let model = self.graph_window.level.model(&level);
        level_places(&level, &model, moved, |key| self.material_node_at(key))
    }

    /// Runs `edit` on the graph shown, one undo step.
    pub(super) fn material_edit(&mut self, edit: GraphEdit) {
        let Some(graph) = self.graph_window.graph else {
            return;
        };
        self.run(Command::ShaderTree(ShaderTreeEdit::Graph {
            graph,
            edit,
            gesture: Gesture::Once,
        }));
    }

    /// Runs `edits` as one undo step named `label`, all or none, on the
    /// level saved as it is drawn: a new wire or a node gone never moves
    /// the others. Whether it was made.
    pub(super) fn material_steps(&mut self, label: &str, edits: Vec<GraphEdit>) -> bool {
        let places = match self.material_places(&[]) {
            Ok(places) => places,
            Err(why) => {
                self.status = why;
                return false;
            }
        };
        self.material_run_steps(label, places.into_iter().chain(edits).collect())
    }

    /// Runs `edits` as they are, one undo step named `label`. Whether it
    /// was made.
    pub(super) fn material_run_steps(&mut self, label: &str, edits: Vec<GraphEdit>) -> bool {
        let mark = self.editor.history_mark();
        self.material_edit(GraphEdit::Steps {
            label: label.to_owned(),
            edits,
        });
        self.editor.steps_since(mark) > 0
    }

    /// Node `key` of the level shown, as the graph's edits name it.
    pub(super) fn material_node_at(&self, key: &str) -> Result<NodeAt, String> {
        let w = &self.graph_window;
        let graph = w.graph.ok_or("No graph is shown")?;
        let tree = &self.editor.scene.shader_tree;
        let (nodegraph, name) = mtlx_graph::locate(tree, &address(graph, &w.inside), key)?;
        Ok(NodeAt { nodegraph, name })
    }

    /// Whether the graph can be edited; when it can't, says why and lights
    /// the read-only line.
    pub(super) fn material_editable(&mut self) -> bool {
        let why = match self.material_level() {
            Ok(level) => level.read_only.clone(),
            Err(why) => Some(why),
        };
        let editable = why.is_none();
        self.graph_window.level.refusal.asked |= !editable;
        self.status = why.unwrap_or_else(|| std::mem::take(&mut self.status));
        editable
    }

    /// Goes into the group card `key` (NG-153).
    pub(crate) fn material_go_in(&mut self, key: &str) {
        let w = &self.graph_window;
        let graph = w.graph.and_then(|id| {
            let graphs = &self.editor.scene.shader_tree.node_graphs;
            graphs.get(id)
        });
        let Some(graph) = graph else {
            return;
        };
        let mut to = address(graph.id, &w.inside);
        let Some(step) = step_into(graph, &to, key) else {
            self.status = "This node opens no level".into();
            return;
        };
        to.path.push(step);
        let Some(inside) = inside(&self.editor.scene.shader_tree, &to) else {
            self.status = format!("There is no level {to}");
            return;
        };
        let w = &mut self.graph_window;
        w.inside = inside;
        w.pan = egui::Vec2::ZERO;
        w.zoom = 0.;
    }

    /// Fit All, Fit Selected and the zoom on a material graph.
    pub(crate) fn material_bar_frame(&mut self, ui: &mut Ui) {
        let w = &mut self.graph_window;
        w.level_view_in();
        w.level.shell.bar_frame(ui, &FIT_WORDS);
        w.level_view_out();
    }
}

#[cfg(test)]
#[path = "material_canvas_tests.rs"]
pub(super) mod tests;
