//! One store for user channels (CHL-70, 2026-12-11). Files from before
//! the Channels panel could hold an item's "stored only" user channels
//! in its shared-tab extras (CP-U01..04). Opening such a file moves each
//! one into the rig's user channels (RG-53), the store the Properties
//! tab, the Channels panel, links and keys all use, and empties the old
//! list so the next save writes them in one place only.
use crate::Scene;
use crate::item_extras::{ChannelType, ChannelValue, UserChannel as OldChannel};
use crate::rig::{UserChannel, UserType};

/// Moves every item's old extras channels into the rig's user channels.
pub fn adopt_item_extras_channels(scene: &mut Scene) {
    let mut moved = Vec::new();
    for item in &mut scene.items {
        for old in std::mem::take(&mut item.common.extras.channels) {
            moved.push((item.id, old));
        }
    }
    for (item, old) in moved {
        let name = free_name(scene, item, &rig_name(&old.name));
        let channel = converted(item, name, &old);
        scene.animation.rig.user.push(channel);
    }
}

/// A rig channel name has no spaces, colons or commas; "Door Open"
/// becomes "Door_Open" (its old name stays the label).
fn rig_name(name: &str) -> String {
    let n: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_whitespace() || c == ':' || c == ',' {
                '_'
            } else {
                c
            }
        })
        .collect();
    if n.is_empty() { "User".into() } else { n }
}

/// `base`, or `base_2`, `base_3`... when the item already has it.
fn free_name(scene: &Scene, item: u64, base: &str) -> String {
    let taken = |n: &str| {
        crate::animation::keyable_channels(scene, item)
            .iter()
            .any(|c| c == n)
            || scene
                .animation
                .rig
                .user
                .iter()
                .any(|u| u.item == item && u.name == n)
    };
    if !taken(base) {
        return base.to_owned();
    }
    (2..)
        .map(|i| format!("{base}_{i}"))
        .find(|n| !taken(n))
        .expect("an unused name")
}

fn converted(item: u64, name: String, old: &OldChannel) -> UserChannel {
    let ty = match old.kind {
        ChannelType::Float => UserType::Float,
        ChannelType::Distance => UserType::Distance,
        ChannelType::Angle => UserType::Angle,
        ChannelType::Percent => UserType::Percentage,
        ChannelType::Integer => UserType::Integer,
        ChannelType::Boolean => UserType::Boolean,
        ChannelType::String => UserType::String,
        ChannelType::Divider => UserType::Divider,
    };
    let (default, text) = match &old.value {
        ChannelValue::Number(n) => (*n, String::new()),
        ChannelValue::Bool(b) => (f64::from(u8::from(*b)), String::new()),
        ChannelValue::Text(t) => (0.0, t.clone()),
        ChannelValue::None => (0.0, String::new()),
    };
    // The old label: its Username, else its Channel Name when that had to
    // change to become a rig name.
    let display = if !old.username.is_empty() {
        old.username.clone()
    } else if old.name != name {
        old.name.clone()
    } else {
        String::new()
    };
    UserChannel {
        item,
        name,
        display,
        ty,
        mode: "scalar".into(),
        default,
        min: old.min,
        max: old.max,
        choices: Vec::new(),
        values: Default::default(),
        text,
    }
}
