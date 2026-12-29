//! LXO import of render pass groups (#1012) into Operandi's Render
//! Passes (`render/render_passes.rs`).
//!
//! No spec covers this yet; the reading below is provisional (RP-Q14 in
//! docs/SPECIFICATION_QUESTIONS.md):
//!
//! - A pass group is a `group` item tagged `GTYP=render`. Groups keep
//!   their file order and shown name.
//! - Its passes are the `actionclip` items it links to (or that link to
//!   it), in link order, named by their `ACPA` tag (else their shown
//!   name). A pass's Render flag is its `enable` channel.
//! - Each pass's values are the scene-kind action layer (`ACTN`) with the
//!   pass's name; else the one layer that holds records for the pass item
//!   alone. The ID in a layer's header is the layer's place, not the
//!   pass's. Records on the pass items themselves aren't values.
//! - The group's channels are its `chanGroups` channel links (as channel
//!   sets, LCS-04/05); its items are its other item links.
//! - Item channels map the way keyed channels do
//!   (`anim_import::target`), plus `visible`. Material channels are
//!   converted by rebuilding the material with the pass's values and
//!   keeping the layer settings that change.
//! - No pass is active after import: the scene shows its base values.
use super::actions::{Layer, Record};
use super::anim_import::target;
use super::phase1::{Extras, RawItem, Value, number, scene_kind};
use super::shading_import::{self, Converting, Shaders};
use super::{Control, Report, Result};
use crate::Scene;
use crate::channels::Target;
use crate::render_passes::{
    self, AddrTarget, ChannelAddr, MAX_CHANNELS, MAX_GROUPS, MAX_NAME, MAX_PASSES, PassGroup,
    RenderPass,
};
use std::collections::{BTreeMap, BTreeSet};

/// The group tag value that marks a render pass group.
const PASS_GROUP_TYPE: &str = "render";
/// The item type of a pass.
pub(super) const PASS_KIND: &str = "actionclip";
/// The graph a group's channels are linked on (as channel sets, LCS-04).
const CHANNEL_GRAPH: &str = "chanGroups";
/// The graph a group's items are linked on (LCS-11).
const ITEM_GRAPH: &str = "itemGroups";
/// Bytes charged per planned value against the import budget.
const VALUE_COST: usize = 128;

/// What the file's pass groups become, worked out before the scene
/// conversion consumes the file's items.
#[derive(Default)]
pub(super) struct Plan {
    groups: Vec<PlannedGroup>,
    /// Pass values with no Operandi channel.
    unmapped: usize,
    /// Pass groups past [`MAX_GROUPS`].
    skipped_groups: usize,
    /// Passes with no action layer.
    passes_without_values: usize,
}

struct PlannedGroup {
    name: String,
    channels: Vec<ChannelAddr>,
    items: Vec<u64>,
    passes: Vec<PlannedPass>,
}

struct PlannedPass {
    name: String,
    render: bool,
    values: BTreeMap<ChannelAddr, String>,
}

fn oid(id: u32) -> u64 {
    u64::from(id) + 1
}

fn is_pass_group(i: &RawItem) -> bool {
    i.kind == "group" && i.tags.get("GTYP").map(String::as_str) == Some(PASS_GROUP_TYPE)
}

/// `name` cut to [`MAX_NAME`] bytes on a character boundary.
fn short(name: String) -> String {
    if name.len() <= MAX_NAME {
        return name;
    }
    let mut end = MAX_NAME;
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].to_owned()
}

/// Every pass layer, with its name. A pass that stood in for the missing
/// scene layer is read from there.
pub(super) fn pass_layers(extras: &Extras) -> Vec<(&str, &Layer)> {
    let a = &extras.actions;
    let stand_in = a
        .stand_in
        .as_deref()
        .filter(|_| !a.scene_named)
        .map(|name| (name, &a.scene));
    let listed = a.passes.iter().map(|p| (p.name.as_str(), &p.layer));
    stand_in.into_iter().chain(listed).collect()
}

/// A pass's name: its `ACPA` tag (what its layer is named), else its shown
/// name.
fn pass_name(clip: &RawItem) -> String {
    clip.tags
        .get("ACPA")
        .filter(|t| !t.trim().is_empty())
        .cloned()
        .or_else(|| clip.visible_name.clone().filter(|n| !n.trim().is_empty()))
        .unwrap_or_else(|| clip.label())
}

/// The pass's layer: the one with its name, else the only layer whose
/// records name this pass item and no other.
fn layer_of<'a>(
    items: &BTreeMap<u32, RawItem>,
    layers: &[(&str, &'a Layer)],
    clip: &RawItem,
    name: &str,
) -> Option<&'a Layer> {
    if let Some((_, l)) = layers.iter().find(|(n, _)| *n == name) {
        return Some(l);
    }
    let clips_in = |l: &Layer| -> Vec<u32> {
        l.records
            .keys()
            .copied()
            .filter(|o| items.get(o).is_some_and(|i| i.kind == PASS_KIND))
            .collect()
    };
    let mut only = layers.iter().filter(|(_, l)| clips_in(l) == [clip.id]);
    match (only.next(), only.next()) {
        (Some((_, l)), None) => Some(l),
        _ => None,
    }
}

/// The group's items of `kind`: those it links to, in link order, then
/// those that link to it, in file order.
pub(super) fn linked_items<'a>(
    items: &'a BTreeMap<u32, RawItem>,
    group: &RawItem,
    kind: &str,
) -> Vec<&'a RawItem> {
    let mut linked: Vec<(u32, u32)> = group
        .links
        .iter()
        .filter(|(_, t, _)| items.get(t).is_some_and(|i| i.kind == kind))
        .map(|(_, t, ordinal)| (*ordinal, *t))
        .collect();
    linked.sort_by_key(|(ordinal, _)| *ordinal);
    let mut seen = BTreeSet::new();
    let mut out: Vec<&RawItem> = linked
        .into_iter()
        .filter(|(_, t)| seen.insert(*t))
        .filter_map(|(_, t)| items.get(&t))
        .collect();
    let mut back: Vec<&RawItem> = items
        .values()
        .filter(|i| i.kind == kind && !seen.contains(&i.id))
        .filter(|i| i.links.iter().any(|(_, t, _)| *t == group.id))
        .collect();
    back.sort_by_key(|i| i.order);
    out.extend(back);
    out
}

/// Operandi's `visible` choice for a Modo eye value.
fn visibility(modo: &str) -> Option<&'static str> {
    Some(match modo {
        "default" => "Default",
        "on" => "Yes",
        "off" => "No",
        "allOff" => "No (Hide Children)",
        _ => return None,
    })
}

/// The Operandi item channel a Modo item channel maps to.
fn item_channel(items: &BTreeMap<u32, RawItem>, modo: u32, channel: &str) -> Option<ChannelAddr> {
    if channel == "visible" {
        return items
            .get(&modo)
            .filter(|i| scene_kind(&i.kind))
            .map(|_| ChannelAddr::item(oid(modo), "visible"));
    }
    target(items, None, modo, channel).map(|k| ChannelAddr::item(k.item, &k.channel))
}

/// A record's value as the text a pass stores.
fn value_text(a: &ChannelAddr, value: &Value) -> Option<String> {
    match value {
        Value::Text(t) if a.name == "visible" => visibility(t).map(str::to_owned),
        Value::Text(t) => Some(t.clone()),
        // Shortest text that reads back to the same number.
        Value::Number(n) => Some(format!("{n}")),
    }
}

/// The layer settings that change when material `modo` is rebuilt with
/// `records`: (channel, value) pairs, in the layer's channel order.
fn material_values(
    items: &BTreeMap<u32, RawItem>,
    shaders: &Shaders,
    modo: u32,
    records: &BTreeMap<String, Record>,
    c: &mut Control<'_>,
) -> Result<Vec<(ChannelAddr, String)>> {
    let (Some(&id), Some(item)) = (shaders.nodes.get(&modo), items.get(&modo)) else {
        return Ok(Vec::new());
    };
    let Some(base) = shaders.tree.get(id) else {
        return Ok(Vec::new());
    };
    let mut patched = shaders.source.settled(item).clone();
    for (name, r) in records {
        if let Some(v) = &r.value {
            patched.channels.insert(name.clone(), v.clone());
        }
    }
    // A texture's own picture and locator stay; only the layer's settings
    // are compared.
    let mut context = Converting {
        items,
        source: &shaders.source,
        made: &mut shaders.made.clone(),
        notes: &mut Vec::new(),
    };
    let Ok(node) = shading_import::convert(&patched, id, base.parent, &mut context, c)? else {
        return Ok(Vec::new());
    };
    let before = Scene {
        shader_tree: shaders.tree.clone().into(),
        ..Default::default()
    };
    let mut after = Scene {
        shader_tree: shaders.tree.clone().into(),
        ..Default::default()
    };
    if let Some(slot) = after.shader_tree.nodes.iter_mut().find(|n| n.id == id) {
        *slot = node;
    }
    let mut out = Vec::new();
    for name in render_passes::channel_names(&before, Target::Layer(id)) {
        let a = ChannelAddr::layer(id, &name);
        let now = render_passes::read(&after, &a);
        if let Some(now) = now.filter(|now| render_passes::read(&before, &a).as_ref() != Some(now))
        {
            c.charge(VALUE_COST)?;
            out.push((a, now));
        }
    }
    Ok(out)
}

/// One pass's values: item channels the group carries, and the material
/// settings it changes (which join the group's channels).
fn pass_values(
    items: &BTreeMap<u32, RawItem>,
    shaders: Option<&Shaders>,
    layer: &Layer,
    group: &mut PlannedGroup,
    unmapped: &mut usize,
    c: &mut Control<'_>,
) -> Result<BTreeMap<ChannelAddr, String>> {
    let carried: BTreeSet<ChannelAddr> = group.channels.iter().cloned().collect();
    let mut values = BTreeMap::new();
    for (&modo, records) in &layer.records {
        if items.get(&modo).is_some_and(|i| i.kind == PASS_KIND) {
            continue;
        }
        if let Some(s) = shaders.filter(|s| s.nodes.contains_key(&modo)) {
            for (a, v) in material_values(items, s, modo, records, c)? {
                if !group.channels.contains(&a) {
                    group.channels.push(a.clone());
                }
                values.insert(a, v);
            }
            continue;
        }
        for (name, r) in records {
            let Some(v) = &r.value else { continue };
            let Some(a) = item_channel(items, modo, name) else {
                *unmapped += 1;
                continue;
            };
            // A pass applies only the channels its group carries.
            if !carried.contains(&a) {
                continue;
            }
            match value_text(&a, v) {
                Some(t) => {
                    c.charge(VALUE_COST)?;
                    values.insert(a, t);
                }
                None => *unmapped += 1,
            }
        }
    }
    Ok(values)
}

/// The group's carried item channels, in link order, and its items.
fn group_members(
    items: &BTreeMap<u32, RawItem>,
    extras: &Extras,
    raw: &RawItem,
    unmapped: &mut usize,
) -> (Vec<ChannelAddr>, Vec<u64>) {
    let mut links: Vec<_> = extras
        .clinks
        .iter()
        .filter(|l| l.from == raw.id && l.graph == CHANNEL_GRAPH)
        .collect();
    // A stable sort: ties (or a missing position) keep file order.
    links.sort_by_key(|l| l.order.unwrap_or(u32::MAX));
    let mut channels = Vec::new();
    for l in links {
        match item_channel(items, l.to, &l.to_channel) {
            Some(a) if !channels.contains(&a) => channels.push(a),
            Some(_) => {}
            // Material channels join from the passes' values instead.
            None if items.get(&l.to).is_some_and(|i| !scene_kind(&i.kind)) => {}
            None => *unmapped += 1,
        }
    }
    let members = raw
        .links
        .iter()
        .filter(|(g, t, _)| g == ITEM_GRAPH && items.get(t).is_some_and(|i| scene_kind(&i.kind)))
        .map(|(_, t, _)| oid(*t))
        .collect();
    (channels, members)
}

/// Works out the file's pass groups; takes the pass layers out of
/// `extras` once read.
pub(super) fn plan(
    items: &BTreeMap<u32, RawItem>,
    extras: &mut Extras,
    shaders: Option<&Shaders>,
    c: &mut Control<'_>,
) -> Result<Plan> {
    let mut plan = Plan::default();
    let mut found: Vec<&RawItem> = items.values().filter(|i| is_pass_group(i)).collect();
    found.sort_by_key(|i| i.order);
    if found.len() > MAX_GROUPS {
        plan.skipped_groups = found.len() - MAX_GROUPS;
        found.truncate(MAX_GROUPS);
    }
    {
        let layers = pass_layers(extras);
        for raw in found {
            c.check("render passes")?;
            let (channels, members) = group_members(items, extras, raw, &mut plan.unmapped);
            let mut group = PlannedGroup {
                name: short(raw.label()),
                channels,
                items: members,
                passes: Vec::new(),
            };
            for clip in linked_items(items, raw, PASS_KIND)
                .into_iter()
                .take(MAX_PASSES)
            {
                let label = pass_name(clip);
                let layer = layer_of(items, &layers, clip, &label);
                let values = match layer {
                    Some(l) => pass_values(items, shaders, l, &mut group, &mut plan.unmapped, c)?,
                    None => {
                        plan.passes_without_values += 1;
                        BTreeMap::new()
                    }
                };
                group.passes.push(PlannedPass {
                    name: short(label),
                    render: number(clip, "enable").is_none_or(|n| n != 0.),
                    values,
                });
            }
            plan.groups.push(group);
        }
    }
    // The layers are read; the scene conversion needs them only for actors.
    if !items.values().any(super::actor_import::is_actor) {
        extras.actions.passes.clear();
    }
    Ok(plan)
}

/// Whether `value` is one channel `a` of `scene` takes.
fn takes(scene: &Scene, a: &ChannelAddr, value: &str) -> bool {
    let target = a.channel_target();
    if crate::channels::command_for(scene, target, &a.name, value).is_ok() {
        return true;
    }
    // Transform channels live in the animation layer and take numbers.
    matches!(a.target, AddrTarget::Item(_))
        && value.trim().parse::<f64>().is_ok_and(f64::is_finite)
        && render_passes::read(scene, a).is_some()
}

/// Adds the planned pass groups to the imported scene, dropping channels
/// and values the scene has no place for.
pub(super) fn apply(scene: &mut Scene, plan: Plan, report: &mut Report) {
    let mut dropped = plan.unmapped;
    let (mut groups, mut passes) = (0, 0);
    for g in plan.groups {
        let mut channels: Vec<ChannelAddr> = g
            .channels
            .into_iter()
            .filter(|a| render_passes::carriable(scene, a))
            .collect();
        channels.truncate(MAX_CHANNELS);
        let kept: BTreeSet<&ChannelAddr> = channels.iter().collect();
        let mut out = Vec::new();
        for p in g.passes {
            let total = p.values.len();
            let values: BTreeMap<ChannelAddr, String> = p
                .values
                .into_iter()
                .filter(|(a, v)| kept.contains(a) && takes(scene, a, v))
                .collect();
            dropped += total - values.len();
            let id = scene.next_id;
            scene.next_id += 1;
            out.push(RenderPass {
                id,
                name: p.name,
                render: p.render,
                values,
            });
        }
        passes += out.len();
        let id = scene.next_id;
        scene.next_id += 1;
        let items = g
            .items
            .into_iter()
            .filter(|i| scene.item(*i).is_some())
            .collect();
        scene.render_passes.groups.push(PassGroup {
            id,
            name: g.name,
            channels,
            items,
            passes: out,
            active: None,
            base: BTreeMap::new(),
            output: false,
        });
        groups += 1;
    }
    if groups == 0 {
        return;
    }
    scene.render_passes.current = scene.render_passes.groups.first().map(|g| g.id);
    report.notes.push(format!(
        "{groups} render pass groups imported with {passes} passes"
    ));
    for (what, n) in [
        (
            "render pass values with no Operandi channel not imported",
            dropped,
        ),
        (
            "render pass groups past the limit not imported",
            plan.skipped_groups,
        ),
        (
            "render passes with no stored values (imported empty)",
            plan.passes_without_values,
        ),
    ] {
        if n > 0 {
            report.omissions.insert(what.into(), n);
        }
    }
}
