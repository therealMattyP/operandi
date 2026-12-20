//! Where a keyable channel's value comes from now (UIC-112, GitHub #41):
//! the state the Properties status light and `operandi.channel.state`
//! show for every keyable channel, an item's, a rig piece's or a
//! shader-tree layer's.
//!
//! Order when several apply [OP, provisional]: driven by something else
//! first (a key under it would do nothing), then the key states, then
//! driver (this channel feeds a link), then static.
use crate::animation::{self, ChannelKey};
use crate::time_tick::Tick;
use crate::{Command, Editor, Result, Scene};
use serde_json::{Map, Value, json};

type Args = Map<String, Value>;

/// A channel's state (UIC-112). `Static` is "none" or "constant": the
/// panel tells those apart by the row's default, which core doesn't know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelState {
    /// Holds one value: not keyed, driven or driving.
    Static,
    /// Has keys, none at the key time.
    Animated,
    /// Has a key at the key time (or the current time).
    Key,
    /// TK-41: edited away from its curve, not keyed yet.
    Edited,
    /// A link, constraint, modifier or node wire sets it.
    Driven,
    /// Feeds a channel link (an arrow over the light).
    Driver,
}

impl ChannelState {
    /// The name `operandi.channel.state` answers with.
    pub fn name(self) -> &'static str {
        match self {
            ChannelState::Static => "static",
            ChannelState::Animated => "animated",
            ChannelState::Key => "key",
            ChannelState::Edited => "edited",
            ChannelState::Driven => "driven",
            ChannelState::Driver => "driver",
        }
    }
}

/// Channel `k`'s state, keys looked for at `key_time` and the current
/// time.
pub fn state(scene: &Scene, k: &ChannelKey, key_time: Tick) -> ChannelState {
    let driven = match k.layer_id() {
        Some(layer) => crate::layer_channels::wired(scene, layer, &k.channel),
        None => crate::rig::driven_by(scene, k.item, &k.channel).is_some(),
    };
    if driven {
        return ChannelState::Driven;
    }
    if let Some(c) = scene
        .animation
        .channels
        .get(k)
        .filter(|c| !c.curve.is_empty())
    {
        return if animation::is_pending(scene, k) {
            ChannelState::Edited
        } else if c.curve.key_at(key_time).is_some() || c.curve.key_at(scene.time.current).is_some()
        {
            ChannelState::Key
        } else {
            ChannelState::Animated
        };
    }
    if k.layer_id().is_none() && crate::rig::drives_channel(scene, k.item, &k.channel) {
        return ChannelState::Driver;
    }
    ChannelState::Static
}

/// `operandi.channel.state`: its work is all in [`answer`].
pub fn run(_e: &mut Editor, _name: &str, _a: &Args) -> Result<Option<Command>> {
    Ok(None)
}

/// A channel's value now: a String user channel's text, else its number
/// (null when it has none).
fn value_now(s: &Scene, k: &ChannelKey) -> Value {
    match s.animation.rig.user_channel(k.item, &k.channel) {
        Some(u) if u.ty == crate::rig::UserType::String => Value::String(u.text.clone()),
        _ => json!(animation::read(s, k)),
    }
}

/// `operandi.channel.state`'s JSON: each channel with its value now,
/// whether it can hold keys, and its state.
pub fn answer(e: &Editor, name: &str, a: &Args) -> Option<Result<String>> {
    if name != "operandi.channel.state" {
        return None;
    }
    Some(query(e, a))
}

fn query(e: &Editor, a: &Args) -> Result<String> {
    let s = &e.scene;
    let text = |name: &str| {
        a.get(name)
            .map(|v| v.as_str().map_or(v.to_string(), str::to_owned))
    };
    let keys: Vec<ChannelKey> = if let Some(list) = text("channels") {
        list.split(',')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(ChannelKey::parse)
            .collect::<Result<_>>()?
    } else {
        let owner = if let Some(layer) = text("layer") {
            let id: u64 = layer
                .trim()
                .parse()
                .map_err(|_| format!("layer is a layer id, not {layer}"))?;
            crate::layer_channels::key_item(id)
        } else if let Some(item) = text("item") {
            item.trim()
                .parse()
                .map_err(|_| format!("item is an item id, not {item}"))?
        } else {
            s.selected_items()
                .first()
                .copied()
                .ok_or("Give item:, layer: or channels:, or select an item")?
        };
        if !s.owns_channels(owner) {
            return Err(match crate::layer_channels::layer_of(owner) {
                Some(id) => format!("No layer {id}"),
                None => format!("No item {owner}"),
            });
        }
        animation::keyable_channels(s, owner)
            .iter()
            .map(|n| ChannelKey::new(owner, n))
            // String user channels hold text and no keys, but scripts
            // read them here too (MCP report, 2026-12-13).
            .chain(
                s.animation
                    .rig
                    .user
                    .iter()
                    .filter(|u| u.item == owner && u.ty == crate::rig::UserType::String)
                    .map(|u| ChannelKey::new(owner, &u.name)),
            )
            .collect()
    };
    let at = e.key_time();
    let list: Vec<Value> = keys
        .iter()
        .map(|k| {
            json!({
                "channel": k.text(),
                "value": value_now(s, k),
                "keyable": animation::keyable(s, k.item, &k.channel),
                "state": state(s, k, at).name(),
            })
        })
        .collect();
    Ok(Value::Array(list).to_string())
}
