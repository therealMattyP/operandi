//! The Channels list row menu's own edits (CHL-88, CHL-91): Remove Value
//! and Select Input / Output Items. Each is a command, so the menu, keys,
//! scripts and the MCP bridge share one path (UIC-160).
use crate::animation::{self, ChannelKey};
use crate::{Command, Editor, Result};
use serde_json::{Map, Value};

type Args = Map<String, Value>;

impl Editor {
    /// CHL-88 Remove Value: deletes every key and leaves each channel
    /// static at its **first key's** value. Channels without keys stay as
    /// they are. One undo step.
    pub fn remove_value(&mut self, channels: &[ChannelKey]) -> Result<()> {
        let list = channels.to_vec();
        self.anim_step("Remove Value", move |e| {
            let mut changed = false;
            for k in &list {
                let first = e
                    .scene
                    .animation
                    .channels
                    .get(k)
                    .and_then(|c| c.curve.keys.first())
                    .map(|key| key.value);
                let Some(value) = first else { continue };
                e.scene.animation.channels.remove(k);
                animation::write(&mut e.scene, k, value)?;
                changed = true;
            }
            Ok(changed)
        })
    }
}

/// A channel's kind for Paste's compatibility rule (CHL-80): the number
/// kind and unit kind, with an enum's choice list. Two channels are
/// compatible when their kinds are equal.
pub fn channel_kind(scene: &crate::Scene, key: &ChannelKey) -> String {
    use crate::channels::{self, ChannelType, Target};
    if key.layer_id().is_some() {
        return "float".into();
    }
    if let Some((group, _)) = key.transform_part() {
        return match group {
            "pos" => "distance",
            "rot" => "angle",
            _ => "float",
        }
        .into();
    }
    if let Some(u) = scene.animation.rig.user_channel(key.item, &key.channel) {
        return match u.ty {
            crate::rig::UserType::Percentage => "percent".into(),
            crate::rig::UserType::Integer => "int".into(),
            crate::rig::UserType::Boolean => "bool".into(),
            other => format!("{other:?}").to_lowercase(),
        };
    }
    let base = key
        .channel
        .rsplit_once('.')
        .map_or(key.channel.as_str(), |(b, _)| b);
    let found = channels::find(scene, Target::Item(key.item), &key.channel)
        .or_else(|| channels::find(scene, Target::Item(key.item), base));
    match found.map(|c| c.ty) {
        Some(ChannelType::Bool) => "bool".into(),
        Some(ChannelType::Int) => "int".into(),
        Some(ChannelType::Distance) => "distance".into(),
        Some(ChannelType::Percent) => "percent".into(),
        Some(ChannelType::Angle) => "angle".into(),
        Some(ChannelType::Enum(names)) => format!("enum:{}", names.join("|")),
        _ => "float".into(),
    }
}

/// Whether `inputs` (the items that drive the channels) or the items the
/// channels drive (CHL-91).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Input,
    Output,
}

/// The items that drive (`Input`) or are driven by (`Output`) the channels
/// `keys`, from the rig's pieces and channel links: an input is a target
/// of a piece that drives the channel; an output is the controlled item of
/// a piece that reads the channel's item. Sorted, the channels' own items
/// left out. Provisional (CHL-Q): Operandi has no other driver kinds yet.
pub fn linked_items(scene: &crate::Scene, keys: &[ChannelKey], way: Direction) -> Vec<u64> {
    let mut out = std::collections::BTreeSet::new();
    for k in keys {
        match way {
            Direction::Input => {
                if let Some(p) = crate::rig::driven_by(scene, k.item, &k.channel) {
                    out.extend(p.targets.iter().copied());
                }
            }
            Direction::Output => {
                for p in &scene.animation.rig.pieces {
                    let reads_it = p.targets.contains(&k.item)
                        && p.names.get("driver").is_none_or(|d| *d == k.channel);
                    if reads_it && p.flag("enable") {
                        out.insert(p.item);
                    }
                }
            }
        }
    }
    for k in keys {
        out.remove(&k.item);
    }
    out.into_iter()
        .filter(|id| scene.item(*id).is_some())
        .collect()
}

fn channels(e: &Editor, a: &Args) -> Result<Vec<ChannelKey>> {
    let list = crate::channel_sets::channels(e, a)?;
    if list.is_empty() {
        return Err("Give channels:item:name,... or select channels first".into());
    }
    Ok(list)
}

/// `operandi.key.removeValue` and `operandi.channel.selectItems`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let list = channels(e, a)?;
    match name {
        "operandi.key.removeValue" => {
            e.remove_value(&list)?;
            Ok(None)
        }
        _ => {
            let way = match a.get("direction").and_then(Value::as_str) {
                Some("input") => Direction::Input,
                Some("output") => Direction::Output,
                _ => return Err("Give direction:input or direction:output".into()),
            };
            let ids = linked_items(&e.scene, &list, way);
            if ids.is_empty() {
                return Err(format!(
                    "No {} items for these channels",
                    if way == Direction::Input {
                        "input"
                    } else {
                        "output"
                    }
                ));
            }
            Ok(Some(Command::SelectItems(ids)))
        }
    }
}
