//! A Schematic panel remembers a material level that leaves the scene (an
//! undo of the import that made it, New Scene, opening a file) and goes
//! back to it when the same level returns (a redo, reopening the scene).
//! While it is gone the panel is at the top level, as before. The
//! preference Schematic: Open at Top Level (Defaults, UI page) turns the
//! remembering off (`pref.value ui.graph_open_at_top`): the panel then stays at the
//! top level, the behaviour before this file.
use crate::*;
use operandi_core::shader_tree::{NodeId, NodeKind, ShaderTree};

/// The level a panel showed when it went missing, and its name then, so a
/// different level that happens to get the same id (another scene) is not
/// mistaken for it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MissingLevel {
    Group {
        group: NodeId,
        name: Option<String>,
    },
    Graph {
        graph: u64,
        layer: Option<NodeId>,
        name: Option<String>,
    },
}

/// The name a level shows in its header: a Material Group's own name, a
/// node graph's material name. `None` when the level isn't in `tree`.
pub(crate) fn level_name(
    tree: &ShaderTree,
    group: Option<NodeId>,
    graph: Option<u64>,
) -> Option<String> {
    match (group, graph) {
        (Some(group), _) => tree
            .get(group)
            .filter(|n| matches!(n.kind, NodeKind::Group(_)))
            .map(|n| n.name.clone()),
        (None, Some(graph)) => tree.node_graphs.get(graph).map(|g| g.material.name.clone()),
        (None, None) => None,
    }
}

impl MissingLevel {
    /// Whether this level is back in `tree`: the same id, the same kind and
    /// (when it was known) the same name.
    fn is_back(&self, tree: &ShaderTree) -> bool {
        let (now, then) = match self {
            Self::Group { group, name } => (level_name(tree, Some(*group), None), name),
            Self::Graph { graph, name, .. } => (level_name(tree, None, Some(*graph)), name),
        };
        now.is_some() && (then.is_none() || now == *then)
    }
}

impl Operandi {
    /// The current panel's level left the scene: show the top level, and
    /// remember the level unless the preference says to stay at the top.
    pub(crate) fn schematic_level_gone(&mut self) {
        let w = &mut self.graph_window;
        let name = w.level_name.take();
        let missing = match (w.group, w.graph) {
            (Some(group), _) => Some(MissingLevel::Group { group, name }),
            (None, Some(graph)) => Some(MissingLevel::Graph {
                graph,
                layer: w.layer,
                name,
            }),
            (None, None) => None,
        };
        w.group = None;
        w.graph = None;
        w.missing = missing.filter(|_| !self.ui_preferences.graph_open_at_top);
    }

    /// Before the current panel draws its material level: go back to a
    /// remembered level that has returned, or forget it once the panel
    /// shows another level. Also notes the shown level's name.
    pub(crate) fn schematic_level_back(&mut self) {
        let tree = &self.editor.scene.shader_tree;
        let w = &mut self.graph_window;
        if w.group.is_some() || w.graph.is_some() {
            w.missing = None;
            w.level_name = level_name(tree, w.group, w.graph).or(w.level_name.take());
            return;
        }
        let Some(missing) = w.missing.clone().filter(|m| m.is_back(tree)) else {
            return;
        };
        w.missing = None;
        match missing {
            MissingLevel::Group { group, .. } => self.show_group_level(group),
            MissingLevel::Graph { graph, layer, .. } => {
                let tree = &self.editor.scene.shader_tree;
                let layer = layer.filter(|l| {
                    matches!(tree.get(*l).map(|n| &n.kind),
                        Some(NodeKind::NodeMaterial(m)) if m.graph == Some(graph))
                });
                self.show_graph_level(graph, layer);
            }
        }
        let w = &self.graph_window;
        let name = level_name(&self.editor.scene.shader_tree, w.group, w.graph);
        self.graph_window.level_name = name;
    }
}
