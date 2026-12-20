//! Haul column assignments (Channel Haul, CHL-181..184): which mouse button
//! and direction drives each channel when Channel Haul is on. The scene
//! keeps one explicit [`Slot`] per channel (`Animation::hauls`, saved as
//! native version 121); a selected channel with none hauls with
//! [`Slot::IMPLICIT`] and the implicit slot never overwrites an explicit
//! one (CHL-183).
//!
//! Two undoable commands, one step each (UIC-225, CHL-184):
//! `operandi.channel.haulAssign` ("Assign Hauling") and
//! `operandi.channel.haulClear` ("Clear Hauling"). Clean-up lives here too:
//! assignments go with their item or channel (prune, user-channel delete),
//! follow a user-channel rename and are copied by Duplicate (provisional,
//! OH-Q11).
use crate::animation::ChannelKey;
use crate::haul::{Axis, Button, Slot};
use crate::{Editor, Result, Scene};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

type Args = Map<String, Value>;

impl Scene {
    /// The slot `key` hauls with: its explicit assignment, else the
    /// implicit one (CHL-181).
    pub fn haul_slot(&self, key: &ChannelKey) -> Slot {
        self.animation
            .hauls
            .get(key)
            .copied()
            .unwrap_or(Slot::IMPLICIT)
    }

    /// Drops assignments whose item or channel is gone (run wherever
    /// channel sets are pruned).
    pub fn prune_hauls(&mut self) {
        if self.animation.hauls.is_empty() {
            return;
        }
        let gone: Vec<ChannelKey> = self
            .animation
            .hauls
            .keys()
            .filter(|k| crate::animation::read(self, k).is_none())
            .cloned()
            .collect();
        for k in gone {
            self.animation.hauls.remove(&k);
        }
    }

    /// Moves `old`'s assignment to `new` (a renamed user channel).
    pub(crate) fn rename_haul(&mut self, item: u64, old: &str, new: &str) {
        if let Some(slot) = self.animation.hauls.remove(&ChannelKey::new(item, old)) {
            self.animation
                .hauls
                .insert(ChannelKey::new(item, new), slot);
        }
    }

    /// Gives the item `to` a copy of every assignment on `from`
    /// (Duplicate; provisional, OH-Q11).
    pub(crate) fn copy_hauls(&mut self, from: u64, to: u64) {
        let copies: Vec<(ChannelKey, Slot)> = self
            .animation
            .hauls
            .iter()
            .filter(|(k, _)| k.item == from)
            .map(|(k, s)| (ChannelKey::new(to, &k.channel), *s))
            .collect();
        self.animation.hauls.extend(copies);
    }
}

/// The channels Channel Haul would change now, each with the slot that
/// drives it: every explicit assignment on a selected item, plus every
/// selected channel with none (implicit left / sideways, CHL-181), in
/// channel order. Locked and driven channels are not skipped here.
pub fn haul_targets(
    scene: &Scene,
    selected_channels: &BTreeSet<ChannelKey>,
    selected_items: &[u64],
) -> Vec<(ChannelKey, Slot)> {
    let mut out: BTreeMap<ChannelKey, Slot> = scene
        .animation
        .hauls
        .iter()
        .filter(|(k, _)| selected_items.contains(&k.item))
        .map(|(k, s)| (k.clone(), *s))
        .collect();
    for key in selected_channels {
        out.entry(key.clone())
            .or_insert_with(|| scene.haul_slot(key));
    }
    out.into_iter().collect()
}

/// `button:` text to a [`Button`].
fn parse_button(text: &str) -> Result<Button> {
    match text.trim().to_ascii_lowercase().as_str() {
        "left" => Ok(Button::Left),
        "middle" => Ok(Button::Middle),
        "right" => Ok(Button::Right),
        other => Err(format!("button is left, middle or right, not \"{other}\"")),
    }
}

/// `axis:` text to an [`Axis`].
fn parse_axis(text: &str) -> Result<Axis> {
    match text.trim().to_ascii_lowercase().as_str() {
        "sideways" => Ok(Axis::Sideways),
        "up" => Ok(Axis::Up),
        other => Err(format!("axis is sideways or up, not \"{other}\"")),
    }
}

fn text_arg<'a>(a: &'a Args, name: &str) -> Result<&'a str> {
    a.get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Give {name}"))
}

/// The item ids of `items:1,2,3`.
fn item_ids(a: &Args) -> Result<Vec<u64>> {
    match a.get("items") {
        Some(Value::String(s)) => s
            .split(',')
            .filter(|t| !t.trim().is_empty())
            .map(|t| {
                t.trim()
                    .parse()
                    .map_err(|_| format!("items are ids, not \"{t}\""))
            })
            .collect(),
        Some(Value::Array(v)) => v
            .iter()
            .map(|x| x.as_u64().ok_or_else(|| "items are item ids".to_string()))
            .collect(),
        Some(Value::Number(n)) => Ok(n.as_u64().into_iter().collect()),
        _ => Err("Give channels or items".into()),
    }
}

/// Records the scene change as one undo step, none when nothing changed.
fn record_if_changed(e: &mut Editor, label: &str, before: crate::Scene) {
    if e.scene != before {
        e.record(label.into(), before);
    }
}

/// `operandi.channel.haulAssign channels:<..> button:<..> axis:<..>`.
pub fn run_assign(e: &mut Editor, _name: &str, a: &Args) -> Result<Option<crate::Command>> {
    let slot = Slot {
        button: parse_button(text_arg(a, "button")?)?,
        axis: parse_axis(text_arg(a, "axis")?)?,
    };
    let list = crate::channel_sets::channels(e, a)?;
    if list.is_empty() {
        return Err("Name channels to assign hauling to".into());
    }
    let before = e.scene.clone();
    for k in list {
        e.scene.animation.hauls.insert(k, slot);
    }
    record_if_changed(e, "Assign Hauling", before);
    Ok(None)
}

/// `operandi.channel.haulClear channels:<..>` or `items:<ids>`.
pub fn run_clear(e: &mut Editor, _name: &str, a: &Args) -> Result<Option<crate::Command>> {
    let before = e.scene.clone();
    if a.contains_key("channels") {
        for k in crate::channel_sets::channels(e, a)? {
            e.scene.animation.hauls.remove(&k);
        }
    } else {
        let items = item_ids(a)?;
        e.scene
            .animation
            .hauls
            .retain(|k, _| !items.contains(&k.item));
    }
    record_if_changed(e, "Clear Hauling", before);
    Ok(None)
}
