//! Kit layers on the material board (#1412, NG-21b/c): a kit's **node
//! kinds** and the wires between kit layers.
//!
//! A kit material kind with an `output` port type is a node kind (an
//! Octane texture): its layers are Shader Tree items that don't shade on
//! their own. They are Folder layers carrying the kit's values, so they
//! never reach Cycles, the 3D view or the polygon's kit material
//! (`kit_materials::topmost`), and they don't stack: their board box has
//! no mixing node. Its output wires into the **ports** of other kit layers
//! in the same Material Group: the kit fields that declare a `port` of
//! the same kit type (NG-21b: a kit type connects only to itself).
//!
//! A wire is an ordinary node view wire (`GroupNodes::wires`) from the
//! node layer's box (`layer:<id>`, output `out`) into the kit field's
//! channel, named `kit:<key>` so it never meets a Material channel of the
//! same name. The field's own value is kept for when the wire goes. Only
//! the kit's renderer reads the wires, from the snapshot's `kit_layers`
//! (`links`); Cycles and the 3D view show the stand-in look. Saved from
//! native version 151.
//!
//! Without the kit the layers, their values and their wires load and save
//! unchanged; the wires can't be changed until the kit is back.
use crate::node_view::{GroupNodes, Target, layer_name, layer_of};
use crate::node_view_board::{NodeBox, Role, Socket, Value};
use crate::shader_tree::{NodeId, NodeKind, ShaderTree};
use serde_json::{Map, json};

/// The channel prefix of a kit field's port.
pub const KIT_CHANNEL: &str = "kit:";

/// The board channel of kit field `key`.
pub fn kit_channel(key: &str) -> String {
    format!("{KIT_CHANNEL}{key}")
}

/// The kit field a board channel names, if it is one.
pub fn kit_field(channel: &str) -> Option<&str> {
    channel.strip_prefix(KIT_CHANNEL)
}

impl ShaderTree {
    /// Whether layer `id` is a kit node layer (a Folder holding a kit's
    /// values), whether or not its kit is loaded.
    pub fn is_kit_node(&self, id: NodeId) -> bool {
        self.get(id)
            .is_some_and(|n| matches!(n.kind, NodeKind::Folder) && n.extras.kit.is_some())
    }

    /// The port type a kit node layer's output carries, when its kit is
    /// loaded.
    pub fn kit_output(&self, id: NodeId) -> Option<String> {
        if !self.is_kit_node(id) {
            return None;
        }
        self.kit_layer_kind(id).ok()?.output
    }

    /// The port type of kit field `key` on kit layer `id`, when its kit is
    /// loaded and the field takes wires.
    pub fn kit_port(&self, id: NodeId, key: &str) -> Option<String> {
        self.kit_layer_kind(id).ok()?.field(key)?.port.clone()
    }

    /// The type of the output a wire would leave from (NE-08): a free
    /// node's MaterialX type, or a kit node layer's port type.
    pub(crate) fn source_type(
        &self,
        group: NodeId,
        g: &GroupNodes,
        from: &str,
        output: &str,
    ) -> crate::Result<String> {
        if output != "out" {
            return Err(format!("{from} has no output {output}"));
        }
        if let Some(n) = g.node(from) {
            return Ok(n.ty.clone());
        }
        let Some((id, false)) = layer_of(from) else {
            return Err(format!("Only free nodes and kit nodes give wires ({from})"));
        };
        let node = self.get(id).ok_or("That layer no longer exists")?;
        if self.material_group_of(id) != Some(group) {
            return Err("Wires stay inside one material".into());
        }
        if !self.is_kit_node(id) {
            return Err(format!(
                "{}'s output stacks in the Shader Tree; only kit nodes' outputs take wires",
                node.name
            ));
        }
        self.kit_output(id).ok_or_else(|| {
            node.extras
                .kit
                .as_deref()
                .map_or_else(String::new, |d| d.needs_text())
        })
    }

    /// The port type kit field `key` of layer `id` takes wires of.
    pub(crate) fn kit_target_type(&self, id: NodeId, key: &str) -> crate::Result<String> {
        let kind = self.kit_layer_kind(id)?;
        let node = self.get(id).ok_or("That layer no longer exists")?;
        let field = kind
            .field(key)
            .ok_or_else(|| format!("{} has no value {key}", kind.label))?;
        field
            .port
            .clone()
            .ok_or_else(|| format!("{}'s {} takes no wires", node.name, field.label))
    }

    /// A kit layer's board rows: one per field with a port. Its value is
    /// set in Properties; the row takes the wire (#1412).
    pub(crate) fn kit_rows(&self, g: &GroupNodes, id: NodeId) -> Vec<Socket> {
        let Ok(kind) = self.kit_layer_kind(id) else {
            return Vec::new();
        };
        kind.fields
            .iter()
            .filter_map(|f| {
                let ty = f.port.clone()?;
                let to = Target::Layer {
                    layer: id,
                    channel: kit_channel(&f.key),
                };
                Some(Socket {
                    name: kit_channel(&f.key),
                    label: f.label.clone(),
                    ty,
                    value: Value::None,
                    driven: g.wire_into(&to).is_some(),
                    target: Some(to),
                })
            })
            .collect()
    }

    /// Kit nodes sorted into Folders inside Material Group `group` (#1412:
    /// many nodes stay tidy in sub-folders). They show on the board as
    /// the group's own kit nodes do; Material Groups inside keep theirs.
    pub(crate) fn nested_kit_boxes(&self, group: NodeId, g: &GroupNodes) -> Vec<NodeBox> {
        let folder = |n: &&crate::shader_tree::Node| {
            matches!(n.kind, NodeKind::Folder) && n.extras.kit.is_none()
        };
        let mut folders: Vec<NodeId> = self
            .children(Some(group))
            .filter(folder)
            .map(|n| n.id)
            .collect();
        let mut out = Vec::new();
        // Each layer has one parent, so every folder is visited once.
        while let Some(f) = folders.pop() {
            for node in self.children(Some(f)) {
                if self.is_kit_node(node.id) {
                    out.push(self.kit_node_box(g, node));
                } else if folder(&node) {
                    folders.push(node.id);
                }
            }
        }
        out
    }

    /// A kit node layer's box: its ports in, its kit type out (#1412).
    pub(crate) fn kit_node_box(&self, g: &GroupNodes, node: &crate::shader_tree::Node) -> NodeBox {
        let name = layer_name(node.id);
        let kind = self.effect_label(node);
        let title = if kind.is_empty() || kind == node.name {
            node.name.clone()
        } else {
            format!("{} ({kind})", node.name)
        };
        NodeBox {
            title,
            role: Role::Layer(node.id),
            inputs: self.kit_rows(g, node.id),
            outputs: vec!["out".into()],
            output_type: self.kit_output(node.id),
            locked: false,
            dimmed: !node.layer.enable,
            hidden: g.hidden.contains(&name),
            at: g.places.get(&name).copied(),
            name,
        }
    }

    /// Whether a wire into layer `id`'s `channel` stays when the tree
    /// changes: a kit field's port stays while the layer is a kit layer
    /// (its kit may be away: the wire is kept, UIC-244).
    pub(crate) fn keeps_kit_wire(&self, id: NodeId, channel: &str) -> bool {
        kit_field(channel).is_some() && self.get(id).is_some_and(|n| n.extras.kit.is_some())
    }

    /// Kit layer `id`'s wired ports for the snapshot: field key to the
    /// layer id that drives it.
    pub fn kit_links(&self, id: NodeId) -> Map<String, serde_json::Value> {
        let mut out = Map::new();
        let Some(group) = self.material_group_of(id) else {
            return out;
        };
        let Some(g) = self.group_nodes(group) else {
            return out;
        };
        for w in &g.wires {
            let Target::Layer { layer, channel } = &w.to else {
                continue;
            };
            let (Some(key), Some((from, false))) = (kit_field(channel), layer_of(&w.from)) else {
                continue;
            };
            if *layer == id {
                out.insert(key.into(), json!(from.to_string()));
            }
        }
        out
    }
}

/// Whether any Material Group holds a wire from a layer (native version
/// 151).
pub fn has_layer_wires(tree: &ShaderTree) -> bool {
    tree.node_views
        .values()
        .any(|g| g.wires.iter().any(|w| layer_of(&w.from).is_some()))
}

/// Whether a wire from `from` is one a node view may hold: a free node of
/// the group, or a layer's own box (a kit node's output).
pub(crate) fn valid_source(tree: &ShaderTree, g: &GroupNodes, from: &str) -> bool {
    g.node(from).is_some() || matches!(layer_of(from), Some((id, false)) if tree.get(id).is_some())
}

/// The box name of a wire's target, for loop checks.
pub fn target_box(to: &Target) -> String {
    match to {
        Target::Free { node, .. } => node.clone(),
        Target::Layer { layer, .. } => layer_name(*layer),
    }
}
