//! Static surface materials in the scene's Render tree (LSS-01..07, LSS-10).
use super::phase1::{RawItem, Value, text};
use super::preset_items::PresetItem;
use super::{Control, Error, Report, Result};
use crate::preset::lxp::{MATERIAL_TYPES, blend_mode, flag, layer_of, material_channels, num};
use crate::shader_tree::{
    GroupMask, GroupScale, ItemMask, Node, NodeKind, OutputEffect, ShaderTree, TagMask, TagType,
};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// The imported Render tree and which layer each Modo item became (render
/// passes name material channels through it, #1012).
pub(super) struct Shaders {
    pub(super) tree: ShaderTree,
    /// Modo reference ID → layer id.
    pub(super) nodes: BTreeMap<u32, u64>,
}

pub(super) fn build(
    items: &BTreeMap<u32, RawItem>,
    report: &mut Report,
    c: &mut Control<'_>,
) -> Result<Option<Shaders>> {
    let Some(render) = items
        .values()
        .filter(|item| item.kind == "polyRender")
        .min_by_key(|item| item.order)
    else {
        return Ok(None);
    };

    let mut children: BTreeMap<u32, Vec<(u32, &RawItem)>> = BTreeMap::new();
    for item in items.values() {
        if let Some((_, parent, ordinal)) =
            item.links.iter().find(|(graph, _, _)| graph == "parent")
        {
            c.charge(size_of::<(u32, &RawItem)>() * 4)?;
            children.entry(*parent).or_default().push((*ordinal, item));
        }
    }
    // Stack order is the reverse of the tree's top-to-bottom display order.
    for siblings in children.values_mut() {
        siblings.sort_unstable_by_key(|(ordinal, item)| (*ordinal, Reverse(item.order)));
    }

    let mut tree = ShaderTree::default();
    let defaults = std::mem::take(&mut tree.nodes);
    let mut pending: Vec<_> = children
        .remove(&render.id)
        .unwrap_or_default()
        .into_iter()
        .map(|(_, item)| (None, item))
        .collect();
    let mut converted_materials = 0;
    let mut notes = BTreeSet::new();
    let mut nodes = BTreeMap::new();
    while let Some((parent, item)) = pending.pop() {
        c.check("scene materials")?;
        if item.id == render.id {
            continue;
        }
        let id = tree.next_id;
        let mut layer_notes = Vec::new();
        let Some(node) = convert(item, id, parent, items, &mut layer_notes, c)? else {
            report.omit(format!("{} layers from the Render tree", item.kind));
            continue;
        };
        if matches!(node.kind, NodeKind::Group(_)) {
            pending.extend(
                children
                    .remove(&item.id)
                    .into_iter()
                    .flatten()
                    .map(|(_, child)| (Some(id), child)),
            );
        }
        notes.extend(layer_notes.into_iter().map(|(_, note)| note));
        converted_materials += usize::from(matches!(node.kind, NodeKind::Material(_)));
        if matches!(node.kind, NodeKind::RenderOutput(_))
            && let Some(settings) = super::render_settings_import::output(item)
        {
            tree.outputs.insert(id, settings);
        }
        tree.nodes.push(node);
        nodes.insert(item.id, id);
        tree.next_id += 1;
    }
    if converted_materials == 0 {
        return Ok(None);
    }

    // A scene may have none of the supported outputs or no explicit base
    // layer. Keep the native defaults for the roles absent from the file.
    for node in defaults.into_iter().rev() {
        if !tree
            .children(None)
            .any(|imported| same_role(&imported.kind, &node.kind))
        {
            if matches!(node.kind, NodeKind::Material(_)) {
                tree.nodes.push(node);
            } else {
                tree.nodes.insert(0, node);
            }
        }
    }
    tree.validate()
        .map_err(|detail| Error::new("invalid_candidate", 0, &detail))?;
    report.notes.push(format!(
        "{converted_materials} static material layers imported into the Shader Tree"
    ));
    report.notes.extend(notes);
    Ok(Some(Shaders { tree, nodes }))
}

/// One Render-tree item as a layer (`None`: a kind Operandi doesn't
/// import). Render passes rebuild a material with a pass's values.
pub(super) fn convert(
    item: &RawItem,
    id: u64,
    parent: Option<u64>,
    items: &BTreeMap<u32, RawItem>,
    notes: &mut Vec<(bool, String)>,
    c: &mut Control<'_>,
) -> Result<Option<Node>> {
    if !matches!(
        item.kind.as_str(),
        "mask" | "defaultShader" | "renderOutput"
    ) && !MATERIAL_TYPES.contains(&item.kind.as_str())
    {
        return Ok(None);
    }
    let name = item
        .visible_name
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .or_else(|| (!item.name.trim().is_empty()).then_some(item.name.as_str()))
        .unwrap_or(&item.kind);
    // A malformed label must not make geometry from an otherwise readable scene fail.
    let name = if name.len() > 1024 || name.chars().any(char::is_control) {
        &item.kind
    } else {
        name
    };
    c.charge(size_of::<Node>() + name.len() + size_of::<crate::shader_tree::MaterialChannels>())?;
    let mut channels = BTreeMap::new();
    for (key, value) in &item.channels {
        let text_bytes = match value {
            Value::Number(_) => 0,
            Value::Text(text) => text.len(),
        };
        c.charge(3 * size_of::<(String, super::Value)>() + key.len() + text_bytes)?;
        let value = match value {
            Value::Number(n) => super::Value::Float(*n),
            Value::Text(text) => super::Value::Text(text.clone()),
        };
        channels.insert(key.clone(), value);
    }
    let source = PresetItem {
        kind: item.kind.clone(),
        channels,
        ..Default::default()
    };
    let kind = match item.kind.as_str() {
        "mask" => {
            let Some(mask) = group_mask(item, items, &source) else {
                return Ok(None);
            };
            NodeKind::Group(mask)
        }
        kind if MATERIAL_TYPES.contains(&kind) => {
            NodeKind::Material(Box::new(material_channels(&source, notes)))
        }
        "defaultShader" => {
            NodeKind::Shader(super::shader_settings_import::shader(item).unwrap_or_default())
        }
        "renderOutput" => match text(item, "effect") {
            Some("shade.color") => NodeKind::RenderOutput(OutputEffect::FinalColor),
            Some("shade.alpha") => NodeKind::RenderOutput(OutputEffect::Alpha),
            _ => return Ok(None),
        },
        _ => return Ok(None),
    };
    let mut layer = layer_of(&source);
    layer.blend = blend_mode(&source).unwrap_or_default();
    Ok(Some(Node {
        id,
        parent,
        name: name.into(),
        layer,
        kind,
        extras: Default::default(),
    }))
}

fn group_mask(
    item: &RawItem,
    items: &BTreeMap<u32, RawItem>,
    source: &PresetItem,
) -> Option<GroupMask> {
    let tag_type = match text(item, "ptyp") {
        None | Some("" | "Material") => TagType::Material,
        Some("Part") => TagType::Part,
        // The modern geometry reader does not import PTAG PICK yet.
        _ => return None,
    };
    let tag = match text(item, "ptag").filter(|tag| !tag.trim().is_empty()) {
        Some(tag) => TagMask::Name(tag.to_owned()),
        None => TagMask::All,
    };
    let item = match item.link("shadeLoc") {
        Some(id)
            if items
                .get(&id)
                .is_some_and(|item| matches!(item.kind.as_str(), "mesh" | "meshInst")) =>
        {
            ItemMask::Item(u64::from(id) + 1)
        }
        Some(_) => return None,
        None => ItemMask::All,
    };
    Some(GroupMask {
        item,
        tag_type,
        tag,
        apply_to_instances: flag(source, "instApply", true),
        scale: GroupScale {
            uv: flag(source, "scaleUV", true),
            size: flag(source, "scaleSize", true),
            bump_amplitude: flag(source, "scaleBump", true),
            absorption_distance: flag(source, "scaleADist", true),
            displacement_distance: flag(source, "scaleDDist", true),
            subsurface_distance: flag(source, "scaleSDist", true),
            scale: num(source, "scaleGroup", 1.).max(0.),
        },
        ..Default::default()
    })
}

fn same_role(a: &NodeKind, b: &NodeKind) -> bool {
    match (a, b) {
        (NodeKind::Material(_), NodeKind::Material(_))
        | (NodeKind::Shader(_), NodeKind::Shader(_)) => true,
        (NodeKind::RenderOutput(a), NodeKind::RenderOutput(b)) => a == b,
        _ => false,
    }
}
