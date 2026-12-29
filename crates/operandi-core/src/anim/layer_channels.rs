//! Keyable channels of shader-tree layers (GitHub #41): a material's or
//! texture layer's Properties settings, and an environment's material and
//! texture layers, hold keys like an item's channels.
//!
//! A layer's channels are keyed under a [`ChannelKey`] whose `item` is the
//! layer's id tagged with [`LAYER_KEY`] (layer ids come from their own
//! counter, so the tag keeps them apart from item ids; it stays under
//! 2^53 so the id survives JSON readers that use doubles). Its text form
//! is `layer:<id>:<name>`.
//!
//! Two kinds of name:
//! - the `item.channel` tables' layer channels (`opacity`, `enable`, an
//!   environment material's `skyExp`...), set through their one command;
//! - a layer's Properties settings ([`Node::channels`]), by their label in
//!   snake case (`diffuse_amount`, `thin_film_thickness`): the same keys
//!   the node view wires into, so a wired setting shows as driven.
//!
//! Posing writes values with no undo step, like the item channels
//! (animation.rs).
use crate::channels::{self, ChannelType, ChannelValue, Target};
use crate::shader_tree::{Channel, Node, NodeId, ShaderTreeEdit};
use crate::{Command, Result, Scene};

/// The tag on a [`ChannelKey`]'s `item` that marks a layer's channel.
pub const LAYER_KEY: u64 = 1 << 52;

/// The Render item's channel key owner: layer 0, which no Shader Tree
/// node ever uses (`ShaderTree` validation refuses id 0). Only user
/// channels live under it (RS-T10, the Render item's User Channels tab).
pub const RENDER_ITEM_KEY: u64 = LAYER_KEY;

/// The `item` of a layer `id`'s channel keys.
pub fn key_item(id: NodeId) -> u64 {
    LAYER_KEY | id
}

/// The layer a channel key's `item` names, when it is a layer's.
pub fn layer_of(item: u64) -> Option<NodeId> {
    (item & LAYER_KEY != 0).then_some(item & !LAYER_KEY)
}

/// A settings label as a channel name: "Diffuse Amount" → `diffuse_amount`.
pub fn setting_name(label: &str) -> String {
    let mut out = String::new();
    for word in label
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        if !out.is_empty() {
            out.push('_');
        }
        out.push_str(&word.to_lowercase());
    }
    out
}

/// The layer `id` as the scene renders it (older files' materials join the
/// tree on their first edit; shader_tree.rs).
fn node(scene: &Scene, id: NodeId) -> Option<Node> {
    scene.render_shader_tree().get(id).cloned()
}

/// `name` split into a channel and a colour component (`color.r`).
fn split(name: &str) -> (&str, Option<usize>) {
    match name.rsplit_once('.') {
        Some((base, "r" | "R")) => (base, Some(0)),
        Some((base, "g" | "G")) => (base, Some(1)),
        Some((base, "b" | "B")) => (base, Some(2)),
        _ => (name, None),
    }
}

/// A settings channel's value as a number (a colour's `part`).
fn setting_value(c: &Channel<'_>, part: Option<usize>) -> Option<f64> {
    match (c, part) {
        (
            Channel::Percent(v)
            | Channel::PercentIn(v, ..)
            | Channel::Distance(v)
            | Channel::Angle(v)
            | Channel::Number(v, ..),
            None,
        ) => Some(**v),
        (Channel::Bool(b), None) => Some(if **b { 1. } else { 0. }),
        (Channel::Color(c), Some(i)) => Some(c[i]),
        _ => None,
    }
}

/// Reads a table channel's numeric value (a colour's `part`).
fn table_value(value: ChannelValue, part: Option<usize>) -> Option<f64> {
    match (value, part) {
        (ChannelValue::Colour(c), Some(i)) => Some(c[i]),
        (ChannelValue::Float(f), None) => Some(f),
        (ChannelValue::Int(n), None) => Some(n as f64),
        (ChannelValue::Bool(b), None) => Some(if b { 1. } else { 0. }),
        (ChannelValue::Enum(i), None) => Some(i as f64),
        _ => None,
    }
}

/// The value layer `id`'s channel `name` holds now.
pub fn read(scene: &Scene, id: NodeId, name: &str) -> Option<f64> {
    let (base, part) = split(name);
    let target = Target::Layer(id);
    if let Some(c) = channels::find(scene, target, base) {
        return table_value((c.get)(scene, target)?, part);
    }
    let mut node = node(scene, id)?;
    node.channels()
        .iter()
        .find(|(label, _)| setting_name(label) == base)
        .and_then(|(_, c)| setting_value(c, part))
}

/// Whether layer `id`'s channel `name` can hold keys: a number, on/off,
/// choice or colour component whose setter posing can apply.
pub fn keyable(scene: &Scene, id: NodeId, name: &str) -> bool {
    let (base, part) = split(name);
    let target = Target::Layer(id);
    if let Some(c) = channels::find(scene, target, base) {
        let numeric = match (c.ty, part) {
            (ChannelType::Colour, Some(_)) => true,
            (ChannelType::Text | ChannelType::ItemRef | ChannelType::Colour, _) | (_, Some(_)) => {
                false
            }
            _ => true,
        };
        return numeric
            && (c.get)(scene, target)
                .and_then(|v| (c.set)(scene, target, v).ok())
                .is_some_and(|cmd| posable(&cmd));
    }
    read(scene, id, name).is_some()
}

/// Choice and on/off channels step (TK-14).
pub fn is_stepped(scene: &Scene, id: NodeId, name: &str) -> bool {
    let (base, _) = split(name);
    if let Some(c) = channels::find(scene, Target::Layer(id), base) {
        return matches!(
            c.ty,
            ChannelType::Bool | ChannelType::Enum(_) | ChannelType::Int
        );
    }
    node(scene, id).is_some_and(|mut n| {
        n.channels()
            .iter()
            .any(|(label, c)| setting_name(label) == base && matches!(c, Channel::Bool(_)))
    })
}

/// Every keyable channel of layer `id`: the table channels, then its
/// Properties settings in panel order (a colour by component).
pub fn names(scene: &Scene, id: NodeId) -> Vec<String> {
    let target = Target::Layer(id);
    let mut out = Vec::new();
    for c in channels::TABLES.iter().flat_map(|t| t.iter()) {
        if !(c.applies)(scene, target) {
            continue;
        }
        if c.ty == ChannelType::Colour {
            out.extend(["r", "g", "b"].map(|p| format!("{}.{p}", c.name)));
        } else {
            out.push(c.name.to_string());
        }
    }
    if let Some(mut n) = node(scene, id) {
        for (label, c) in n.channels() {
            let name = setting_name(label);
            if matches!(c, Channel::Color(_)) {
                out.extend(["r", "g", "b"].map(|p| format!("{name}.{p}")));
            } else {
                out.push(name);
            }
        }
    }
    out.retain(|n| keyable(scene, id, n));
    out.dedup();
    out
}

/// The channel names of a settings row labelled `label` (a colour gives
/// its three components), for the Properties panel's status lights.
pub fn row_names(label: &str, colour: bool) -> Vec<String> {
    let name = setting_name(label);
    if colour {
        ["r", "g", "b"].map(|p| format!("{name}.{p}")).to_vec()
    } else {
        vec![name]
    }
}

/// Writes `value` into layer `id`'s channel `name`, with no undo step
/// (posing). Settings are kept in their valid range.
pub fn write(scene: &mut Scene, id: NodeId, name: &str, value: f64) -> Result<()> {
    if !value.is_finite() {
        return Err("Not a number".into());
    }
    let (base, part) = split(name);
    let target = Target::Layer(id);
    if let Some(c) = channels::find(scene, target, base) {
        let typed = match (c.ty, part) {
            (ChannelType::Colour, Some(i)) => {
                let Some(ChannelValue::Colour(mut rgb)) = (c.get)(scene, target) else {
                    return Err("No colour here".into());
                };
                rgb[i] = value;
                ChannelValue::Colour(rgb)
            }
            (ChannelType::Bool, None) => ChannelValue::Bool(value >= 0.5),
            (ChannelType::Int, None) => ChannelValue::Int(value.round() as i64),
            (ChannelType::Enum(names), None) => ChannelValue::Enum(
                (value.round().max(0.) as usize).min(names.len().saturating_sub(1)),
            ),
            (ChannelType::Text | ChannelType::ItemRef | ChannelType::Colour, _) | (_, Some(_)) => {
                return Err("This channel can't hold keys".into());
            }
            _ => ChannelValue::Float(value),
        };
        let command = (c.set)(scene, target, typed)?;
        return apply_quietly(scene, command);
    }
    let mut node = node(scene, id).ok_or("No such layer")?;
    let mut found = false;
    for (label, c) in node.channels() {
        if setting_name(label) != base {
            continue;
        }
        found = true;
        match (c, part) {
            (Channel::Percent(v), None) => *v = value.clamp(0., 1.),
            (Channel::PercentIn(v, lo, hi), None) | (Channel::Number(v, lo, hi), None) => {
                *v = value.clamp(lo, hi)
            }
            (Channel::Distance(v), None) => *v = value.clamp(0., 1e6),
            (Channel::Angle(v), None) => *v = value.clamp(0., 180.),
            (Channel::Bool(b), None) => *b = value >= 0.5,
            (Channel::Color(rgb), Some(i)) => rgb[i] = value.clamp(0., 1.),
            _ => return Err("This channel can't hold keys".into()),
        }
        break;
    }
    if !found {
        return Err("No such channel".into());
    }
    replace_quietly(scene, node)
}

/// `item.channel` on a layer by a Properties setting name, as
/// `material_get` and the keys name them (`thin_walled`, `diffuse_color`,
/// `diffuse_color.r`), when the layer's stored field names don't match
/// (#1961): the value now as text. `None` when the layer has no such
/// setting.
pub fn setting_text(scene: &Scene, id: NodeId, name: &str) -> Option<String> {
    let (base, part) = split(name);
    let mut node = node(scene, id)?;
    let channels = node.channels();
    let (_, c) = channels
        .iter()
        .find(|(label, _)| setting_name(label) == base)?;
    Some(match (c, part) {
        (Channel::Color(rgb), None) => format!("{},{},{}", rgb[0], rgb[1], rgb[2]),
        (Channel::Bool(b), None) => b.to_string(),
        _ => setting_value(c, part)?.to_string(),
    })
}

/// The one command that sets layer `id`'s Properties setting `name` (see
/// [`setting_text`]) to `value`: a number, true/false, or `r,g,b` for a
/// whole colour. `None` when the layer has no such setting.
pub fn setting_command(
    scene: &Scene,
    id: NodeId,
    name: &str,
    value: &str,
) -> Option<Result<Command>> {
    let (base, part) = split(name);
    let mut node = node(scene, id)?;
    let text = value.trim();
    let number = || {
        text.parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("{name} takes a number, not \"{value}\""))
    };
    let mut found = None;
    for (label, c) in node.channels() {
        if setting_name(label) != base {
            continue;
        }
        found = Some(match (c, part) {
            (Channel::Color(rgb), None) => {
                let parts: Vec<f64> = text
                    .trim_matches(|c| c == '[' || c == ']')
                    .split(',')
                    .filter_map(|p| p.trim().parse().ok())
                    .collect();
                match parts.as_slice() {
                    [r, g, b] => {
                        *rgb = [r.clamp(0., 1.), g.clamp(0., 1.), b.clamp(0., 1.)];
                        Ok(())
                    }
                    _ => Err(format!("{name} takes r,g,b, not \"{value}\"")),
                }
            }
            (Channel::Color(rgb), Some(i)) => number().map(|v| rgb[i] = v.clamp(0., 1.)),
            (Channel::Bool(b), None) => crate::command_args::boolean(name, text).map(|v| *b = v),
            (Channel::Percent(v), None) => number().map(|n| *v = n.clamp(0., 1.)),
            (Channel::PercentIn(v, lo, hi) | Channel::Number(v, lo, hi), None) => {
                number().map(|n| *v = n.clamp(lo, hi))
            }
            (Channel::Distance(v), None) => number().map(|n| *v = n.clamp(0., 1e6)),
            (Channel::Angle(v), None) => number().map(|n| *v = n.clamp(0., 180.)),
            _ => Err(format!(
                "{name} can't be set this way; shader_layer_set sets it"
            )),
        });
        break;
    }
    Some(found?.map(|()| {
        Command::ShaderTree(ShaderTreeEdit::Replace {
            node,
            continuing: false,
        })
    }))
}

/// The commands layer setters make that posing can apply.
pub(crate) fn posable(c: &Command) -> bool {
    matches!(
        c,
        Command::ShaderTree(ShaderTreeEdit::Replace { .. })
            | Command::EditEnvironment { .. }
            | Command::EditEnvironmentLayers { .. }
    )
}

/// Applies a layer or environment setter's command straight to the scene
/// (no undo), for posing.
pub(crate) fn apply_quietly(scene: &mut Scene, command: Command) -> Result<()> {
    match command {
        Command::ShaderTree(ShaderTreeEdit::Replace { node, .. }) => replace_quietly(scene, node),
        Command::EditEnvironment { item, edit } => {
            let env = scene
                .item_mut(item)
                .and_then(|i| i.environment.as_mut())
                .ok_or("Not an environment")?;
            edit.apply(env)
        }
        Command::EditEnvironmentLayers { item, edit } => scene.edit_environment_layers(item, edit),
        _ => Err("This channel can't hold keys yet".into()),
    }
}

/// Puts `node` back into the scene's tree, first adopting the tree its
/// renders show (an older file's materials join it on the first edit).
fn replace_quietly(scene: &mut Scene, node: Node) -> Result<()> {
    if scene.shader_tree.get(node.id).is_none()
        && let std::borrow::Cow::Owned(tree) = scene.render_shader_tree()
    {
        scene.shader_tree = tree.into();
    }
    scene.shader_tree.replace(node)
}

/// Whether a node view wire drives layer `id`'s setting `name` (NE-04).
pub fn wired(scene: &Scene, id: NodeId, name: &str) -> bool {
    let (base, _) = split(name);
    scene.shader_tree.setting_driver(id, base).is_some()
}

/// The layer's name, for channel lists.
pub fn label(scene: &Scene, id: NodeId) -> Option<String> {
    node(scene, id).map(|n| n.name)
}

/// Whether layer `id` exists: in the shader tree or an environment's.
pub fn exists(scene: &Scene, id: NodeId) -> bool {
    node(scene, id).is_some() || !channels::names(scene, Target::Layer(id)).is_empty()
}
