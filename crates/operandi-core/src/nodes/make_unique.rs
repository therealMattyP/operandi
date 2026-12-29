//! Make Unique: a Node Material layer that shares its graph with others
//! gets a copy of its own, so editing it leaves the others alone (NM-04).
use crate::shader_tree::{NodeId, NodeKind, ShaderTree, ShaderTreeEdit};
use crate::{Command, Result};
use serde_json::{Map, Value};

pub const NAME: &str = "operandi.nodeMaterial.makeUnique";

impl ShaderTree {
    /// The Node Material layers that use graph `graph`, in stored order.
    /// A Library item's layers count once, however many references it has.
    pub fn node_graph_users(&self, graph: u64) -> Vec<NodeId> {
        self.nodes
            .iter()
            .filter(|n| matches!(&n.kind, NodeKind::NodeMaterial(m) if m.graph == Some(graph)))
            .map(|n| n.id)
            .collect()
    }

    /// The other layers an edit to `layer`'s graph would change. (Node
    /// Material layers can't be instanced, so none of them follow `layer`.)
    pub fn node_graph_sharers(&self, layer: NodeId) -> Vec<NodeId> {
        let Some(graph) = self.node_material_graph(layer) else {
            return Vec::new();
        };
        self.node_graph_users(graph.id)
            .into_iter()
            .filter(|&id| id != layer)
            .collect()
    }

    /// Gives `layer` its own copy of the graph it shares, keeping the
    /// layer's own values. Returns the copy's id.
    pub(crate) fn make_node_graph_unique(&mut self, layer: NodeId) -> Result<u64> {
        let node = self.get(layer).ok_or("Missing shader tree layer")?;
        if !matches!(node.kind, NodeKind::NodeMaterial(_)) {
            return Err(format!("{} isn't a Node Material layer", node.name));
        }
        let mut copy = self
            .node_material_graph(layer)
            .ok_or_else(|| format!("{} has no graph yet", node.name))?
            .clone();
        if self.node_graph_sharers(layer).is_empty() {
            return Err(format!("{} already has a graph of its own", node.name));
        }
        copy.id = self.node_graphs.next_id();
        copy.material.name = self.free_graph_name(&copy.material.name);
        let id = copy.id;
        self.node_graphs.graphs.push(copy);
        let i = self.index(layer).ok_or("Missing shader tree layer")?;
        if let NodeKind::NodeMaterial(m) = &mut self.nodes[i].kind {
            m.graph = Some(id);
        }
        Ok(id)
    }

    /// Refuses an edit that changed the graph a locked Library item draws
    /// with: other layers may share it, and the item must keep its look.
    pub(crate) fn check_locked_graphs(&self, before: &ShaderTree) -> Result<()> {
        // Most scenes lock nothing, and comparing the graphs costs their
        // whole text.
        for root in before.library().filter(|r| r.extras.locked) {
            if self.get(root.id).is_none() {
                continue;
            }
            for n in before.branch(root.id) {
                let NodeKind::NodeMaterial(m) = &n.kind else {
                    continue;
                };
                let Some(id) = m.graph else { continue };
                if self.node_graphs.get(id) != before.node_graphs.get(id) {
                    return Err(format!(
                        "{} is locked and uses this graph: use Make Unique on the layer you're editing, or Unlock Preset",
                        root.name
                    ));
                }
            }
        }
        Ok(())
    }
}

/// The command `name` builds, `None` when it isn't Make Unique.
pub(crate) fn script_command(name: &str, a: &Map<String, Value>) -> Result<Option<Command>> {
    if name != NAME {
        return Ok(None);
    }
    let layer = crate::command_exec::opt_u64(a, "layer")?
        .ok_or("layer is required (a Node Material layer's id)")?;
    Ok(Some(Command::ShaderTree(
        ShaderTreeEdit::MakeNodeGraphUnique(layer),
    )))
}

#[cfg(test)]
#[path = "make_unique_tests.rs"]
mod tests;
