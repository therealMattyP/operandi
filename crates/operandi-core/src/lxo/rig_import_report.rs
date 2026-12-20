//! LXO import: the rig parts the importer leaves out on purpose but never
//! named in the import report (spec lxo-import-anim-rig-2026-11-24: what
//! isn't imported is reported, LXA-60). Each gets an omission line here,
//! so nothing about channels, modifiers or assemblies goes missing without
//! a word. Nothing in the scene changes.
//!
//! - A Math or Expression modifier input wired from a channel Operandi
//!   doesn't have (another rig item's output, an assembly's channel, or a
//!   channel with no Operandi twin) is read as the input's stored value.
//! - User channels on an item that isn't imported (an assembly, a group,
//!   a rig item) are dropped with it.
//! - Channel links to or from an assembly's channels are skipped.
use super::Report;
use super::anim_import::target;
use super::phase1::{ChannelLink, RawItem};
use crate::Scene;
use std::collections::BTreeMap;

/// Modifier kinds and the channels their inputs are wired into; the same
/// pairs `rig_import` reads (LXA-74).
const MODIFIER_INPUTS: [(&str, &[&str]); 2] = [
    ("cmMathBasic", &["input1", "input2"]),
    ("Expression", &["inputA", "inputB", "inputC", "inputD"]),
];

/// Makes the imported user channels, then reports the ones and the
/// links that were left out; one call so the import steps stay in order.
pub fn user_channels(
    scene: &mut Scene,
    items: &BTreeMap<u32, RawItem>,
    links: &[ChannelLink],
    report: &mut Report,
) {
    super::user_channels::create(scene, items, report);
    silent_drops(scene, items, links, report);
}

/// Adds the omission lines for everything above; call it after user
/// channels and items are made.
fn silent_drops(
    scene: &Scene,
    items: &BTreeMap<u32, RawItem>,
    links: &[ChannelLink],
    report: &mut Report,
) {
    for what in unread_inputs(items, links) {
        report.omit(what);
    }
    for what in dropped_user_channels(scene, items) {
        report.omit(what);
    }
    for what in assembly_links(items, links) {
        report.omit(what);
    }
}

/// Whether `kind` is a rig item: a modifier, constraint or other `cm*`.
fn rig_kind(kind: &str) -> bool {
    kind.starts_with("cm") || kind == "Expression"
}

/// One line per modifier input that is wired but read as its stored value
/// because Operandi has no channel for what drives it. Modifiers that
/// drive nothing are skipped: `rig_import` reports those already.
fn unread_inputs(items: &BTreeMap<u32, RawItem>, links: &[ChannelLink]) -> Vec<String> {
    let mut out = Vec::new();
    for m in items.values() {
        let Some((_, channels)) = MODIFIER_INPUTS.iter().find(|(k, _)| *k == m.kind) else {
            continue;
        };
        if !links
            .iter()
            .any(|l| l.from == m.id && l.from_channel == "output")
        {
            continue;
        }
        for l in links
            .iter()
            .filter(|l| l.to == m.id && channels.contains(&l.to_channel.as_str()))
        {
            if target(items, None, l.from, &l.from_channel).is_some() {
                continue;
            }
            let from = items.get(&l.from).map_or("", |i| i.kind.as_str());
            out.push(if from == "assembly" {
                "modifier inputs wired from assembly channels (read as a fixed value) not imported"
                    .to_owned()
            } else if rig_kind(from) {
                "modifier inputs wired from another rig item (read as a fixed value) not imported"
                    .to_owned()
            } else {
                "modifier inputs wired from channels Operandi doesn't have (read as a fixed value) not imported"
                    .to_owned()
            });
        }
    }
    out
}

/// One line per user channel on an item that wasn't imported.
fn dropped_user_channels(scene: &Scene, items: &BTreeMap<u32, RawItem>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items.values() {
        if item.user.is_empty() || scene.item(u64::from(item.id) + 1).is_some() {
            continue;
        }
        let on = if item.kind == "assembly" {
            "assemblies".to_owned()
        } else {
            format!("{} items", item.kind)
        };
        for _ in &item.user {
            out.push(format!("user channels on {on} not imported"));
        }
    }
    out
}

/// One line per channel link between an assembly and an ordinary item.
/// Links between an assembly and a rig item are counted with that rig
/// item (above, or by `rig_import`).
fn assembly_links(items: &BTreeMap<u32, RawItem>, links: &[ChannelLink]) -> Vec<String> {
    let kind = |id: u32| items.get(&id).map_or("", |i| i.kind.as_str());
    links
        .iter()
        .filter(|l| l.graph == "chanLinks")
        .filter(|l| kind(l.from) == "assembly" || kind(l.to) == "assembly")
        .filter(|l| !rig_kind(kind(l.from)) && !rig_kind(kind(l.to)))
        .map(|_| "channel links to or from assembly channels not imported".to_owned())
        .collect()
}
