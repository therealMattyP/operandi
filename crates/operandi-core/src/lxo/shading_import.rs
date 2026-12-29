//! Static surface materials and texture layers in the scene's Render tree
//! (LSS-01..08, LSS-10, LSS-11). `texture_import.rs` converts the textures.
use super::phase1::{Extras, RawItem, text};
use super::preset_items::PresetItem;
use super::texture_import::{self, Made, Source, is_texture, preset_item};
use super::{Control, Error, Report, Result};
use crate::gradient::GradientInput;
use crate::preset::lxp::{
    MATERIAL_TYPES, Target, blend_mode, driver_input, flag, layer_of, material_channels, num,
    target,
};
use crate::shader_tree::{
    GroupMask, GroupScale, ItemMask, Node, NodeKind, OutputEffect, ShaderTree, TagMask, TagType,
    TextureEffect, TextureLayer, TextureSource,
};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// The imported Render tree and which layer each Modo item became (render
/// passes name material channels through it, #1012).
pub(super) struct Shaders {
    pub(super) tree: ShaderTree,
    /// Modo reference ID → layer id.
    pub(super) nodes: BTreeMap<u32, u64>,
    /// What the texture layers were made from, and their pictures and
    /// locators, for `texture_import::place`.
    pub(super) source: Source,
    pub(super) made: Made,
}

type Children<'a> = BTreeMap<u32, Vec<(u32, &'a RawItem)>>;

/// Every item's children by the `parent` links, bottom layer first (LSS-02).
fn children_of<'a>(items: &'a BTreeMap<u32, RawItem>, c: &mut Control<'_>) -> Result<Children<'a>> {
    let mut children = Children::new();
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
    Ok(children)
}

pub(super) fn build(
    items: &BTreeMap<u32, RawItem>,
    extras: &Extras,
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
    let mut children = children_of(items, c)?;
    let source = Source::new(items, extras, report, c)?;
    let mut made = Made::default();

    let mut tree = ShaderTree::default();
    let defaults = std::mem::take(&mut tree.nodes);
    let mut pending: Vec<_> = children
        .remove(&render.id)
        .unwrap_or_default()
        .into_iter()
        .map(|(_, item)| (None, item))
        .collect();
    let mut notes = BTreeSet::new();
    let mut nodes = BTreeMap::new();
    let mut lost = LostLayers::default();
    while let Some((parent, item)) = pending.pop() {
        c.check("scene materials")?;
        if item.id == render.id {
            continue;
        }
        let id = tree.next_id;
        let mut layer_notes = Vec::new();
        let mut context = Converting {
            items,
            source: &source,
            made: &mut made,
            notes: &mut layer_notes,
        };
        let node = match convert(source.settled(item), id, parent, &mut context, c)? {
            Ok(node) => node,
            Err(why) => {
                report.omit(left_out(&item.kind, &why));
                report_inside(item, &mut children, report);
                lost.left_out(parent, item);
                continue;
            }
        };
        lost.kept(parent, id);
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
        if matches!(node.kind, NodeKind::RenderOutput(_))
            && let Some(settings) = super::render_settings_import::output(item)
        {
            tree.outputs.insert(id, settings);
        }
        tree.nodes.push(node);
        nodes.insert(item.id, id);
        tree.next_id += 1;
    }
    lost.drop_dependants(&mut tree, &mut nodes, items, report);
    // Textures the walk never reached: environments, lights, the library,
    // and loose ones with no parent at all.
    let loose = items
        .values()
        .filter(|item| !item.links.iter().any(|(graph, _, _)| graph == "parent"));
    let unreached = children.values().flatten().map(|(_, item)| *item);
    for item in unreached.chain(loose) {
        if texture_import::is_picture_or_pattern(item) {
            report.omit(format!("{} layers outside the surface tree", item.kind));
        }
    }
    let count = |of: fn(&NodeKind) -> bool| tree.nodes.iter().filter(|n| of(&n.kind)).count();
    let materials = count(|kind| matches!(kind, NodeKind::Material(_)));
    if materials + count(|kind| matches!(kind, NodeKind::Texture(_))) == 0 {
        return Ok(None);
    }
    add_missing_roles(&mut tree, defaults.into_iter());
    tree.validate()
        .map_err(|detail| Error::new("invalid_candidate", 0, &detail))?;
    texture_import::report_unread(&source, &nodes, report);
    report.notes.push(format!(
        "{materials} static material layers imported into the Shader Tree"
    ));
    report.notes.extend(notes);
    Ok(Some(Shaders {
        tree,
        nodes,
        source,
        made,
    }))
}

/// A scene may have none of the supported outputs or no explicit base
/// layer. Keep the native defaults for the roles absent from the file.
fn add_missing_roles(tree: &mut ShaderTree, defaults: impl DoubleEndedIterator<Item = Node>) {
    for node in defaults.rev() {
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
}

/// The report's words for a layer that didn't come in.
pub(super) const LEFT_OUT: &str = " layers from the Render tree";
fn left_out(kind: &str, why: &str) -> String {
    if why.is_empty() {
        format!("{kind}{LEFT_OUT}")
    } else {
        format!("{kind}{LEFT_OUT} ({why})")
    }
}

/// Counts everything inside a group (or other item) that was left out.
fn report_inside(item: &RawItem, children: &mut Children<'_>, report: &mut Report) {
    let mut inside = vec![item.id];
    while let Some(id) = inside.pop() {
        for (_, child) in children.remove(&id).into_iter().flatten() {
            report.omit(left_out(&child.kind, "inside a layer that was left out"));
            inside.push(child.id);
        }
    }
}

/// One place in a list of siblings.
enum Slot {
    Kept(u64),
    /// Left out; the gradient input it fed, if it was a driver.
    Lost(Option<GradientInput>),
}

/// The layers of each parent, top first, with the ones left out. A layer
/// that works on its neighbour must not work on another one instead when
/// that neighbour didn't come in.
#[derive(Default)]
struct LostLayers {
    slots: BTreeMap<Option<u64>, Vec<Slot>>,
}

impl LostLayers {
    fn kept(&mut self, parent: Option<u64>, id: u64) {
        self.slots.entry(parent).or_default().push(Slot::Kept(id));
    }
    fn left_out(&mut self, parent: Option<u64>, item: &RawItem) {
        // A switched-off layer did nothing to its neighbours.
        if super::phase1::number(item, "enable") == Some(0.) {
            return;
        }
        let driver = match text(item, "effect").map(target) {
            Some(Target::To { effect, .. }) => driver_input(effect),
            _ => None,
        };
        let slots = self.slots.entry(parent).or_default();
        slots.push(Slot::Lost(driver));
    }

    /// Takes out a Layer Mask whose layer above is gone, a Process whose
    /// layer below is gone, and a Gradient whose driver is gone.
    fn drop_dependants(
        mut self,
        tree: &mut ShaderTree,
        nodes: &mut BTreeMap<u32, u64>,
        items: &BTreeMap<u32, RawItem>,
        report: &mut Report,
    ) {
        self.slots
            .retain(|_, slots| slots.iter().any(|s| matches!(s, Slot::Lost(_))));
        let mut gone = BTreeSet::new();
        for slots in self.slots.values_mut() {
            // Taking one out can strand the next.
            while let Some((at, id)) = slots.iter().enumerate().find_map(|(at, slot)| match slot {
                Slot::Kept(id) if stranded(tree, slots, at, *id) => Some((at, *id)),
                _ => None,
            }) {
                slots[at] = Slot::Lost(match tree.get(id).map(|n| &n.kind) {
                    Some(NodeKind::Texture(t)) => driver_input(t.effect),
                    _ => None,
                });
                gone.insert(id);
            }
        }
        if gone.is_empty() {
            return;
        }
        for (item, _) in nodes.iter().filter(|(_, id)| gone.contains(id)) {
            report.omit(left_out(
                &items[item].kind,
                "working on a layer that was left out",
            ));
        }
        nodes.retain(|_, id| !gone.contains(id));
        tree.nodes.retain(|n| !gone.contains(&n.id));
    }
}

/// Whether kept layer `id`, at `at` among `slots`, needs a lost one.
fn stranded(tree: &ShaderTree, slots: &[Slot], at: usize, id: u64) -> bool {
    let Some(node) = tree.get(id) else {
        return false;
    };
    let NodeKind::Texture(TextureLayer { source, effect, .. }) = &node.kind else {
        return false;
    };
    let lost = |slot: Option<&Slot>| matches!(slot, Some(Slot::Lost(_)));
    match source {
        TextureSource::Process(_) => lost(slots.get(at + 1)),
        TextureSource::Gradient(g) => slots
            .iter()
            .any(|s| matches!(s, Slot::Lost(Some(input)) if *input == g.input)),
        _ => {
            *effect == TextureEffect::LayerMask
                && lost(at.checked_sub(1).and_then(|i| slots.get(i)))
        }
    }
}

/// What converting a layer reads and adds to.
pub(super) struct Converting<'a> {
    pub(super) items: &'a BTreeMap<u32, RawItem>,
    pub(super) source: &'a Source,
    pub(super) made: &'a mut Made,
    pub(super) notes: &'a mut Vec<(bool, String)>,
}

/// The layer's name (LSS-03); its type when that can't be shown. A
/// malformed label must not make geometry from an otherwise readable scene
/// fail.
pub(super) fn layer_name(item: &RawItem) -> &str {
    let name = item
        .visible_name
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .or_else(|| (!item.name.trim().is_empty()).then_some(item.name.as_str()))
        .unwrap_or(&item.kind);
    if name.len() > 1024 || name.chars().any(char::is_control) {
        &item.kind
    } else {
        name
    }
}

/// One Render-tree item as a layer, or why it is left out (empty: a kind
/// Operandi doesn't import). Render passes rebuild a layer with a pass's
/// values.
pub(super) fn convert(
    item: &RawItem,
    id: u64,
    parent: Option<u64>,
    context: &mut Converting<'_>,
    c: &mut Control<'_>,
) -> Result<std::result::Result<Node, String>> {
    if !matches!(
        item.kind.as_str(),
        "mask" | "defaultShader" | "renderOutput"
    ) && !MATERIAL_TYPES.contains(&item.kind.as_str())
        && !is_texture(item)
    {
        return Ok(Err(String::new()));
    }
    let name = layer_name(item);
    c.charge(size_of::<Node>() + name.len() + size_of::<crate::shader_tree::MaterialChannels>())?;
    let source = preset_item(item, c)?;
    let plain = |kind| {
        let mut layer = layer_of(&source);
        layer.blend = blend_mode(&source).unwrap_or_default();
        (kind, layer)
    };
    let made = match item.kind.as_str() {
        "mask" => match group_mask(item, context.items, &source) {
            Ok(mask) => plain(NodeKind::Group(mask)),
            Err(why) => return Ok(Err(why.into())),
        },
        kind if MATERIAL_TYPES.contains(&kind) => plain(NodeKind::Material(Box::new(
            material_channels(&source, context.notes),
        ))),
        "defaultShader" => plain(NodeKind::Shader(
            super::shader_settings_import::shader(item).unwrap_or_default(),
        )),
        "renderOutput" => plain(match text(item, "effect") {
            Some("shade.color") => NodeKind::RenderOutput(OutputEffect::FinalColor),
            Some("shade.alpha") => NodeKind::RenderOutput(OutputEffect::Alpha),
            _ => return Ok(Err(String::new())),
        }),
        _ => {
            let Converting {
                source: textures,
                made,
                notes,
                ..
            } = context;
            match texture_import::convert(source, id, textures, made, notes, c) {
                Ok(made) => made,
                Err(why) => return Ok(Err(why)),
            }
        }
    };
    let (kind, layer) = made;
    Ok(Ok(Node {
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
) -> std::result::Result<GroupMask, &'static str> {
    let tag_type = match text(item, "ptyp") {
        None | Some("" | "Material") => TagType::Material,
        Some("Part") => TagType::Part,
        Some("Selection Set") => TagType::SelectionSet,
        _ => return Err("by a kind of tag Operandi doesn't have"),
    };
    let tag = match text(item, "ptag").filter(|tag| !tag.trim().is_empty()) {
        Some(tag) => TagMask::Name(tag.to_owned()),
        // A group on a set without a name covers nothing (LTL-81).
        None if tag_type == TagType::SelectionSet => TagMask::None,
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
        Some(_) => return Err("limited to an item that isn't a mesh"),
        None => ItemMask::All,
    };
    Ok(GroupMask {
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
