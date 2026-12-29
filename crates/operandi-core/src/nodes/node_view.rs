//! Node editing for materials (A3, NE-01..NE-19; docs/NODE_EDITING_PLAN.md).
//!
//! A Material Group's node view shows the boxes the Shader Tree makes (its
//! layers, a mixing node per stacking layer, the Material Output) and the
//! group's **free nodes**: standard MaterialX nodes added in the node view
//! (NE-02). Only the free nodes, their wires, and where every box sits are
//! stored ([`GroupNodes`], one per Material Group in
//! `ShaderTree::node_views`, native version 56). Layer boxes are made from
//! the layers each time, so the tree stays the one source of truth
//! (UIC-244).
//!
//! A wire from a free node's output into a material layer's channel drives
//! that channel (NE-03): the layer's own value is kept but stops applying
//! until the wire goes (`shader_eval`). Every change is a
//! [`NodeEdit`] run through `ShaderTreeEdit::Nodes`, one undo step each
//! (NE-15, UIC-224..227).
use crate::nodes::material_parts as parts;
use crate::shader_eval::Ch;
use crate::shader_tree::{NodeId, NodeKind, ShaderTree};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Free nodes a Material Group may hold (a sanity budget).
pub const MAX_FREE_NODES: usize = 512;

/// The view name of the Material Output box.
pub const OUTPUT: &str = "output";

/// The view name of layer `id`'s own box.
pub fn layer_name(id: NodeId) -> String {
    format!("layer:{id}")
}
/// The view name of layer `id`'s mixing node.
pub fn mix_name(id: NodeId) -> String {
    format!("mix:{id}")
}
/// The layer a view name belongs to, and whether it is the mixing node.
pub fn layer_of(name: &str) -> Option<(NodeId, bool)> {
    if let Some(id) = name.strip_prefix("layer:") {
        return id.parse().ok().map(|id| (id, false));
    }
    name.strip_prefix("mix:")
        .and_then(|id| id.parse().ok())
        .map(|id| (id, true))
}

/// One Material Group's node view: what isn't a layer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupNodes {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub free: Vec<FreeNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wires: Vec<Wire>,
    /// Where each box sits (view name to canvas point, NE-09). Boxes
    /// without a place are laid out by depth.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub places: BTreeMap<String, [f64; 2]>,
    /// Boxes hidden in the view only (NE-07).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden: BTreeSet<String>,
    /// Boxes taken off the board's page (NG-201, #1398): not drawn, their
    /// wires kept and shown as stubs; Add to Page brings them back. Native
    /// version 150.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub removed: BTreeSet<String>,
    /// Ports shown split into their parts (`true`) or whole (`false`),
    /// by `<box>.<port>` (NG-28, plan 3.3): layout only, never a result.
    /// A port not listed is split while a part of it is wired (NG-29c).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub display: BTreeMap<String, bool>,
}
impl GroupNodes {
    pub fn is_empty(&self) -> bool {
        self.free.is_empty()
            && self.wires.is_empty()
            && self.places.is_empty()
            && self.hidden.is_empty()
            && self.removed.is_empty()
            && self.display.is_empty()
    }
    /// The wires into parts of `to` (`to` whole), in part order as wired.
    pub fn part_wires(&self, to: &Target) -> Vec<&Wire> {
        self.wires
            .iter()
            .filter(|w| {
                let (base, part) = split_target(&w.to);
                part.is_some() && base == *to
            })
            .collect()
    }
    /// Each wired part of whole target `to` and what drives it
    /// (`Noise`, `Noise out.g`), in part order: the badge on a port shown
    /// whole (NG-122).
    pub fn part_drivers(&self, to: &Target, ty: &str) -> Vec<(String, String)> {
        let wires = self.part_wires(to);
        parts::parts(ty)
            .unwrap_or_default()
            .iter()
            .filter_map(|p| {
                let w = wires
                    .iter()
                    .find(|w| split_target(&w.to).1.as_deref() == Some(*p))?;
                let from = match parts::split(&w.output) {
                    (o, Some(part)) => format!("{} {o}.{part}", w.from),
                    _ => w.from.clone(),
                };
                Some(((*p).to_string(), from))
            })
            .collect()
    }
    /// Whether port `<box>.<port>` shows split into its parts (NG-28,
    /// NG-29c).
    pub fn is_split(&self, key: &str) -> bool {
        self.display.get(key).copied().unwrap_or_else(|| {
            self.wires.iter().any(|w| {
                let (base, part) = split_target(&w.to);
                (part.is_some() && port_key(&base) == key)
                    || matches!(parts::split(&w.output), (o, Some(_)) if format!("{}.{o}", w.from) == key)
            })
        })
    }
    pub fn node(&self, name: &str) -> Option<&FreeNode> {
        self.free.iter().find(|n| n.name == name)
    }
    /// The wire into `to`, if any (an input takes one).
    pub fn wire_into(&self, to: &Target) -> Option<&Wire> {
        self.wires.iter().find(|w| &w.to == to)
    }
    /// Whether free node `name` feeds anything (NE-14 draws it dimmed
    /// when not).
    pub fn feeds(&self, name: &str) -> bool {
        self.wires.iter().any(|w| w.from == name)
    }
}

/// A standard MaterialX node added in the node view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FreeNode {
    /// Unique in its group; a MaterialX name (letters, digits, `_`).
    pub name: String,
    /// The MaterialX category (`noise3d`) and output type (`color3`).
    pub category: String,
    pub ty: String,
    /// Its set input values, as MaterialX writes them ("0.5, 0.5, 0.5").
    /// A wired input keeps its value (NE-03).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<FreeInput>,
}
impl FreeNode {
    pub fn input(&self, name: &str) -> Option<&FreeInput> {
        self.inputs.iter().find(|i| i.name == name)
    }
    /// The catalog entry it was made from, for its label.
    pub fn kind(&self) -> Option<&'static Kind> {
        CATALOG
            .iter()
            .find(|k| k.category == self.category && k.ty == self.ty)
    }
    /// Every input its definition declares, with types (wired or not).
    pub fn declared(&self) -> Vec<(String, String)> {
        let def = self
            .kind()
            .map(|k| k.nodedef.to_string())
            .or_else(|| crate::nodes::material_values::nodedef(&self.category, &self.ty))
            .and_then(|d| crate::materialx::stdlib::standard_def(&d));
        match def {
            Some(d) => d
                .inputs
                .iter()
                .map(|p| (p.name.clone(), p.ty.clone()))
                .collect(),
            None => self
                .inputs
                .iter()
                .map(|i| (i.name.clone(), i.ty.clone()))
                .collect(),
        }
    }
    pub fn input_type(&self, name: &str) -> Option<String> {
        self.declared()
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, t)| t)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FreeInput {
    pub name: String,
    pub ty: String,
    pub value: String,
}

/// A wire from a free node's output.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wire {
    pub from: String,
    #[serde(default = "out")]
    pub output: String,
    pub to: Target,
}
fn out() -> String {
    "out".into()
}

/// What a wire drives: a free node's input, or a material layer's
/// channel (by its [`CHANNELS`] key).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    Free { node: String, input: String },
    Layer { layer: NodeId, channel: String },
}

/// The input or channel a target names, with its part (`in1.r`).
pub fn target_port(t: &Target) -> &str {
    match t {
        Target::Free { input, .. } => input,
        Target::Layer { channel, .. } => channel,
    }
}

/// A target without its part, and the part (NG-29, plan 3.3).
pub fn split_target(t: &Target) -> (Target, Option<String>) {
    let (port, part) = parts::split(target_port(t));
    let base = match t {
        Target::Free { node, .. } => Target::Free {
            node: node.clone(),
            input: port.into(),
        },
        Target::Layer { layer, .. } => Target::Layer {
            layer: *layer,
            channel: port.into(),
        },
    };
    (base, part.map(str::to_string))
}

/// A whole target's port as the board keys it: `<box>.<port>`.
pub fn port_key(t: &Target) -> String {
    match t {
        Target::Free { node, input } => format!("{node}.{input}"),
        Target::Layer { layer, channel } => format!("layer:{layer}.{channel}"),
    }
}

/// The material channels a wire can drive, with their keys (saved) and
/// labels (Properties' names). Provisional set (NE-Q01): the colour and
/// amount channels of a Material layer.
pub const CHANNELS: [(Ch, &str, &str); 24] = [
    (Ch::DiffuseColor, "diffuse_color", "Diffuse Color"),
    (Ch::DiffuseAmount, "diffuse_amount", "Diffuse Amount"),
    (
        Ch::DiffuseRoughness,
        "diffuse_roughness",
        "Diffuse Roughness",
    ),
    (Ch::SpecularColor, "specular_color", "Specular Color"),
    (Ch::SpecularAmount, "specular_amount", "Specular Amount"),
    (Ch::Roughness, "roughness", "Roughness"),
    (Ch::Anisotropy, "anisotropy", "Anisotropy"),
    (Ch::Metallic, "metallic", "Metallic"),
    (Ch::ReflectionColor, "reflection_color", "Reflection Color"),
    (
        Ch::ReflectionAmount,
        "reflection_amount",
        "Reflection Amount",
    ),
    (Ch::ClearcoatAmount, "clearcoat_amount", "Clearcoat Amount"),
    (
        Ch::ClearcoatRoughness,
        "clearcoat_roughness",
        "Clearcoat Roughness",
    ),
    (Ch::Sheen, "sheen", "Sheen"),
    (Ch::SheenTint, "sheen_tint", "Sheen Tint"),
    (Ch::SpecularTint, "specular_tint", "Specular Tint"),
    (Ch::Flatness, "flatness", "Flatness"),
    (
        Ch::TransparentColor,
        "transparent_color",
        "Transparent Color",
    ),
    (
        Ch::TransparentAmount,
        "transparent_amount",
        "Transparent Amount",
    ),
    (
        Ch::RefractionRoughness,
        "refraction_roughness",
        "Refraction Roughness",
    ),
    (Ch::SubsurfaceColor, "subsurface_color", "Subsurface Color"),
    (
        Ch::SubsurfaceAmount,
        "subsurface_amount",
        "Subsurface Amount",
    ),
    (Ch::LuminousColor, "luminous_color", "Luminous Color"),
    (
        Ch::LuminousIntensity,
        "luminous_intensity",
        "Luminous Intensity",
    ),
    (Ch::Dissolve, "dissolve", "Dissolve"),
];

/// A channel key's channel.
pub fn channel(key: &str) -> Option<Ch> {
    CHANNELS
        .iter()
        .find(|(_, k, _)| *k == key)
        .map(|(c, _, _)| *c)
}
/// A channel's key and label, if a wire can drive it.
pub fn channel_key(ch: Ch) -> Option<(&'static str, &'static str)> {
    CHANNELS
        .iter()
        .find(|(c, _, _)| *c == ch)
        .map(|(_, k, l)| (*k, *l))
}
/// A drivable channel's MaterialX type.
pub fn channel_type(ch: Ch) -> &'static str {
    if ch.is_color() { "color3" } else { "float" }
}

/// A node the Add menu offers (NE-02): a standard MaterialX nodedef the
/// renderer and the viewport both handle.
#[derive(Debug)]
pub struct Kind {
    pub label: &'static str,
    pub menu: &'static str,
    pub category: &'static str,
    pub ty: &'static str,
    pub nodedef: &'static str,
}
macro_rules! kind {
    ($label:expr, $menu:expr, $cat:expr, $ty:expr, $def:expr) => {
        Kind {
            label: $label,
            menu: $menu,
            category: $cat,
            ty: $ty,
            nodedef: $def,
        }
    };
}
/// The Add menu, in menu order (never sorted: it is what the user sees).
pub const CATALOG: &[Kind] = &[
    kind!("Noise", "Texture", "noise3d", "color3", "ND_noise3d_color3"),
    kind!(
        "Noise (Float)",
        "Texture",
        "noise3d",
        "float",
        "ND_noise3d_float"
    ),
    kind!(
        "Fractal Noise",
        "Texture",
        "fractal3d",
        "color3",
        "ND_fractal3d_color3"
    ),
    kind!(
        "Fractal Noise (Float)",
        "Texture",
        "fractal3d",
        "float",
        "ND_fractal3d_float"
    ),
    kind!(
        "Cell Noise",
        "Texture",
        "cellnoise3d",
        "float",
        "ND_cellnoise3d_float"
    ),
    kind!(
        "Checkerboard",
        "Texture",
        "checkerboard",
        "color3",
        "ND_checkerboard_color3"
    ),
    kind!(
        "Constant Color",
        "Input",
        "constant",
        "color3",
        "ND_constant_color3"
    ),
    kind!(
        "Constant",
        "Input",
        "constant",
        "float",
        "ND_constant_float"
    ),
    kind!(
        "Position",
        "Input",
        "position",
        "vector3",
        "ND_position_vector3"
    ),
    kind!(
        "Texture Coordinates",
        "Input",
        "texcoord",
        "vector2",
        "ND_texcoord_vector2"
    ),
    kind!("Add", "Color", "add", "color3", "ND_add_color3"),
    kind!(
        "Subtract",
        "Color",
        "subtract",
        "color3",
        "ND_subtract_color3"
    ),
    kind!(
        "Multiply",
        "Color",
        "multiply",
        "color3",
        "ND_multiply_color3"
    ),
    kind!("Mix", "Color", "mix", "color3", "ND_mix_color3"),
    // NG-271: the shared value nodes, saved as MaterialX float nodes (a
    // Math node starts as add; its Operation picks the node).
    kind!("Math", "Value", "add", "float", "ND_add_float"),
    kind!("Clamp", "Value", "clamp", "float", "ND_clamp_float"),
    kind!("Linear Blend", "Value", "mix", "float", "ND_mix_float"),
    kind!("Switch", "Value", "switch", "float", "ND_switch_float"),
    kind!("Invert", "Value", "invert", "float", "ND_invert_float"),
    kind!("Remap", "Adjust", "remap", "float", "ND_remap_float"),
    kind!(
        "Smooth Step",
        "Adjust",
        "smoothstep",
        "float",
        "ND_smoothstep_float"
    ),
    kind!(
        "Luminance",
        "Adjust",
        "luminance",
        "color3",
        "ND_luminance_color3"
    ),
];

/// The catalog entry by its MaterialX category and output type.
pub fn kind(category: &str, ty: &str) -> Option<&'static Kind> {
    CATALOG
        .iter()
        .find(|k| k.category == category && k.ty == ty)
}

/// Whether an output of type `from` may drive an input of type `to`
/// (NE-08): the same type, a float into any number, or colour and
/// vector of three into each other. Provisional (NE-Q02).
pub fn compatible(from: &str, to: &str) -> bool {
    let numeric = |t: &str| {
        matches!(
            t,
            "float" | "color3" | "color4" | "vector2" | "vector3" | "vector4"
        )
    };
    from == to
        || (from == "float" && numeric(to))
        || matches!((from, to), ("color3", "vector3") | ("vector3", "color3"))
}

/// One node-view change (NE-15: each is one undo step).
#[derive(Clone, Debug, PartialEq)]
pub enum NodeEdit {
    /// A free node from the Add menu at a canvas point (NE-02).
    Add {
        category: String,
        ty: String,
        at: [f64; 2],
    },
    /// Delete boxes by view name (NE-06): a free node goes with its wires;
    /// a layer's own box deletes the layer; a mixing node is refused.
    Delete(Vec<String>),
    /// Wire `from`'s `output` into `to` (NE-03), replacing a wire there.
    Connect {
        from: String,
        output: String,
        to: Target,
    },
    /// Remove the wire into `to`: its own value applies again.
    Disconnect(Target),
    /// Remove the wires into several inputs in one step (a cut line,
    /// NG-184a).
    Cut(Vec<Target>),
    /// A free node's input value (MaterialX text). `continuing` folds a
    /// drag into one step.
    SetValue {
        node: String,
        input: String,
        value: String,
        continuing: bool,
    },
    /// Where boxes sit (NE-16). `continuing` folds a drag into one step.
    Move {
        places: Vec<(String, [f64; 2])>,
        continuing: bool,
    },
    /// NE-07: hide boxes in the view, show some, or show all.
    Hide(Vec<String>),
    Show(Vec<String>),
    ShowAll,
    /// NG-201: take boxes off the page (their wires stay), or put them back.
    RemoveFromPage(Vec<String>),
    AddToPage(Vec<String>),
    /// NG-271: a Math node's Operation (`subtract`), which picks the
    /// MaterialX node it is saved as; values and wires stay.
    SetOperation {
        node: String,
        op: String,
    },
    /// Show port `<box>.<port>` split into its parts or whole (NG-28,
    /// plan 3.3): layout only, its wires stay.
    SetSplit {
        port: String,
        split: bool,
    },
}

/// What [`ShaderTree::edit_nodes`] did, for the undo name and folding.
pub struct Applied {
    pub label: String,
    /// The layers a Delete removes (the caller deletes them as Delete
    /// Shader Layers does, locators and instances included).
    pub remove_layers: Vec<NodeId>,
    pub continuing: bool,
}

impl ShaderTree {
    /// The node view of Material Group `group`, if it has one.
    /// The Operation of free node `node` of Material Group `group` when it
    /// is a Math node (NG-271), for the panel's menu.
    pub fn free_math_op(
        &self,
        group: NodeId,
        node: &str,
    ) -> Option<&'static crate::nodes::value_nodes::MathOp> {
        let n = self.group_nodes(group)?.node(node)?;
        (n.ty == crate::nodes::material_values::TYPE)
            .then(|| crate::nodes::material_values::math_op(&n.category))
            .flatten()
    }
    pub fn group_nodes(&self, group: NodeId) -> Option<&GroupNodes> {
        self.node_views.get(&group)
    }

    /// How many free nodes Material Group `group` holds (NE-11's row).
    pub fn free_node_count(&self, group: NodeId) -> usize {
        self.group_nodes(group).map_or(0, |g| g.free.len())
    }

    /// The Material Group a layer sits in (the nearest one above it).
    pub fn material_group_of(&self, layer: NodeId) -> Option<NodeId> {
        let mut at = self.get(layer)?.parent;
        for _ in 0..=self.nodes.len() {
            let node = self.get(at?)?;
            if matches!(node.kind, NodeKind::Group(_)) {
                return Some(node.id);
            }
            at = node.parent;
        }
        None
    }

    /// The wire driving layer `layer`'s channel `ch`, if any (NE-03/04).
    pub fn channel_driver(&self, layer: NodeId, ch: Ch) -> Option<(NodeId, &Wire)> {
        let (key, _) = channel_key(ch)?;
        self.setting_driver(layer, key)
    }

    /// The wire driving layer `layer`'s input `key` (a material channel
    /// key or a texture setting key, node_view_settings.rs), if any.
    pub fn setting_driver(&self, layer: NodeId, key: &str) -> Option<(NodeId, &Wire)> {
        let group = self.material_group_of(layer)?;
        let to = Target::Layer {
            layer,
            channel: key.into(),
        };
        self.group_nodes(group)?.wire_into(&to).map(|w| (group, w))
    }

    /// A box's label in undo names: a free node's name, a layer's name.
    pub fn view_label(&self, name: &str) -> String {
        if let Some((id, mix)) = layer_of(name) {
            let layer = self.get(id).map_or("layer", |n| n.name.as_str());
            return if mix {
                format!("{layer} Mix")
            } else {
                layer.to_string()
            };
        }
        if name == OUTPUT {
            return "Material Output".into();
        }
        name.to_string()
    }

    /// A wire target in undo names: "Diffuse Color", "Mix2 bg".
    pub fn target_label(to: &Target) -> String {
        if let (whole, Some(part)) = split_target(to) {
            return format!("{} {part}", Self::target_label(&whole));
        }
        match to {
            Target::Free { node, input } => format!("{node} {input}"),
            Target::Layer { channel: key, .. } => CHANNELS
                .iter()
                .find(|(_, k, _)| k == key)
                .map(|(_, _, l)| *l)
                .or_else(|| crate::node_view_settings::label(key))
                .map_or(key.clone(), str::to_string),
        }
    }

    /// The MaterialX type `to` takes, or why it can't be wired.
    fn target_type(&self, group: NodeId, g: &GroupNodes, to: &Target) -> crate::Result<String> {
        match to {
            Target::Free { node, input } => {
                let n = g
                    .node(node)
                    .ok_or_else(|| format!("No node named {node}"))?;
                n.input_type(input)
                    .ok_or_else(|| format!("{node} has no input {input}"))
            }
            Target::Layer {
                layer,
                channel: key,
            } => {
                let node = self.get(*layer).ok_or("That layer no longer exists")?;
                if self.material_group_of(*layer) != Some(group) {
                    // NE-08: no wires between materials.
                    return Err("Wires stay inside one material".into());
                }
                // A kit layer's ports (#1412, kit_links.rs).
                if let Some(field) = crate::kit_links::kit_field(key) {
                    return self.kit_target_type(*layer, field);
                }
                // A texture layer's plain colour or value settings take
                // wires too (NE-03, node_view_settings.rs).
                if let Some(ty) = crate::node_view_settings::setting_type(&node.kind, key) {
                    return Ok(ty.into());
                }
                if !matches!(node.kind, NodeKind::Material(_)) {
                    return Err(format!("{} has no input {key} that takes wires", node.name));
                }
                let ch = channel(key).ok_or_else(|| format!("{key} can't be driven"))?;
                Ok(channel_type(ch).into())
            }
        }
    }

    /// Applies one node-view change to Material Group `group`.
    pub fn edit_nodes(&mut self, group: NodeId, edit: NodeEdit) -> crate::Result<Applied> {
        match self.get(group).map(|n| &n.kind) {
            Some(NodeKind::Group(_)) => {}
            Some(_) => return Err("Only a Material Group has a node view".into()),
            None => return Err("That Material Group no longer exists".into()),
        }
        let mut g = self.node_views.get(&group).cloned().unwrap_or_default();
        let mut remove_layers = Vec::new();
        let mut continuing = false;
        let label = match edit {
            NodeEdit::Add { category, ty, at } => add_free_node(&mut g, category, ty, at)?,
            NodeEdit::Delete(names) => self.delete_boxes(&mut g, &names, &mut remove_layers)?,
            NodeEdit::Connect { from, output, to } => {
                self.connect_wire(group, &mut g, from, output, to)?
            }
            NodeEdit::Disconnect(to) => disconnect_wire(&mut g, &to)?,
            NodeEdit::Cut(targets) => cut_wires(&mut g, &targets)?,
            NodeEdit::SetValue {
                node,
                input,
                value,
                continuing: c,
            } => {
                continuing = c;
                set_free_value(&mut g, &node, &input, &value)?
            }
            NodeEdit::Move {
                places,
                continuing: c,
            } => {
                continuing = c;
                self.move_boxes(group, &mut g, places)?
            }
            NodeEdit::Hide(names) => self.hide_boxes(group, &mut g, names)?,
            NodeEdit::Show(names) => show_boxes(&mut g, names),
            NodeEdit::ShowAll => show_all_boxes(&mut g)?,
            NodeEdit::RemoveFromPage(names) => self.remove_from_page(group, &mut g, names)?,
            NodeEdit::AddToPage(names) => add_to_page(&mut g, names)?,
            NodeEdit::SetOperation { node, op } => set_math_operation(&mut g, &node, &op)?,
            NodeEdit::SetSplit { port, split } => self.set_split(group, &mut g, port, split)?,
        };
        if g.is_empty() {
            self.node_views.remove(&group);
        } else {
            self.node_views.insert(group, g);
        }
        Ok(Applied {
            label,
            remove_layers,
            continuing,
        })
    }

    /// [`NodeEdit::Delete`]: free nodes go with their wires; a layer's own
    /// box lists the layer for the caller to delete (NE-06).
    fn delete_boxes(
        &self,
        g: &mut GroupNodes,
        names: &[String],
        remove_layers: &mut Vec<NodeId>,
    ) -> crate::Result<String> {
        if names.is_empty() {
            return Err("Select nodes to delete".into());
        }
        let mut deleted = Vec::new();
        for name in names {
            if let Some((id, mix)) = layer_of(name) {
                let node = self.get(id).ok_or("That layer no longer exists")?;
                if mix {
                    // NE-05: mixing nodes are the tree's to change.
                    return Err(format!(
                        "{}'s mixing node is locked: reorder or delete layers in the Shader Tree",
                        node.name
                    ));
                }
                remove_layers.push(id);
                deleted.push(node.name.clone());
            } else if name == OUTPUT {
                return Err("The Material Output can't be deleted".into());
            } else if g.node(name).is_some() {
                g.free.retain(|n| &n.name != name);
                g.wires.retain(|w| {
                    &w.from != name && !matches!(&w.to, Target::Free { node, .. } if node == name)
                });
                g.places.remove(name);
                g.hidden.remove(name);
                g.removed.remove(name);
                deleted.push(name.clone());
            } else {
                return Err(format!("No node named {name}"));
            }
        }
        Ok(match deleted.as_slice() {
            [one] => format!("Delete Node {one}"),
            _ => "Delete Nodes".into(),
        })
    }

    /// [`NodeEdit::Connect`] (NE-03, NE-08).
    fn connect_wire(
        &self,
        group: NodeId,
        g: &mut GroupNodes,
        from: String,
        output: String,
        to: Target,
    ) -> crate::Result<String> {
        // A free node, or a kit node layer's output (#1412, kit_links.rs);
        // either end may name one part (plan 3.3, NG-29).
        let (out_port, out_part) = parts::split(&output);
        let src = self.source_type(group, g, &from, out_port)?;
        let src = parts::end_type(&src, out_part, out_port)?;
        let (whole, part) = split_target(&to);
        let want = self.target_type(group, g, &whole)?;
        let want = parts::end_type(&want, part.as_deref(), target_port(&whole))?;
        if part.is_some() && !self.splits(&whole) {
            return Err(format!(
                "{} takes whole wires only",
                Self::target_label(&whole)
            ));
        }
        if !compatible(&src, &want) {
            return Err(format!("A {src} output can't drive a {want} input"));
        }
        let into = crate::kit_links::target_box(&to);
        if into == from || reaches(g, &into, &from) {
            return Err("That wire would make a loop".into());
        }
        // NG-29a: under a whole wire, a port's parts take none on that side.
        if part.is_some() && g.wires.iter().any(|w| w.to == whole) {
            return Err(parts::under_whole(
                &Self::target_label(&to),
                &Self::target_label(&whole),
            ));
        }
        let from_whole = |w: &Wire| w.from == from && w.output == out_port;
        if out_part.is_some() && g.wires.iter().any(from_whole) {
            return Err(parts::under_whole(
                &format!("{from} {output}"),
                &format!("{from} {out_port}"),
            ));
        }
        // A whole wire replaces the part wires at both its ends.
        let mut replaced = Vec::new();
        g.wires.retain(|w| {
            let (base, p) = split_target(&w.to);
            let (w_port, w_part) = parts::split(&w.output);
            let into_part = part.is_none() && p.is_some() && base == whole;
            let from_part =
                out_part.is_none() && w_part.is_some() && w.from == from && w_port == out_port;
            if into_part || from_part {
                replaced.push(format!(
                    "{} {} > {}",
                    w.from,
                    w.output,
                    Self::target_label(&w.to)
                ));
            }
            w.to != to && !into_part && !from_part
        });
        let mut label = format!("Connect {from} > {}", Self::target_label(&to));
        if !replaced.is_empty() {
            label.push_str(&format!(" (replaces {})", replaced.join(", ")));
        }
        g.wires.push(Wire { from, output, to });
        Ok(label)
    }

    /// Whether a whole target's parts take wires: free node inputs and
    /// material channels do; kit ports and texture settings take whole
    /// wires (their parts have no own value to keep, NG-24).
    fn splits(&self, whole: &Target) -> bool {
        match whole {
            Target::Free { .. } => true,
            Target::Layer { channel, .. } => channel_key_known(channel),
        }
    }

    /// [`NodeEdit::SetSplit`] (NG-28): a port that splits shows split or
    /// whole.
    fn set_split(
        &self,
        group: NodeId,
        g: &mut GroupNodes,
        port: String,
        split: bool,
    ) -> crate::Result<String> {
        let (owner, name) = port
            .split_once('.')
            .ok_or_else(|| format!("'{port}' is <node>.<port>"))?;
        self.check_view_name(group, g, owner)?;
        let ty = self.port_type(group, g, owner, name)?;
        if parts::parts(&ty).is_none() {
            return Err(format!("{port} is a {ty} and doesn't split"));
        }
        if g.is_split(&port) == split {
            return Err(format!(
                "{port} already shows {}",
                if split { "split" } else { "whole" }
            ));
        }
        g.display.insert(port.clone(), split);
        Ok(format!(
            "{} {}",
            if split { "Split" } else { "Join" },
            port.replace('.', " ")
        ))
    }

    /// The type of port `name` on box `owner`: a free node's output
    /// `out` or one of its inputs, or a layer's channel.
    fn port_type(
        &self,
        group: NodeId,
        g: &GroupNodes,
        owner: &str,
        name: &str,
    ) -> crate::Result<String> {
        if let Some(n) = g.node(owner) {
            if name == "out" {
                return Ok(n.ty.clone());
            }
            return n
                .input_type(name)
                .ok_or_else(|| format!("{owner} has no port {name}"));
        }
        match layer_of(owner) {
            Some((layer, false)) => self.target_type(
                group,
                g,
                &Target::Layer {
                    layer,
                    channel: name.into(),
                },
            ),
            _ => Err(format!("{owner} has no port {name} that splits")),
        }
    }

    /// [`NodeEdit::Move`] (NE-16).
    fn move_boxes(
        &self,
        group: NodeId,
        g: &mut GroupNodes,
        places: Vec<(String, [f64; 2])>,
    ) -> crate::Result<String> {
        if places.is_empty() {
            return Err("Nothing to move".into());
        }
        for (name, at) in places {
            if !at.iter().all(|v| v.is_finite()) {
                return Err("Node positions must be numbers".into());
            }
            self.check_view_name(group, g, &name)?;
            g.places.insert(name, at);
        }
        Ok("Move Node".into())
    }

    /// [`NodeEdit::Hide`] (NE-07).
    fn hide_boxes(
        &self,
        group: NodeId,
        g: &mut GroupNodes,
        names: Vec<String>,
    ) -> crate::Result<String> {
        if names.is_empty() {
            return Err("Select nodes to hide".into());
        }
        for name in names {
            self.check_view_name(group, g, &name)?;
            g.hidden.insert(name);
        }
        Ok("Hide Node".into())
    }

    /// [`NodeEdit::RemoveFromPage`] (NG-201): layers and free nodes leave
    /// the page; their wires stay in the data. The mixing nodes and the
    /// Output belong to the material and stay (NE-05, NG-203).
    fn remove_from_page(
        &self,
        group: NodeId,
        g: &mut GroupNodes,
        names: Vec<String>,
    ) -> crate::Result<String> {
        if names.is_empty() {
            return Err("Select nodes to remove from the page".into());
        }
        for name in &names {
            self.check_view_name(group, g, name)?;
            if name == OUTPUT || matches!(layer_of(name), Some((_, true))) {
                return Err(format!(
                    "{} belongs to the material and stays on the page",
                    self.view_label(name)
                ));
            }
        }
        for name in names {
            g.hidden.remove(&name);
            g.removed.insert(name);
        }
        Ok("Remove from Page".into())
    }

    fn check_view_name(&self, group: NodeId, g: &GroupNodes, name: &str) -> crate::Result<()> {
        let ok = match layer_of(name) {
            Some((id, _)) => self.material_group_of(id) == Some(group),
            None => name == OUTPUT || g.node(name).is_some(),
        };
        if ok {
            Ok(())
        } else {
            Err(format!("No node named {name} in this material"))
        }
    }

    /// Drops what refers to layers or groups that are gone (NE-13: a free
    /// node driving a deleted layer stays, unwired), and wires into layers
    /// that left the group. Run after every tree edit.
    pub(crate) fn prune_node_views(&mut self) {
        let groups: Vec<NodeId> = self.node_views.keys().copied().collect();
        for group in groups {
            if !matches!(self.get(group).map(|n| &n.kind), Some(NodeKind::Group(_))) {
                self.node_views.remove(&group);
                continue;
            }
            let inside = |id: NodeId| self.material_group_of(id) == Some(group);
            let material =
                |id: NodeId| matches!(self.get(id).map(|n| &n.kind), Some(NodeKind::Material(_)));
            let g = self.node_views.get(&group).expect("listed").clone();
            let mut next = g.clone();
            let source_inside = |from: &str| match layer_of(from) {
                Some((id, _)) => inside(id),
                None => true,
            };
            next.wires.retain(|w| match &w.to {
                Target::Layer { layer, channel }
                    if crate::kit_links::kit_field(channel).is_some() =>
                {
                    inside(*layer) && source_inside(&w.from) && self.keeps_kit_wire(*layer, channel)
                }
                Target::Layer { layer, channel } => {
                    inside(*layer)
                        && (material(*layer)
                            || self.get(*layer).is_some_and(|n| {
                                crate::node_view_settings::setting_type(&n.kind, channel).is_some()
                            }))
                }
                Target::Free { .. } => true,
            });
            let keep = |name: &String| match layer_of(name) {
                Some((id, _)) => inside(id),
                None => true,
            };
            next.places.retain(|n, _| keep(n));
            next.hidden.retain(keep);
            next.removed.retain(keep);
            if next != g {
                if next.is_empty() {
                    self.node_views.remove(&group);
                } else {
                    self.node_views.insert(group, next);
                }
            }
        }
    }

    pub(crate) fn validate_node_views(&self) -> crate::Result<()> {
        for (group, g) in &self.node_views {
            if !matches!(self.get(*group).map(|n| &n.kind), Some(NodeKind::Group(_))) {
                return Err("Node view of a missing Material Group".into());
            }
            if g.free.len() > MAX_FREE_NODES {
                return Err("A material has too many nodes".into());
            }
            let mut names = BTreeSet::new();
            for n in &g.free {
                if !valid_name(&n.name) || !names.insert(n.name.as_str()) {
                    return Err(format!("Invalid or repeated node name '{}'", n.name));
                }
            }
            for w in &g.wires {
                if !crate::kit_links::valid_source(self, g, &w.from) {
                    return Err(format!("A wire from a missing node '{}'", w.from));
                }
                if let Target::Free { node, .. } = &w.to
                    && g.node(node).is_none()
                {
                    return Err(format!("A wire into a missing node '{node}'"));
                }
                // Part names (plan 3.3): one of a colour's or vector's.
                let known = |p: Option<&str>| {
                    p.is_none_or(|p| {
                        ["color4", "vector2", "vector4"]
                            .iter()
                            .any(|t| parts::parts(t).is_some_and(|l| l.contains(&p)))
                    })
                };
                if !known(parts::split(&w.output).1) || !known(parts::split(target_port(&w.to)).1) {
                    return Err("A wire to a part that doesn't exist".into());
                }
            }
        }
        Ok(())
    }
}

/// [`NodeEdit::Add`] (NE-02): a free node from the Add menu.
fn add_free_node(
    g: &mut GroupNodes,
    category: String,
    ty: String,
    at: [f64; 2],
) -> crate::Result<String> {
    let k =
        kind(&category, &ty).ok_or_else(|| format!("No node {category} ({ty}) in the Add menu"))?;
    if g.free.len() >= MAX_FREE_NODES {
        return Err("This material has too many nodes".into());
    }
    let def = crate::materialx::stdlib::standard_def(k.nodedef)
        .ok_or_else(|| format!("No MaterialX definition {}", k.nodedef))?;
    let base: String = k
        .label
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    let name = (1..)
        .map(|i| {
            if i == 1 {
                base.clone()
            } else {
                format!("{base}{i}")
            }
        })
        .find(|n| g.node(n).is_none())
        .expect("a free name");
    let inputs = def
        .inputs
        .iter()
        .filter_map(|p| {
            Some(FreeInput {
                name: p.name.clone(),
                ty: p.ty.clone(),
                value: p.value.clone()?,
            })
        })
        .collect();
    g.free.push(FreeNode {
        name: name.clone(),
        category,
        ty,
        inputs,
    });
    g.places.insert(name.clone(), at);
    Ok(format!("Add Node {name}"))
}

/// Whether `key` is a material channel's key ([`CHANNELS`]).
fn channel_key_known(key: &str) -> bool {
    CHANNELS.iter().any(|(_, k, _)| *k == key)
}

/// [`NodeEdit::Disconnect`]: the input's own value applies again.
fn disconnect_wire(g: &mut GroupNodes, to: &Target) -> crate::Result<String> {
    if g.wire_into(to).is_none() {
        return Err("Nothing is wired there".into());
    }
    g.wires.retain(|w| w.to != *to);
    Ok(format!("Disconnect {}", ShaderTree::target_label(to)))
}

/// [`NodeEdit::Cut`]: every wire named goes, or none does.
fn cut_wires(g: &mut GroupNodes, targets: &[Target]) -> crate::Result<String> {
    if targets.is_empty() {
        return Err("No wires to cut".into());
    }
    let mut label = String::new();
    for to in targets {
        label = disconnect_wire(g, to)?;
    }
    Ok(match targets.len() {
        1 => label,
        n => format!("Cut {n} Wires"),
    })
}

/// [`NodeEdit::SetValue`]: a free node's input value.
fn set_free_value(
    g: &mut GroupNodes,
    node: &str,
    input: &str,
    value: &str,
) -> crate::Result<String> {
    let ty = g
        .node(node)
        .ok_or_else(|| format!("No node named {node}"))?
        .input_type(input)
        .ok_or_else(|| format!("{node} has no input {input}"))?;
    let value = check_value(&ty, value)?;
    let n = g.free.iter_mut().find(|n| n.name == node).expect("checked");
    match n.inputs.iter_mut().find(|i| i.name == input) {
        Some(i) => i.value = value,
        None => n.inputs.push(FreeInput {
            name: input.to_string(),
            ty,
            value,
        }),
    }
    Ok(format!("Edit {node} {input}"))
}

/// [`NodeEdit::SetOperation`] (NG-271): a Math node becomes the MaterialX
/// node of its new operation; its inputs (`in1`, `in2`) and wires stay.
fn set_math_operation(g: &mut GroupNodes, node: &str, op: &str) -> crate::Result<String> {
    use crate::nodes::material_values;
    let n = g
        .free
        .iter_mut()
        .find(|n| n.name == node)
        .ok_or_else(|| format!("No node named {node}"))?;
    if material_values::shared(&n.category, &n.ty).map(|v| v.id) != Some("math") {
        return Err(format!("{node} isn't a Math node"));
    }
    let to = crate::nodes::value_nodes::MATH_OPS
        .iter()
        .find(|m| m.name == op)
        .ok_or_else(|| {
            let names: Vec<&str> = crate::nodes::value_nodes::MATH_OPS
                .iter()
                .map(|m| m.name)
                .collect();
            format!("'{op}' isn't a Math operation ({})", names.join(", "))
        })?;
    if n.category == to.materialx {
        return Err(format!("{node} already does {op}"));
    }
    n.category = to.materialx.to_string();
    Ok(format!("Edit {node} Operation"))
}

/// [`NodeEdit::Show`] (NE-07).
fn show_boxes(g: &mut GroupNodes, names: Vec<String>) -> String {
    for name in names {
        g.hidden.remove(&name);
    }
    "Show Node".into()
}

/// [`NodeEdit::ShowAll`] (NE-07).
fn show_all_boxes(g: &mut GroupNodes) -> crate::Result<String> {
    if g.hidden.is_empty() {
        return Err("No hidden nodes".into());
    }
    g.hidden.clear();
    Ok("Show All Nodes".into())
}

/// [`NodeEdit::AddToPage`] (NG-201): boxes taken off the page come back.
fn add_to_page(g: &mut GroupNodes, names: Vec<String>) -> crate::Result<String> {
    if !names.iter().any(|n| g.removed.contains(n)) {
        return Err("Those nodes are on the page already".into());
    }
    for name in &names {
        g.removed.remove(name);
    }
    Ok("Add to Page".into())
}

/// Whether box `from` feeds box `to`, directly or through others (free
/// nodes, and kit nodes wired into kit layers, #1412).
fn reaches(g: &GroupNodes, from: &str, to: &str) -> bool {
    let mut seen = BTreeSet::new();
    let mut stack = vec![from.to_string()];
    while let Some(n) = stack.pop() {
        if !seen.insert(n.clone()) {
            continue;
        }
        for w in g.wires.iter().filter(|w| w.from == n) {
            let next = crate::kit_links::target_box(&w.to);
            if next == to {
                return true;
            }
            stack.push(next);
        }
    }
    false
}

/// A MaterialX node name: a letter or `_`, then letters, digits, `_`.
pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && name.len() <= 64
}

/// A value for an input of MaterialX type `ty`, tidied ("0.5,1,1" to
/// "0.5, 1, 1"), or why it doesn't fit.
pub fn check_value(ty: &str, value: &str) -> crate::Result<String> {
    let count = match ty {
        "float" | "integer" => 1,
        "vector2" => 2,
        "color3" | "vector3" => 3,
        "color4" | "vector4" => 4,
        "boolean" => {
            return match value.trim() {
                "true" | "false" => Ok(value.trim().into()),
                other => Err(format!("'{other}' isn't true or false")),
            };
        }
        _ => return Ok(value.to_string()),
    };
    let parts: Vec<f64> = value
        .split(',')
        .map(|s| s.trim().parse::<f64>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| format!("'{value}' isn't {count} number(s)"))?;
    let parts = match (parts.len(), count) {
        (n, c) if n == c => parts,
        (1, c) => vec![parts[0]; c],
        _ => return Err(format!("'{value}' needs {count} number(s)")),
    };
    if parts.iter().any(|v| !v.is_finite()) {
        return Err("Values must be finite numbers".into());
    }
    Ok(parts
        .iter()
        .map(|v| format!("{v}"))
        .collect::<Vec<_>>()
        .join(", "))
}

// -- Wires driving channels (NE-03) -------------------------------------

use crate::materialx::doc::{Document, Element, Port};
use crate::node_graph::FlatGraph;
use crate::shader_eval::Expr;

/// A free node's output as one expression node (`Expr::Nodes`): the free
/// nodes it reads as MaterialX elements (dependencies first, the output
/// node last), their Cycles nodes for the renderer and their lowered
/// expression for the viewport. Two are equal when their MaterialX is:
/// the rest is made from it.
#[derive(Debug)]
pub struct NodeOut {
    pub elements: Vec<Element>,
    pub node: String,
    pub output: String,
    /// The MaterialX output type (`color3`, `float`).
    pub ty: String,
    pub flat: FlatGraph,
    /// The Cycles node and socket the value comes out of.
    pub at: (usize, String),
    /// What the viewport draws: the nodes lowered to tree expressions, or
    /// mid grey for nodes it can't draw (provisional, as MXG-Q07).
    pub lowered: Expr,
    /// What feeds the nodes' inputs from the tree: `FlatValue::Driven`
    /// indexes them. Free nodes have none.
    pub drivers: Vec<Expr>,
    key: String,
}
impl NodeOut {
    /// Output `at` of a graph layer's nodes, for a tree value that reads a
    /// graph (`shader_eval::GraphStack`). It has no MaterialX, so it never
    /// goes into a saved material, and only the renderer reads it.
    pub(crate) fn of_graph(flat: FlatGraph, at: (usize, String), drivers: Vec<Expr>) -> Self {
        NodeOut {
            key: format!("{flat:?}{at:?}{drivers:?}"),
            elements: Vec::new(),
            node: String::new(),
            output: String::new(),
            ty: String::new(),
            flat,
            at,
            lowered: Expr::scalar(0.5),
            drivers,
        }
    }

    /// The same output fed by `drivers`; only for one [`Self::of_graph`]
    /// made.
    pub(crate) fn with_drivers(&self, drivers: Vec<Expr>) -> Self {
        Self::of_graph(self.flat.clone(), self.at.clone(), drivers)
    }
}
impl PartialEq for NodeOut {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

/// MaterialX text of elements, the identity of a [`NodeOut`].
fn key_of(elements: &[Element], node: &str, output: &str) -> String {
    let mut text = String::new();
    for e in elements {
        crate::materialx::write::element(&mut text, e, "");
    }
    format!("{text}{node}.{output}")
}

/// The elements free node `start` reads, dependencies first, by
/// `lookup` (each name once; a loop stops where it closes).
pub fn collect<'a>(start: &str, lookup: &dyn Fn(&str) -> Option<&'a Element>) -> Vec<Element> {
    fn visit<'a>(
        name: &str,
        lookup: &dyn Fn(&str) -> Option<&'a Element>,
        seen: &mut BTreeSet<String>,
        out: &mut Vec<Element>,
    ) {
        if !seen.insert(name.to_string()) {
            return;
        }
        let Some(el) = lookup(name) else {
            return;
        };
        for p in &el.inputs {
            if let Some(n) = &p.nodename {
                visit(n, lookup, seen, out);
            }
        }
        out.push(el.clone());
    }
    let mut out = Vec::new();
    visit(start, lookup, &mut BTreeSet::new(), &mut out);
    out
}

impl GroupNodes {
    /// Free node `name` as a MaterialX element: wired inputs read their
    /// node, the others their kept values. No positions: they never
    /// change a render (NE-16).
    pub fn element(&self, name: &str) -> Option<Element> {
        let n = self.node(name)?;
        let mut inputs = Vec::new();
        for (input, ty) in n.declared() {
            let to = Target::Free {
                node: name.to_string(),
                input: input.clone(),
            };
            let split = !self.part_wires(&to).is_empty();
            let port = match (self.wire_into(&to), n.input(&input)) {
                (Some(w), _) => Port {
                    name: input,
                    ty,
                    nodename: Some(source_node(w)),
                    ..Port::default()
                },
                // Part wires go through a combine (plan 3.3, NG-270).
                (None, _) if split => Port {
                    nodename: Some(parts::combine_name(name, &input)),
                    name: input,
                    ty,
                    ..Port::default()
                },
                (None, Some(v)) => Port {
                    name: input,
                    ty,
                    value: Some(v.value.clone()),
                    ..Port::default()
                },
                (None, None) => continue,
            };
            inputs.push(port);
        }
        Some(Element {
            category: n.category.clone(),
            name: n.name.clone(),
            ty: n.ty.clone(),
            inputs,
            ..Element::default()
        })
    }

    /// Every free node as an element, in list order, then the extract
    /// and combine nodes its part wires go through (plan 3.3, NG-270).
    pub fn elements(&self) -> Vec<Element> {
        let mut out: Vec<Element> = self
            .free
            .iter()
            .filter_map(|n| self.element(&n.name))
            .collect();
        for w in &self.wires {
            if let Some(el) = self.extract_for(w)
                && !out.iter().any(|e| e.name == el.name)
            {
                out.push(el);
            }
        }
        for n in &self.free {
            for (input, ty) in n.declared() {
                let to = Target::Free {
                    node: n.name.clone(),
                    input: input.clone(),
                };
                let own = n.input(&input).map(|v| v.value.clone()).or_else(|| {
                    n.kind()
                        .and_then(|k| crate::materialx::stdlib::standard_def(k.nodedef))
                        .and_then(|d| d.inputs.iter().find(|p| p.name == input)?.value.clone())
                });
                if let Some(el) = self.combine_for(
                    parts::combine_name(&n.name, &input),
                    &to,
                    &ty,
                    &own.unwrap_or_default(),
                ) {
                    out.push(el);
                }
            }
        }
        out
    }

    /// The extract wire `w`'s output part goes through, if it names one.
    fn extract_for(&self, w: &Wire) -> Option<Element> {
        let (port, part) = parts::split(&w.output);
        let ty = &self.node(&w.from)?.ty;
        parts::extract(&w.from, port, ty, part?)
    }

    /// The combine named `name` building whole target `to` (of type `ty`,
    /// own value `own`) from its part wires; `None` with none.
    pub fn combine_for(&self, name: String, to: &Target, ty: &str, own: &str) -> Option<Element> {
        let wires = self.part_wires(to);
        if wires.is_empty() {
            return None;
        }
        let list = parts::parts(ty)?;
        let values = parts::numbers(own, list.len());
        let made = list
            .iter()
            .zip(values)
            .map(|(p, value)| parts::Part {
                source: wires
                    .iter()
                    .find(|w| split_target(&w.to).1.as_deref() == Some(*p))
                    .map(|w| source_node(w)),
                value,
            })
            .collect();
        Some(parts::combine(name, ty, made))
    }
}

/// The node a wire reads: its source, or the extract of the part its
/// output names (plan 3.3).
pub fn source_node(w: &Wire) -> String {
    match parts::split(&w.output) {
        (port, Some(part)) => parts::extract_name(&w.from, port, part),
        _ => w.from.clone(),
    }
}

/// Output `output` of free node `node` among `elements` (as
/// [`collect`] gives them) as an expression: `Expr::Nodes`, a constant
/// when it folds, `None` when the renderer can't make it (the channel then
/// keeps its own value).
pub fn node_out(elements: Vec<Element>, node: &str, output: &str) -> Option<Expr> {
    let key = key_of(&elements, node, output);
    thread_local! {
        static MEMO: std::cell::RefCell<std::collections::HashMap<String, Option<Expr>>> =
            Default::default();
    }
    if let Some(hit) = MEMO.with(|m| m.borrow().get(&key).cloned()) {
        return hit;
    }
    let made = make_node_out(elements, node, output, key.clone());
    MEMO.with(|m| {
        let mut m = m.borrow_mut();
        // A small cache: drags make a new key per frame.
        if m.len() > 256 {
            m.clear();
        }
        m.insert(key, made.clone());
    });
    made
}

fn make_node_out(elements: Vec<Element>, node: &str, output: &str, key: String) -> Option<Expr> {
    use crate::materialx::cycles::{self, Output};
    let ty = elements.iter().find(|e| e.name == node)?.ty.clone();
    let colour = ty != "float";
    let doc = Document {
        version: "1.39".into(),
        colorspace: None,
        elements: elements.clone(),
    };
    let (flat, at) =
        match cycles::translate_output(&doc, node, output, std::path::Path::new("")).ok()? {
            (_, Output::Unset) => return None,
            (_, Output::Const(c)) => {
                let v = match c.len() {
                    0 => [0.; 3],
                    1 | 2 => [c[0]; 3],
                    _ => [c[0], c[1], c[2]],
                };
                return Some(Expr::Const(v));
            }
            (flat, Output::Socket { node, socket }) => (flat, (node, socket)),
        };
    let lowered = crate::graph_view::output_expr(
        &flat,
        at.0,
        &at.1,
        colour,
        &crate::graph_view::GraphSpace::default(),
    )
    .unwrap_or(Expr::scalar(0.5));
    Some(Expr::Nodes(std::sync::Arc::new(NodeOut {
        elements,
        node: node.to_string(),
        output: output.to_string(),
        ty,
        flat,
        at,
        lowered,
        drivers: Vec::new(),
        key,
    })))
}

impl ShaderTree {
    /// What a wire into layer `layer`'s channel `ch` makes it, `None`
    /// when nothing drives it (or the renderer can't make the nodes).
    pub fn driven_value(&self, layer: NodeId, ch: Ch) -> Option<Expr> {
        if self.node_views.is_empty() {
            return None;
        }
        let (key, _) = channel_key(ch)?;
        self.driven_setting(layer, key)
    }

    /// [`Self::driven_value`] for any wire target key of a layer (a
    /// texture setting's too).
    pub fn driven_setting(&self, layer: NodeId, key: &str) -> Option<Expr> {
        if self.node_views.is_empty() {
            return None;
        }
        let group = self.material_group_of(layer)?;
        let g = self.group_nodes(group)?;
        let whole = Target::Layer {
            layer,
            channel: key.into(),
        };
        // Nothing wired: no elements to build (this runs per channel).
        if g.wire_into(&whole).is_none() && g.part_wires(&whole).is_empty() {
            return None;
        }
        let mut all = g.elements();
        let start = match self.setting_driver(layer, key) {
            Some((_, wire)) => source_node(wire),
            // Part wires into a material channel (plan 3.3): a combine
            // with the channel's own value in the undriven parts (NG-24).
            None => {
                let to = Target::Layer {
                    layer,
                    channel: key.into(),
                };
                let ch = channel(key)?;
                let NodeKind::Material(m) = &self.get(layer)?.kind else {
                    return None;
                };
                let v = crate::shader_eval::material_value(m, ch);
                let own = v.map(|x| x.to_string()).join(",");
                let name = parts::combine_name(&format!("layer{layer}"), key);
                all.push(g.combine_for(name.clone(), &to, channel_type(ch), &own)?);
                name
            }
        };
        let elements = collect(&start, &|n| all.iter().find(|e| e.name == n));
        node_out(elements, &start, "out")
    }
}

#[cfg(test)]
#[path = "node_view_tests.rs"]
pub(crate) mod tests;
