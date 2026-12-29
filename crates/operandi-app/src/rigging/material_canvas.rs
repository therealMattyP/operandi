//! A Node Material's graph on the shared Schematic level (node graph plan
//! 3.6 step 2, #2548; spec page 05 section 3, NG-311): draws what
//! `nodes/material_level.rs` reads, selects on it and goes into its groups.
//! Its values edit in the nodes and in the side panel
//! (`material_values.rs`) and its nodes move (NG-311d). Wires are
//! `material_wires.rs`, new nodes `material_add.rs` and Arrange
//! `material_arrange.rs` (NG-311e).
use super::material_values::{self, Edits};
use super::material_wires::Wires;
use super::schematic_canvas::{PresetNav, rig_style};
use crate::Operandi;
use crate::node_canvas::canvas::{BoxFrame, CanvasInput};
use crate::node_canvas::events::{CanvasEvent, MoveEnd};
use crate::node_canvas::model::PortRef;
use crate::nodes::material_level::{
    AddTo, ENDS_STAY, VIEW_ONLY, address, blender_scope, closed_sizes, inside, step_into,
};
use crate::nodes::node_material_ui::node_values;
use crate::nodes::schematic_level::{FitWords, level_style};
use crate::theme;
use eframe::egui::{self, Ui};
use operandi_core::Command;
use operandi_core::materialx::source::NodeAt;
use operandi_core::nodes::graph_layer_edit::{Gesture, GraphEdit};
use operandi_core::nodes::mtlx_graph::{self, GraphLevel, to_mtlx_place};
use operandi_core::schematic_layout::ADD;
use operandi_core::shader_tree::{NodeKind, ShaderTreeEdit};
use std::cell::RefCell;
use std::sync::Arc;

/// The side panel's width when first shown, in points.
const VALUES_W: f32 = 220.;

/// The toolbar's Fit group on a material graph.
const FIT_WORDS: FitWords = FitWords {
    select_first: "Select a node first",
    fit_selected: "Fit Selected: frame the selected nodes (Frame Selection)",
};

/// Why the graph doesn't render, one line each.
fn problem_lines(ui: &mut Ui, level: &GraphLevel) {
    for p in &level.problems {
        ui.colored_label(theme::error(), &p.reason);
    }
}

/// `node` at page point `at`, drawn `width` wide, as the graph saves it.
pub(super) fn placed(node: NodeAt, [x, y]: [f32; 2], width: f32) -> (NodeAt, [f64; 2], f64) {
    let [width, _] = to_mtlx_place([width.into(), 0.]);
    (node, to_mtlx_place([x.into(), y.into()]), width)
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
            .show_inside(ui, |ui| self.material_canvas(ui, &level, &mut edits));
        self.material_values_edit(&level, edits);
        self.material_input_list(ui);
        self.material_add_browser(ui.ctx());
        self.material_replace_dialog(ui.ctx());
        self.material_release_held(ui);
    }

    /// The panel on the right: the graph's name and state, and the selected
    /// node's values.
    fn material_values_panel(&mut self, ui: &mut Ui, level: &GraphLevel, edits: &mut Edits) {
        let id = self.schematic_salt("node-graph-values");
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
        egui::SidePanel::right(id)
            .default_width(VALUES_W)
            .resizable(true)
            .show_inside(ui, |ui| {
                ui.strong(&level.name);
                if let Some(why) = &level.read_only {
                    ui.weak(why);
                }
                problem_lines(ui, level);
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| match node {
                    _ if selected.len() > 1 => {
                        ui.weak(format!("{} nodes selected", selected.len()));
                    }
                    Some(n) if graph.materialx.is_some() => {
                        material_values::panel(ui, level, n, w.level.held.as_ref(), edits);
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
    }

    fn material_canvas(&mut self, ui: &mut Ui, level: &Arc<GraphLevel>, edits: &mut Edits) {
        let mut style = level_style(rig_style(ui), self.wire_spread_of());
        style.group_moves = true;
        let editable = level.read_only.is_none();
        style.locked_drag = Some(if editable { ENDS_STAY } else { VIEW_ONLY });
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
        let refused = RefCell::new(Vec::new());
        let accepts = |a: &PortRef, b: &PortRef| {
            let why = wires.refusal(a, b);
            let takes = why.is_none();
            refused.borrow_mut().extend(why.map(|why| (b.clone(), why)));
            takes
        };
        let shell = &mut self.graph_window.level.shell;
        let input = CanvasInput {
            model: &model,
            style: &style,
            nav: &PresetNav(&self.input_preferences),
            accepts: &accepts,
            tool: Some(tool),
            outside_wire: None,
            pinned: None,
        };
        let mut extras =
            |ui: &mut Ui, f: BoxFrame| material_values::show_fields(ui, &f, &fields, edits);
        let out = shell.show(ui, &input, &mut extras);
        self.graph_window.level_view_out();
        // Why the port under the dragged wire can't take it (NG-180).
        let refused = refused.into_inner();
        let under = refused
            .iter()
            .find(|(p, _)| Some(p) == out.hover.port.as_ref());
        if let Some((_, why)) = under {
            egui::Tooltip::always_open(
                ui.ctx().clone(),
                ui.layer_id(),
                egui::Id::new("material-wire-refused"),
                egui::PopupAnchor::Pointer,
            )
            .show(|ui| ui.label(why));
        }
        self.graph_window.level.over = out.hover.node.map(|n| n.0);
        for event in out.events {
            if let Some(event) = self.graph_window.level.shell.take_selection(event) {
                self.material_event(event);
            }
        }
        // Tab adds at the pointer, or into the selected wire (NG-170).
        // Taken before egui's focus moves with it.
        if ui.rect_contains_pointer(out.response.rect)
            && self.graph_window.level.adding.is_none()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
        {
            self.material_add_key();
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
            // On empty space, or into the wire under it (NG-457, NG-458).
            CanvasEvent::ContextMenu { hits, page, screen } if hits.node.is_none() => {
                let to = hits.wire.map_or(AddTo::At(page), AddTo::Into);
                self.material_add_open(to, screen);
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
            CanvasEvent::Refused(why) => self.status = why,
            _ => {}
        }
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
        let mut places = Vec::new();
        let widths = closed_sizes(&level, None).into_iter().map(|size| size.x);
        let boxes = model.boxes.iter().zip(widths);
        for (b, width) in boxes.filter(|(b, _)| b.movable) {
            let own = moved.iter().find(|(key, _)| *key == b.id.0);
            let at = own.map_or([b.rect[0], b.rect[1]], |(_, to)| *to);
            places.push(placed(self.material_node_at(&b.id.0)?, at, width));
        }
        Ok((!places.is_empty()).then_some(GraphEdit::Arrange(places)))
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
        let mark = self.editor.history_mark();
        self.material_edit(GraphEdit::Steps {
            label: label.to_owned(),
            edits: places.into_iter().chain(edits).collect(),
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

    /// Whether the graph can be edited; when it can't, says why.
    pub(super) fn material_editable(&mut self) -> bool {
        let why = match self.material_level() {
            Ok(level) => level.read_only.clone(),
            Err(why) => Some(why),
        };
        let editable = why.is_none();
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
