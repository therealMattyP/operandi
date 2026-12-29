//! Actors of copied and arriving items: a duplicate joins its source's
//! actors (AA-13), and an imported scene brings its own.
use super::driven::copy_drivers;
use super::onion::copy_markers;
use super::{Action, Actor, Pose, change};
use crate::animation::{self, ChannelKey};
use crate::{Result, Scene};
use std::collections::BTreeMap;
use std::convert::Infallible;

impl Scene {
    /// AA-13: item `to`, a copy of `from`, joins the same actors, with its
    /// own copy of the values in every action and pose (PO-10), over the same setup values.
    pub(crate) fn join_actors_of(&mut self, from: u64, to: u64) -> Result<()> {
        let actors = &self.animation.actors.list;
        let held = |a: &Actor| {
            let maps = a.actions.iter().flat_map(|x| x.maps());
            let keys = maps.flat_map(|m| m.keys());
            keys.filter(|k| k.item == from).cloned().collect::<Vec<_>>()
        };
        let keys: Vec<ChannelKey> = actors.iter().flat_map(held).collect();
        let is_in =
            |a: &Actor| a.items.contains(&from) || a.channels.iter().any(|k| k.item == from);
        if !actors.iter().any(is_in) {
            return Ok(());
        }
        for key in keys {
            if let Some(rest) = self.animation.channels.get(&key).map(|c| c.rest) {
                animation::write(self, &ChannelKey::new(to, &key.channel), rest)?;
            }
        }
        change(self, |actors| {
            for actor in &mut actors.list {
                if actor.items.contains(&from) {
                    actor.items.insert(to);
                }
                let single = actor.channels.iter().filter(|k| k.item == from);
                let copies: Vec<_> = single.map(|k| ChannelKey::new(to, &k.channel)).collect();
                actor.channels.extend(copies);
                for action in &mut actor.actions {
                    action.copy_item(from, to);
                }
                for pose in &mut actor.poses {
                    let ours = pose.values.iter().filter(|(k, _)| k.item == from);
                    let copies: Vec<(ChannelKey, f64)> = ours
                        .map(|(k, v)| (ChannelKey::new(to, &k.channel), *v))
                        .collect();
                    pose.values.extend(copies);
                }
            }
            Ok(())
        })
    }

    /// Brings the actors of the items `ids` renumbered from `source` into
    /// this scene. Their channels have arrived, playing what they played.
    pub(crate) fn carry_actors(
        &mut self,
        next: &mut u64,
        source: &Scene,
        ids: &BTreeMap<u64, u64>,
    ) {
        let from = &source.animation.actors;
        let moved = |k: &ChannelKey| Some(ChannelKey::new(*ids.get(&k.item)?, &k.channel));
        let mut new_id = |scene: &mut Scene| {
            let id = (*next).max(scene.next_id);
            *next = id + 1;
            scene.next_id = *next;
            id
        };
        for actor in &from.list {
            let items: std::collections::BTreeSet<u64> = actor
                .items
                .iter()
                .filter_map(|i| ids.get(i).copied())
                .collect();
            let channels: std::collections::BTreeSet<ChannelKey> =
                actor.channels.iter().filter_map(moved).collect();
            if items.is_empty() && channels.is_empty() {
                continue;
            }
            let id = new_id(self);
            copy_markers(self, &source.animation.markers, (actor.id, id));
            let mut active = None;
            let mut actions = Vec::with_capacity(actor.actions.len());
            for action in &actor.actions {
                let item = |id| ids.get(&id).copied();
                let new = action.moved(item, |_| true, || Ok::<_, Infallible>(new_id(self)));
                let mut new: Action = match new {
                    Ok(action) => action,
                    Err(never) => match never {},
                };
                new.driven = action.driven;
                copy_drivers(self, &source.animation, action.id, new.id);
                copy_markers(self, &source.animation.markers, (action.id, new.id));
                if actor.active == Some(action.id) {
                    active = Some(new.id);
                }
                actions.push(new);
            }
            let mut active_pose = None;
            let mut poses = Vec::with_capacity(actor.poses.len());
            for pose in &actor.poses {
                let id = new_id(self);
                if actor.active_pose == Some(pose.id) {
                    active_pose = Some(id);
                }
                let values = pose.values.iter();
                poses.push(Pose {
                    id,
                    name: pose.name.clone(),
                    values: values.filter_map(|(k, v)| Some((moved(k)?, *v))).collect(),
                });
            }
            let actors = &mut self.animation.actors;
            let name = actors.free_actor_name(&actor.name, None);
            actors.list.push(Actor {
                id,
                name,
                items,
                channels,
                actions,
                active,
                poses,
                active_pose,
                driving_off: actor.driving_off,
                onion: actor.onion.clone(),
            });
        }
        let parked = from.parked.iter();
        let parked: Vec<_> = parked
            .filter_map(|(k, c)| Some((moved(k)?, c.clone())))
            .collect();
        if !parked.is_empty() {
            self.animation.actors.parked.extend(parked);
        }
    }
}
