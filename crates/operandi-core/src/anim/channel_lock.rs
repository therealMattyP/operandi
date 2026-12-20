//! Locked channels (Channels list CHL-84, CHL-97): a lock makes a channel
//! read-only. The scene keeps the set of locked channels (saved, native
//! version 118); Lock / Unlock is one undo step. A command that sets a
//! locked channel's value is refused here, in core, so scripts, the MCP
//! bridge and every panel see the same rule (CHL-97). Reading, copying,
//! keying and deleting a channel's animation stay allowed: a lock guards
//! the value, as in the reference.
use crate::animation::ChannelKey;
use crate::{Editor, Result, Scene};
use serde_json::{Map, Value};

type Args = Map<String, Value>;

/// Commands whose job is to set one named channel's value.
const SETTERS: [&str; 3] = [
    "item.channel",
    "operandi.rig.userChannelSet",
    "transform.channel",
];

impl Scene {
    /// Whether channel `name` of `item` is locked. A colour's or vector's
    /// whole-channel name matches its parts ("color" and "color.r").
    pub fn channel_locked(&self, item: u64, name: &str) -> bool {
        self.animation
            .locked
            .range(ChannelKey::new(item, "")..)
            .take_while(|k| k.item == item)
            .any(|k| {
                k.channel == name
                    || name
                        .strip_prefix(&k.channel)
                        .is_some_and(|r| r.starts_with('.'))
                    || k.channel
                        .strip_prefix(name)
                        .is_some_and(|r| r.starts_with('.'))
            })
    }

    /// Whether `key` is locked.
    pub fn is_channel_locked(&self, key: &ChannelKey) -> bool {
        self.channel_locked(key.item, &key.channel)
    }
}

/// Commands that change the value of the channels they name (`channels:`,
/// else the channel selection) by deleting keys, resetting or pasting.
const LIST_EDITS: [&str; 4] = [
    "operandi.channel.paste",
    "operandi.key.removeAnimation",
    "operandi.key.removeValue",
    "operandi.key.reset",
];

/// Refuses a setter command (`name`, `args` after name resolution) that
/// would change a locked channel (CHL-97). Reads (`value:?`) pass.
pub fn check_setter(e: &Editor, name: &str, args: &Args) -> Result<()> {
    if e.scene.animation.locked.is_empty() {
        return Ok(());
    }
    if LIST_EDITS.contains(&name) {
        let list = crate::channel_sets::channels(e, args).unwrap_or_default();
        if let Some(k) = list.iter().find(|k| e.scene.is_channel_locked(k)) {
            return Err(format!("Channel {} is locked (Unlock it first)", k.text()));
        }
        return Ok(());
    }
    if !SETTERS.contains(&name) {
        return Ok(());
    }
    if args.get("value").and_then(Value::as_str) == Some("?") || args.contains_key("layer") {
        return Ok(());
    }
    let item = match args.get("item") {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => e.scene.selection.item,
    };
    let (Some(item), Some(channel)) = (item, args.get("name").and_then(Value::as_str)) else {
        return Ok(());
    };
    if e.scene.channel_locked(item, channel) {
        return Err(format!(
            "Channel {item}:{channel} is locked (Unlock it first)"
        ));
    }
    Ok(())
}

/// `operandi.channel.lock channels:<..> [lock:true|false]`: with `lock`
/// left out it toggles: locks unless every channel is already locked.
pub fn run(e: &mut Editor, _name: &str, a: &Args) -> Result<Option<crate::Command>> {
    let list = crate::channel_sets::channels(e, a)?;
    if list.is_empty() {
        return Err("Select channels to lock (click a row's name)".into());
    }
    let lock = a
        .get("lock")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| !list.iter().all(|k| e.scene.animation.locked.contains(k)));
    let before = e.scene.clone();
    for k in list {
        if lock {
            e.scene.animation.locked.insert(k);
        } else {
            e.scene.animation.locked.remove(&k);
        }
    }
    if e.scene != before {
        e.record(
            if lock {
                "Lock Channels"
            } else {
                "Unlock Channels"
            }
            .into(),
            before,
        );
    }
    Ok(None)
}
