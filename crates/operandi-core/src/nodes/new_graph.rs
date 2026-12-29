//! The graph a new Node Material layer starts with: one OpenPBR surface
//! node wired to the material output, kept as MaterialX text like any
//! other graph layer (docs/MATERIALX_GRAPHS.md).
use crate::materialx::export::mx_name;
use crate::node_graph::{GraphMaterial, MaterialXGraph, StoredGraph};
use crate::shader_tree::{NodeId, NodeKind, ShaderTree};
use std::path::Path;

/// The surface node's name in a new graph.
const SURFACE: &str = "surface";

/// A new graph's MaterialX text for the material `material` (a MaterialX
/// name). The two written values are OpenPBR's own defaults, so the node
/// shows them; every input left out has its default too. `xpos`/`ypos` are
/// hundredths of a canvas pixel, as the material board exports them.
fn starting_text(material: &str) -> String {
    format!(
        r#"<?xml version="1.0"?>
<materialx version="1.39" colorspace="lin_rec709">
  <open_pbr_surface name="{SURFACE}" type="surfaceshader" xpos="0" ypos="0">
    <input name="base_color" type="color3" value="0.8, 0.8, 0.8" colorspace="lin_rec709" />
    <input name="specular_roughness" type="float" value="0.3" />
  </open_pbr_surface>
  <surfacematerial name="{material}" type="material" xpos="3" ypos="0">
    <input name="surfaceshader" type="surfaceshader" nodename="{SURFACE}" />
  </surfacematerial>
</materialx>
"#
    )
}

impl StoredGraph {
    /// A new graph called `name`: a surface wired to the output.
    fn starting(id: u64, name: &str) -> Self {
        let material = mx_name(name);
        let text = starting_text(&material);
        Self {
            id,
            material: GraphMaterial {
                name: name.to_owned(),
                output: "Material Output".into(),
                nodes: Vec::new(),
                links: Vec::new(),
                exposed: Vec::new(),
                groups_used: Vec::new(),
                extra: Default::default(),
            },
            groups: Vec::new(),
            source: Default::default(),
            licence: Default::default(),
            materialx: Some(MaterialXGraph::new(&material, Path::new(""), text)),
        }
    }

    /// Whether this is still the graph a new layer starts with.
    fn is_untouched_start(&self) -> bool {
        self.materialx
            .as_ref()
            .is_some_and(|m| m.text == starting_text(&m.material))
    }
}

impl ShaderTree {
    /// Gives Node Material layer `layer` its own new graph, named after the
    /// layer. Any other layer is left alone.
    pub(crate) fn start_node_graph(&mut self, layer: NodeId) {
        let Some(name) = self
            .get(layer)
            .filter(|n| matches!(&n.kind, NodeKind::NodeMaterial(m) if m.graph.is_none()))
            .map(|n| n.name.clone())
        else {
            return;
        };
        let name = self.free_graph_name(&name);
        let id = self.node_graphs.next_id();
        self.node_graphs
            .graphs
            .push(StoredGraph::starting(id, &name));
        if let Some(NodeKind::NodeMaterial(m)) = self
            .nodes
            .iter_mut()
            .find(|n| n.id == layer)
            .map(|n| &mut n.kind)
        {
            m.graph = Some(id);
        }
    }

    /// `base`, numbered if a graph in the scene already has that name: two
    /// graphs with one name can't be told apart in the Graph menu.
    pub(crate) fn free_graph_name(&self, base: &str) -> String {
        crate::user_defaults::free_name(base, |name| {
            self.node_graphs
                .graphs
                .iter()
                .any(|g| g.material.name == name)
        })
    }

    /// Drops the starting graphs that lost their last layer since `before`
    /// without ever being edited, so adding a layer and deleting it (or
    /// picking another graph for it) leaves nothing behind. Edited and
    /// imported graphs stay in the Nodes section.
    pub(crate) fn drop_unused_starting_graphs(&mut self, before: &ShaderTree) {
        let used = |tree: &ShaderTree, id: u64| {
            tree.nodes
                .iter()
                .any(|n| matches!(&n.kind, NodeKind::NodeMaterial(m) if m.graph == Some(id)))
        };
        let gone: Vec<u64> = self
            .node_graphs
            .graphs
            .iter()
            .filter(|g| g.is_untouched_start() && used(before, g.id) && !used(self, g.id))
            .map(|g| g.id)
            .collect();
        self.node_graphs.graphs.retain(|g| !gone.contains(&g.id));
    }
}

#[cfg(test)]
#[path = "new_graph_tests.rs"]
mod tests;
