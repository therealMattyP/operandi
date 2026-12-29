//! Loading a scene into another (File > Import, item and assembly
//! presets): the arriving items' animation and rig come with them. Key
//! curves, actors with their actions, locked channels, rig pieces, character rigs, IK settings, user
//! channels and pivots are renumbered onto the new item ids, and a scene
//! that had no keys yet takes the arriving scene's frame rate and time
//! range so the animation plays as it was made. (Mesh Stack links, a
//! skin's joints among them: meshops/step_links.rs.)
use crate::animation::{AnimChannel, ChannelKey};
use crate::rig::{Piece, UNBOUND_MODIFIER_ITEM};
use crate::rigging::rig_carry;
use crate::scene_items::new_ids::NewIds;
use crate::{Result, Scene};
use std::collections::{BTreeMap, BTreeSet};

/// `text` ("item:channel") with its item renumbered by `map`.
fn channel_text(text: &str, map: &BTreeMap<u64, u64>) -> Option<String> {
    let k = ChannelKey::parse(text).ok()?;
    map.get(&k.item)
        .map(|&id| ChannelKey::new(id, &k.channel).text())
}

/// The ids of the `pieces` that come with the items in `items`: those on
/// one of them, those on another arriving piece (a link that drives a
/// constraint's Influence), and modifiers that drive nothing yet.
fn arriving_pieces(pieces: &[Piece], items: &BTreeMap<u64, u64>) -> BTreeSet<u64> {
    let mut coming = BTreeSet::new();
    loop {
        let before = coming.len();
        for p in pieces {
            if p.item == UNBOUND_MODIFIER_ITEM
                || items.contains_key(&p.item)
                || coming.contains(&p.item)
            {
                coming.insert(p.id);
            }
        }
        if coming.len() == before {
            return coming;
        }
    }
}

/// Carries `source`'s animation for the items `ids` renumbered into
/// `scene`. `next` is the next free id.
pub(crate) fn carry(scene: &mut Scene, next: &mut u64, source: &Scene, ids: &NewIds) -> Result<()> {
    // Joints' weight maps go by the joint's name, which may have changed.
    for item in source.items.iter().filter(|i| i.is_joint()) {
        if let Some(&id) = ids.map.get(&item.id) {
            crate::skin_weights::follow_rename(scene, id, &item.name);
        }
    }
    let from = &source.animation;
    if from.channels.is_empty()
        && from.locked.is_empty()
        && from.rig.is_default()
        && from.actors.list.is_empty()
    {
        return Ok(());
    }
    let had_keys = !scene.animation.channels.is_empty();
    // Pieces that come along get new ids from the item counter.
    let mut map = ids.map.clone();
    let coming = arriving_pieces(&from.rig.pieces, ids.map);
    for p in from.rig.pieces.iter().filter(|p| coming.contains(&p.id)) {
        let start = (*next).max(scene.next_id);
        map.insert(p.id, start);
        *next = start + 1;
        scene.next_id = *next;
    }
    let all = NewIds {
        map: &map,
        whole_scene: ids.whole_scene,
    };
    for p in &from.rig.pieces {
        let Some(&id) = map.get(&p.id) else {
            continue;
        };
        let mut copy = p.clone();
        copy.id = id;
        copy.item = map.get(&p.item).copied().unwrap_or(UNBOUND_MODIFIER_ITEM);
        copy.targets = p
            .targets
            .iter()
            .filter_map(|t| map.get(t).copied())
            .collect();
        copy.refs = p
            .refs
            .iter()
            .filter_map(|(k, v)| map.get(v).map(|&n| (k.clone(), n)))
            .collect();
        copy.names.retain(|key, value| {
            if !key.starts_with("in.") {
                return true;
            }
            match channel_text(value, &map) {
                Some(t) => *value = t,
                // Broken before it got here: see `NewIds::whole_scene`.
                None => return !ids.whole_scene,
            }
            true
        });
        rig_carry::piece_names(&mut copy, &all);
        scene.animation.rig.pieces.push(copy);
    }
    rig_carry::carry(&mut scene.animation.rig, &from.rig, &all);
    let locked = from.locked.iter().filter_map(|k| {
        let id = map.get(&k.item)?;
        Some(ChannelKey::new(*id, &k.channel))
    });
    scene.animation.locked.extend(locked);
    for (k, c) in &from.channels {
        if let Some(&id) = map.get(&k.item) {
            scene.animation.channels.insert(
                ChannelKey::new(id, &k.channel),
                AnimChannel {
                    curve: c.curve.clone(),
                    rest: c.rest,
                },
            );
        }
    }
    for u in &from.rig.user {
        if let Some(&id) = map.get(&u.item) {
            let mut copy = u.clone();
            copy.item = id;
            scene.animation.rig.user.push(copy);
        }
    }
    scene.carry_actors(next, source, ids.map);
    if !had_keys && !from.channels.is_empty() {
        scene.time = source.time;
        scene.animation.settings.display = from.settings.display;
        scene.animation.settings.current_range = from.settings.current_range;
    }
    crate::animation::pose(scene, scene.time.current);
    Ok(())
}
