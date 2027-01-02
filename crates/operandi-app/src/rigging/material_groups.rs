//! Groups on a Node Material's graph (NG-311g, #1399): making one from the
//! selected nodes and taking it apart (NG-215), and a wire let go on a
//! column inside one, which makes a port (NG-217). A group is a MaterialX
//! nodegraph; core makes its ports and keeps the picture (NG-57, NG-59).
//! Its name and ports are edited in the side panel
//! (`material_group_panel.rs`).
use super::material_canvas::{level_places, placed};
use super::material_wires::node;
use crate::Operandi;
use crate::controls::unavailable::Gate;
use crate::node_canvas::model::{PortRef, Side};
use crate::nodes::material_columns::end_key;
use crate::nodes::material_level::{MaterialLevel, address, closed_sizes, step_into};
use eframe::egui::{self, Ui};
use operandi_core::materialx::source::NodeAt;
use operandi_core::nodes::graph_layer_edit::{GraphEdit, NewPort};
use operandi_core::nodes::graph_model::NodeRole;
use operandi_core::nodes::mtlx_graph::{self, GROUP, GraphLevel};
use operandi_core::shader_tree::ShaderTree;
use std::collections::BTreeSet;
use std::sync::Arc;

const FEW: &str = "Select two or more nodes to group";
const NO_GROUP: &str = "Select a group to ungroup";
pub(super) const GROUP_TIP: &str =
    "Put the selected nodes into a new group (Cmd+G, Ctrl+G)\noperandi.graph.group";
pub(super) const UNGROUP_TIP: &str =
    "Put the group's nodes back on this level (Cmd+Shift+G, Ctrl+Shift+G)\noperandi.graph.ungroup";

/// What the selected nodes allow: why they can't be grouped, and why none
/// of them can be ungrouped.
pub(super) struct Can {
    pub(super) group: Option<String>,
    pub(super) ungroup: Option<String>,
}

fn keys(level: &GraphLevel) -> BTreeSet<String> {
    let nodes = level.graph.nodes.iter();
    nodes.map(|n| n.key.to_string()).collect()
}

pub(super) fn is_group(level: &GraphLevel, key: &str) -> bool {
    node(level, key).is_some_and(|n| n.kind == GROUP)
}

pub(super) fn can(level: &GraphLevel, selected: &BTreeSet<String>) -> Can {
    let here = |k: &&String| node(level, k).is_some_and(|n| n.role != NodeRole::Locked);
    let count = selected.iter().filter(here).count();
    let groups = selected.iter().any(|k| is_group(level, k));
    let locked = &level.read_only;
    Can {
        group: (locked.clone()).or((count < 2).then(|| FEW.to_owned())),
        ungroup: (locked.clone()).or((!groups).then(|| NO_GROUP.to_owned())),
    }
}

/// The edit that gives the nodes inside group `key` the places they are
/// drawn at, so that they come out as they looked.
fn inner_places(
    tree: &ShaderTree,
    at: &mtlx_graph::Address,
    key: &str,
) -> Result<Option<GraphEdit>, String> {
    let gone = || format!("There's no group {key} on this level");
    let graph = tree.node_graphs.get(at.graph).ok_or_else(gone)?;
    let mut to = at.clone();
    to.path.push(step_into(graph, at, key).ok_or_else(gone)?);
    let level = Arc::new(mtlx_graph::build(tree, &to)?);
    let model = MaterialLevel::default().model(&level);
    level_places(&level, &model, &[], |key| {
        let (nodegraph, name) = mtlx_graph::locate(tree, &to, key)?;
        Ok(NodeAt { nodegraph, name })
    })
}

impl Operandi {
    /// Cmd+G (Ctrl+G) groups the selected nodes, Cmd+Shift+G ungroups the
    /// selected groups (NG-215).
    pub(super) fn material_group_keys(&mut self, ui: &Ui) {
        let (pressed, shift) = ui.input(|i| {
            let g = i.modifiers.command && i.key_pressed(egui::Key::G);
            (g, i.modifiers.shift)
        });
        match (pressed, shift) {
            (true, false) => self.material_group(),
            (true, true) => self.material_ungroup(),
            _ => {}
        }
    }

    /// Puts the selected nodes into a new group where they were, one undo
    /// step. No other node moves.
    pub(super) fn material_group(&mut self) {
        if let Err(why) = self.material_try_group() {
            self.status = why;
        }
    }

    fn material_try_group(&mut self) -> Result<(), String> {
        if !self.material_editable() {
            return Ok(());
        }
        let level = self.material_level()?;
        let selected = self.graph_window.level.shell.selected.clone();
        if let Some(why) = can(&level, &selected).group {
            return Err(why);
        }
        let there = selected.iter().filter(|k| node(&level, k).is_some());
        let nodes: Vec<NodeAt> = there
            .map(|k| self.material_node_at(k))
            .collect::<Result<_, _>>()?;
        let mut edits: Vec<GraphEdit> = self.material_places(&[])?.into_iter().collect();
        edits.push(GraphEdit::Group { nodes, name: None });
        // Tried on a copy: its name, its place and how wide it is drawn,
        // which is saved with it so that nothing makes room for it.
        let after = self.material_tried(&edits)?;
        let before = keys(&level);
        let missing = "The new group doesn't show";
        let mut sizes = after.graph.nodes.iter().zip(closed_sizes(&after, None));
        let new = sizes.find(|(n, _)| n.kind == GROUP && !before.contains(&n.key.to_string()));
        let (new, size) = new.ok_or(missing)?;
        let [x, y] = *after.places.get(&new.key).ok_or(missing)?;
        edits.push(GraphEdit::Arrange(vec![placed(
            NodeAt::top(&new.label),
            [x as f32, y as f32],
            size.x,
        )]));
        if self.material_run_steps("Group", edits) {
            let key = new.key.to_string();
            self.graph_window.level.shell.select_only(Some(key), None);
        }
        Ok(())
    }

    /// Puts the nodes of the selected groups back on this level, one undo
    /// step, and selects them.
    pub(super) fn material_ungroup(&mut self) {
        if let Err(why) = self.material_try_ungroup() {
            self.status = why;
        }
    }

    fn material_try_ungroup(&mut self) -> Result<(), String> {
        if !self.material_editable() {
            return Ok(());
        }
        let level = self.material_level()?;
        let selected = self.graph_window.level.shell.selected.clone();
        if let Some(why) = can(&level, &selected).ungroup {
            return Err(why);
        }
        let w = &self.graph_window;
        let at = address(w.graph.ok_or("No graph is shown")?, &w.inside);
        let groups: Vec<String> = (selected.into_iter())
            .filter(|k| is_group(&level, k))
            .collect();
        let mut edits: Vec<GraphEdit> = self.material_places(&[])?.into_iter().collect();
        for key in &groups {
            edits.extend(inner_places(&self.editor.scene.shader_tree, &at, key)?);
        }
        for key in &groups {
            edits.push(GraphEdit::Ungroup(self.material_node_at(key)?));
        }
        let before = keys(&level);
        if self.material_run_steps("Ungroup", edits) {
            let freed = keys(&*self.material_level()?);
            let shell = &mut self.graph_window.level.shell;
            shell.select_only(None, None);
            shell.selected = freed.difference(&before).cloned().collect();
        }
        Ok(())
    }

    /// This level as `edits` would leave it, made on a copy.
    fn material_tried(&self, edits: &[GraphEdit]) -> Result<GraphLevel, String> {
        let w = &self.graph_window;
        let graph = w.graph.ok_or("No graph is shown")?;
        let mut tree = self.editor.scene.shader_tree.clone();
        let trial = GraphEdit::Steps {
            label: String::new(),
            edits: edits.to_vec(),
        };
        tree.edit_graph(graph, &trial)?;
        mtlx_graph::build(&tree, &address(graph, &w.inside))
    }

    /// Whether the left (`true`) or right column stands for a group's own
    /// ports, which a wire can be added to.
    pub(super) fn material_on_group_column(&self, key: &str) -> Option<bool> {
        let input = [true, false].into_iter().find(|i| end_key(*i) == key)?;
        let at = self.material_node_at(key).ok()?;
        at.nodegraph.is_some().then_some(input)
    }

    /// A wire let go on a column's background makes a port there, wired to
    /// it (NG-217). `input` is the left column.
    pub(super) fn material_port_from_wire(
        &mut self,
        input: bool,
        from: &PortRef,
        lifted: Option<&PortRef>,
    ) {
        let edits = self.material_wires(|w| -> Result<_, String> {
            if input != (from.side == Side::Input) {
                let side = if input { "right" } else { "left" };
                return Err(format!("This wire goes on the {side} column"));
            }
            let mut edits = Vec::new();
            if let Some(l) = lifted {
                edits.push(GraphEdit::Disconnect(vec![w.end(l)?]));
            }
            let (group, _) = w.end(&PortRef::new(end_key(input), "", from.side))?;
            let name = group.nodegraph.ok_or("Only a group's columns take ports")?;
            let end = w.end(from)?;
            let port = if input {
                NewPort {
                    feeds: vec![end],
                    ..NewPort::default()
                }
            } else {
                NewPort {
                    output: true,
                    source: Some(end),
                    ..NewPort::default()
                }
            };
            edits.push(GraphEdit::AddPort {
                group: NodeAt::top(&name),
                port,
            });
            Ok(edits)
        });
        match edits.and_then(|e| e) {
            Ok(edits) => {
                self.material_steps("Add Group Port", edits);
            }
            Err(why) => self.status = why,
        }
    }

    /// A right-click on node `key`: its menu, on the selection when the
    /// node is part of it, else on the node alone.
    pub(super) fn material_open_menu(&mut self, key: String, at: egui::Pos2) {
        let level = &mut self.graph_window.level;
        if !level.shell.selected.contains(&key) {
            level.shell.select_only(Some(key.clone()), None);
        }
        level.menu = Some((key, at));
    }

    /// Shows a node's open menu (NG-215).
    pub(super) fn material_node_menu(&mut self, ui: &Ui, level: &GraphLevel) {
        let Some((key, at)) = self.graph_window.level.menu.take() else {
            return;
        };
        let Some(n) = node(level, &key) else {
            return;
        };
        let can = can(level, &self.graph_window.level.shell.selected);
        let mut run: Option<fn(&mut Self, &str)> = None;
        let mut close = false;
        let shown = egui::Area::new(egui::Id::new("material-node-menu"))
            .fixed_pos(at)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    let mut row =
                        |why: Option<&str>, name: &str, tip: &str, does: fn(&mut Self, &str)| {
                            let button = ui.gated(why, egui::Button::new(name));
                            if button.on_hover_text(tip).clicked() {
                                run = Some(does);
                            }
                        };
                    row(can.group.as_deref(), "Group", GROUP_TIP, |app, _| {
                        app.material_group();
                    });
                    if n.kind == GROUP {
                        row(can.ungroup.as_deref(), "Ungroup", UNGROUP_TIP, |app, _| {
                            app.material_ungroup();
                        });
                        row(None, "Go In", "Show what's inside the group", |app, key| {
                            app.material_go_in(key);
                        });
                    }
                    let why = level.read_only.as_deref();
                    row(
                        why,
                        "Delete",
                        "Delete the selected nodes\noperandi.graph.delete",
                        |app, _| {
                            app.material_delete();
                        },
                    );
                    close = ui.button("Cancel").clicked();
                });
            });
        if let Some(run) = run {
            run(self, &key);
            return;
        }
        let menu = shown.response.rect;
        close |= ui.input(|i| {
            let outside = i.pointer.latest_pos().is_none_or(|p| !menu.contains(p));
            i.key_pressed(egui::Key::Escape) || (i.pointer.any_pressed() && outside)
        });
        if !close {
            self.graph_window.level.menu = Some((key, at));
        }
    }
}

#[cfg(test)]
#[path = "material_groups_tests.rs"]
pub(super) mod tests;
