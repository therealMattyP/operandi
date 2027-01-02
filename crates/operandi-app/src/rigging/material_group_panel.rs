//! A group's name and ports in the side panel of a Node Material's graph
//! (NG-217, NG-311g, #1399): for the selected group card, and inside a
//! group while no node is selected. The rows are the rig's
//! (`schematic_group_props.rs`): a name is a button that turns into a
//! field, ▲ ▼ reorder and ✕ removes a port with its wires.
use super::material_wires::node;
use crate::Operandi;
use crate::controls::unavailable::Gate;
use crate::nodes::material_level::{Naming, address};
use eframe::egui::{self, Ui};
use operandi_core::material_graph::OUTPUT_KEY;
use operandi_core::materialx::source::NodeAt;
use operandi_core::nodes::graph_layer_edit::GraphEdit;
use operandi_core::nodes::graph_model::Direction;
use operandi_core::nodes::mtlx_graph::{self, GROUP, GraphLevel, INPUT_KEY, Step};

/// A name field's width, in points.
const NAME_W: f32 = 110.;

/// A group whose name and ports show.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct GroupView {
    pub(super) name: String,
    pub(super) inputs: Vec<String>,
    pub(super) outputs: Vec<String>,
    /// The level shown is the group's inside.
    inside: bool,
}

/// What the user did to the group.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum GroupAsk {
    Rename(String),
    Port { port: String, to: String },
    Move { port: String, index: usize },
    Remove { output: bool, port: String },
}

/// The group the panel is about: the one node selected, or the level
/// itself when nothing is.
pub(super) fn group_view(
    level: &GraphLevel,
    inside: &[(Step, String)],
    selected: Option<&str>,
) -> Option<GroupView> {
    let names = |key: &str, d: Direction| -> Vec<String> {
        let ports = node(level, key).into_iter().flat_map(|n| &n.ports);
        let own = ports.filter(|p| p.direction == d && !p.name.contains('.'));
        own.map(|p| p.name.clone()).collect()
    };
    match selected {
        Some(key) => {
            let n = node(level, key).filter(|n| n.kind == GROUP)?;
            Some(GroupView {
                name: n.label.clone(),
                inputs: names(key, Direction::Input),
                outputs: names(key, Direction::Output),
                inside: false,
            })
        }
        None => match inside.last()? {
            // Seen from inside, the group's inputs give values.
            (Step::NodeGraph(_), _) => Some(GroupView {
                name: level.name.clone(),
                inputs: names(INPUT_KEY, Direction::Output),
                outputs: names(OUTPUT_KEY, Direction::Input),
                inside: true,
            }),
            (Step::Group(_), _) => None,
        },
    }
}

/// A name: a button; clicked, a field that Enter or a click elsewhere
/// keeps and Esc drops. `own` is the group, the port (`None` for the group
/// itself) and the name now. The new name, once it is kept.
fn name_field(
    ui: &mut Ui,
    naming: &mut Option<Naming>,
    own: (&str, Option<String>, &str),
) -> Option<String> {
    let (group, port, name) = own;
    let typing = naming.as_mut().filter(|t| t.port == port && t.was == name);
    let Some(t) = typing else {
        if ui.button(name).on_hover_text("Rename").clicked() {
            *naming = Some(Naming {
                group: group.to_owned(),
                port,
                was: name.to_owned(),
                text: name.to_owned(),
                opening: true,
            });
        }
        return None;
    };
    let field = ui.add(crate::controls::field_edit::singleline(&mut t.text).desired_width(NAME_W));
    crate::controls::numeric_tab::register(ui, &field, Some(&t.text));
    if std::mem::take(&mut t.opening) {
        field.request_focus();
        return None;
    }
    if !field.lost_focus() {
        return None;
    }
    let to = t.text.trim().to_owned();
    *naming = None;
    let kept = crate::controls::numeric_tab::accepted(&field);
    (kept && !to.is_empty() && to != name).then_some(to)
}

/// The ports of one side, each with its name, ▲ ▼ and ✕.
fn port_rows(
    ui: &mut Ui,
    naming: &mut Option<Naming>,
    (group, output, ports): (&str, bool, &[String]),
    asks: &mut Vec<GroupAsk>,
) {
    ui.add_space(6.);
    ui.strong(if output { "Outputs" } else { "Inputs" });
    if ports.is_empty() {
        ui.weak("None");
    }
    for (k, name) in ports.iter().enumerate() {
        ui.push_id((output, name), |ui| {
            ui.horizontal(|ui| {
                let port = || name.clone();
                if let Some(to) = name_field(ui, naming, (group, Some(port()), name)) {
                    asks.push(GroupAsk::Port { port: port(), to });
                }
                let first = (k == 0).then_some("Already first");
                if ui.gated(first, egui::Button::new("▲")).clicked() {
                    asks.push(GroupAsk::Move {
                        port: port(),
                        index: k - 1,
                    });
                }
                let last = (k + 1 == ports.len()).then_some("Already last");
                if ui.gated(last, egui::Button::new("▼")).clicked() {
                    asks.push(GroupAsk::Move {
                        port: port(),
                        index: k + 1,
                    });
                }
                let remove = ui.button("✕");
                let tip = "Remove the port and its wires\noperandi.graph.groupPortRemove";
                if remove.on_hover_text(tip).clicked() {
                    asks.push(GroupAsk::Remove {
                        output,
                        port: port(),
                    });
                }
            });
        });
    }
}

/// The group's name, as its heading.
pub(super) fn heading(
    ui: &mut Ui,
    g: &GroupView,
    naming: &mut Option<Naming>,
    read_only: bool,
    asks: &mut Vec<GroupAsk>,
) {
    // A name left half typed on another group is dropped.
    naming.take_if(|t| t.group != g.name);
    ui.weak("Group");
    if read_only {
        ui.strong(&g.name);
    } else if let Some(to) = name_field(ui, naming, (&g.name, None, &g.name)) {
        asks.push(GroupAsk::Rename(to));
    }
}

/// The group's ports. A graph that can't be edited has names only.
pub(super) fn ports(
    ui: &mut Ui,
    g: &GroupView,
    naming: &mut Option<Naming>,
    read_only: bool,
    asks: &mut Vec<GroupAsk>,
) {
    for (output, list) in [(false, &g.inputs), (true, &g.outputs)] {
        if !read_only {
            port_rows(ui, naming, (&g.name, output, list), asks);
            continue;
        }
        ui.add_space(6.);
        ui.strong(if output { "Outputs" } else { "Inputs" });
        for name in list {
            ui.label(name);
        }
    }
}

impl Operandi {
    /// Runs what the user asked of group `g`, one undo step each.
    pub(super) fn material_group_asks(&mut self, g: &GroupView, asks: Vec<GroupAsk>) {
        let group = NodeAt::top(&g.name);
        for ask in asks {
            match ask {
                GroupAsk::Rename(name) => self.material_rename_group(g, name),
                GroupAsk::Port { port, to } => {
                    let label = format!("Rename Group Port {port} > {to}");
                    let edit = GraphEdit::SetPort {
                        group: group.clone(),
                        port,
                        name: Some(to),
                        index: None,
                    };
                    self.material_steps(&label, vec![edit]);
                }
                GroupAsk::Move { port, index } => {
                    let edit = GraphEdit::SetPort {
                        group: group.clone(),
                        port,
                        name: None,
                        index: Some(index),
                    };
                    self.material_steps("Move Group Port", vec![edit]);
                }
                GroupAsk::Remove { output, port } => self.material_remove_port(g, output, port),
            }
        }
    }

    fn material_rename_group(&mut self, g: &GroupView, name: String) {
        let edit = GraphEdit::RenameGroup {
            group: NodeAt::top(&g.name),
            name: name.clone(),
        };
        if self.material_steps(&format!("Rename Group {} > {name}", g.name), vec![edit])
            && !g.inside
        {
            // Still selected, by its new name.
            let shell = &mut self.graph_window.level.shell;
            shell.select_only(Some(format!("{GROUP}:{name}")), None);
        }
    }

    /// Takes a port off with its wires, and says how many went (NG-217).
    fn material_remove_port(&mut self, g: &GroupView, output: bool, port: String) {
        let wires = self.material_port_wires(g, output, &port);
        let edit = GraphEdit::RemovePort {
            group: NodeAt::top(&g.name),
            port: port.clone(),
        };
        if self.material_steps(&format!("Remove Group Port {port}"), vec![edit]) {
            self.status = match wires {
                0 => format!("Removed {port}"),
                1 => format!("Removed {port} and 1 wire"),
                n => format!("Removed {port} and {n} wires"),
            };
        }
    }

    /// How many wires port `port` of `g` has, outside and inside.
    pub(super) fn material_port_wires(&self, g: &GroupView, output: bool, port: &str) -> usize {
        let Some(id) = self.graph_window.graph else {
            return 0;
        };
        let tree = &self.editor.scene.shader_tree;
        let top = address(id, &[]);
        let card = format!("{GROUP}:{}", g.name);
        let graph = tree.node_graphs.get(id);
        let step = graph.and_then(|x| crate::nodes::material_level::step_into(x, &top, &card));
        let mut within = top.clone();
        within.path.extend(step);
        let end = if output { OUTPUT_KEY } else { INPUT_KEY };
        // From inside, an output takes a wire and an input gives them.
        let count = |at, key: &str, takes: bool| {
            let level = mtlx_graph::build(tree, at);
            let wires = level.map(|l| l.graph.wires).unwrap_or_default();
            let ends = wires.iter().map(|w| if takes { &w.to } else { &w.from });
            ends.filter(|p| p.node.to_string() == key && p.port == port)
                .count()
        };
        count(&top, &card, !output) + count(&within, end, output)
    }
}

#[cfg(test)]
#[path = "material_group_panel_tests.rs"]
mod tests;
