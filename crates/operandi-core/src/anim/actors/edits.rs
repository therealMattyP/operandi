//! The edits of actors and actions, each one undo step (AA-51). What plays
//! changes only through `play::change`.
use super::driven::{copy_drivers, drop_drivers};
use super::onion::{copy_markers, drop_markers};
use super::{Action, Actor, Actors, Held, MAX_NAME, change, keep_edits, play_actions};
use crate::anim_curve::PlayAs;
use crate::animation::{self, ChannelKey};
use crate::time_tick::Tick;
use crate::{Editor, Result, Scene};
use std::collections::{BTreeMap, BTreeSet};

/// `name` without spaces around it, checked.
pub(super) fn checked(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give a name".into());
    }
    if name.len() > MAX_NAME {
        return Err(format!("A name is at most {MAX_NAME} bytes"));
    }
    Ok(name)
}

/// `base`, or `base (2)`, `base (3)`... when `used` has it (AA-29).
pub(super) fn free_name(base: &str, used: impl Fn(&str) -> bool) -> String {
    let numbered = (2..).map(|n| format!("{base} ({n})"));
    let mut names = std::iter::once(base.to_owned()).chain(numbered);
    names.find(|n| !used(n)).unwrap_or_else(|| base.to_owned())
}

impl Scene {
    /// The next id of the scene's counter, taken.
    pub(super) fn take_id(&mut self) -> Result<u64> {
        if self.next_id >= u64::MAX - 1 {
            return Err("Scene item/identity budget exhausted".into());
        }
        let id = self.next_id;
        self.next_id += 1;
        Ok(id)
    }

    /// The actor called `id`, or the current one.
    pub fn actor_or_current(&self, id: Option<u64>) -> Result<&Actor> {
        let actors = &self.animation.actors;
        match id {
            Some(id) => actors.actor(id).ok_or_else(|| format!("No actor {id}")),
            None => actors
                .current_actor()
                .ok_or_else(|| "No current actor: make one, or select an item of one".into()),
        }
    }

    /// The action called `id`, or the current actor's active one.
    pub fn action_or_active(&self, id: Option<u64>) -> Result<(&Actor, &Action)> {
        let actors = &self.animation.actors;
        if let Some(id) = id {
            return actors
                .find_action(id)
                .ok_or_else(|| format!("No action {id}"));
        }
        let actor = self.actor_or_current(None)?;
        let action = actor.active_action();
        action
            .map(|a| (actor, a))
            .ok_or_else(|| format!("{} has no active action", actor.name))
    }

    /// AA-21: takes the scene-level keys of `actor`'s channels, active
    /// actions or not. They sit at their setup values afterwards.
    fn take_scene_keys(&mut self, actor: &Actor) -> Vec<(ChannelKey, Held)> {
        let mut out = Vec::new();
        let anim = &self.animation;
        let parked: Vec<ChannelKey> = anim.actors.parked.keys().cloned().collect();
        for key in parked.into_iter().filter(|k| actor.has(k)) {
            let parked = &mut self.animation.actors.parked;
            if let Some(c) = parked.remove(&key).filter(|c| !c.is_empty()) {
                out.push((key, Held::Keys(c)));
            }
        }
        // A channel an action still plays isn't the scene level's.
        let held: BTreeSet<ChannelKey> = {
            let list = &self.animation.actors.list;
            let active = list.iter().filter_map(|a| a.active_action());
            active.flat_map(|a| a.values.keys().cloned()).collect()
        };
        let keyed: Vec<ChannelKey> = self
            .animation
            .channels
            .iter()
            .filter(|(k, c)| !c.curve.is_empty() && actor.has(k) && !held.contains(k))
            .map(|(k, _)| k.clone())
            .collect();
        for key in keyed {
            if let Some(c) = self.animation.channels.remove(&key) {
                // A channel whose item went away has no field to write.
                let _ = animation::write(self, &key, c.rest);
                out.push((key, Held::Keys(c.curve)));
            }
        }
        out
    }
}

impl Scene {
    /// AA-32: each item under `from`'s root with the one in the same place
    /// under `to`'s, going down child by child in list order. Every child
    /// counts, a member or not.
    fn matching_items(&self, from: &Actor, to: &Actor) -> Result<BTreeMap<u64, u64>> {
        let mut children: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for item in &self.items {
            if let Some(p) = item.parent {
                children.entry(p).or_default().push(item.id);
            }
        }
        let root = |actor: &Actor| {
            let member = |id: &u64| actor.items.contains(id);
            let mut top = self.items.iter().filter(|i| member(&i.id));
            top.find(|i| !i.parent.is_some_and(|p| member(&p)))
                .map(|i| i.id)
                .ok_or_else(|| format!("{} has no items to match", actor.name))
        };
        let mut pairs = BTreeMap::new();
        let mut open = vec![(root(from)?, root(to)?)];
        while let Some((a, b)) = open.pop() {
            let none = Vec::new();
            let (x, y) = (
                children.get(&a).unwrap_or(&none),
                children.get(&b).unwrap_or(&none),
            );
            if x.len() != y.len() {
                let name = |id| self.item(id).map_or("?", |i| i.name.as_str());
                return Err(format!(
                    "The two hierarchies differ: {} has {} children, {} has {}",
                    name(a),
                    x.len(),
                    name(b),
                    y.len()
                ));
            }
            pairs.insert(a, b);
            open.extend(x.iter().copied().zip(y.iter().copied()));
        }
        Ok(pairs)
    }
}

impl Actors {
    pub(super) fn free_actor_name(&self, base: &str, but: Option<u64>) -> String {
        let used = |n: &str| self.list.iter().any(|a| Some(a.id) != but && a.name == n);
        free_name(base, used)
    }
}

impl Actor {
    fn free_action_name(&self, base: &str, but: Option<u64>) -> String {
        let used = |n: &str| {
            self.actions
                .iter()
                .any(|a| Some(a.id) != but && a.name == n)
        };
        free_name(base, used)
    }
}

impl Editor {
    /// One undo step on the actors; none when nothing changed.
    pub(super) fn actor_step<R: Default>(
        &mut self,
        label: &str,
        edit: impl FnOnce(&mut Scene) -> Result<R>,
    ) -> Result<R> {
        let mut out = R::default();
        self.anim_step(label, |e| {
            let before = e.scene.clone();
            out = edit(&mut e.scene)?;
            let was = &before.animation.actors.list;
            let mut playing = e
                .scene
                .animation
                .actors
                .list
                .iter()
                .filter_map(|a| a.active);
            let entered = playing.find(|id| was.iter().all(|a| a.active != Some(*id)));
            e.fit_to_action(entered);
            Ok(e.scene != before)
        })?;
        Ok(out)
    }

    /// AA-01: a new actor of `items` and `channels` becomes the current
    /// one, with no actions. What plays stays.
    pub fn new_actor(&mut self, name: &str, items: &[u64], channels: &[ChannelKey]) -> Result<u64> {
        let name = checked(name)?.to_owned();
        self.check_members(items, channels)?;
        self.actor_step("New Actor", |s| {
            let id = s.take_id()?;
            let actors = &mut s.animation.actors;
            let name = actors.free_actor_name(&name, None);
            actors.list.push(Actor {
                id,
                name,
                items: items.iter().copied().collect(),
                channels: channels.iter().cloned().collect(),
                actions: Vec::new(),
                active: None,
                poses: Vec::new(),
                active_pose: None,
                driving_off: false,
                onion: None,
            });
            actors.current = Some(id);
            Ok(id)
        })
    }

    fn check_members(&self, items: &[u64], channels: &[ChannelKey]) -> Result<()> {
        if let Some(id) = items.iter().find(|id| self.scene.item(**id).is_none()) {
            return Err(format!("No item {id}"));
        }
        let keyable = |k: &&ChannelKey| animation::keyable(&self.scene, k.item, &k.channel);
        match channels.iter().find(|k| !keyable(k)) {
            Some(k) => Err(animation::cannot_key(&self.scene, k)),
            None => Ok(()),
        }
    }

    /// AA-07: the actor and its actions go; its items stay, at their scene
    /// or setup values.
    pub fn delete_actor(&mut self, id: u64) -> Result<()> {
        let actor = self.scene.actor_or_current(Some(id))?;
        let actions: Vec<u64> = actor.actions.iter().map(|a| a.id).collect();
        self.actor_step("Delete Actor", |s| {
            change(s, |actors| {
                actors.list.retain(|a| a.id != id);
                if actors.current == Some(id) {
                    actors.current = None;
                }
                Ok(())
            })?;
            drop_drivers(s, &actions);
            drop_markers(s, &[&[id][..], &actions].concat());
            Ok(())
        })
    }

    pub fn rename_actor(&mut self, id: u64, name: &str) -> Result<()> {
        let name = checked(name)?.to_owned();
        self.actor_step("Rename Actor", |s| {
            let actors = &mut s.animation.actors;
            let name = actors.free_actor_name(&name, Some(id));
            actors.actor_mut(id)?.name = name;
            Ok(())
        })
    }

    /// AA-05: picks the actor the panel shows and edits go to.
    pub fn set_current_actor(&mut self, id: Option<u64>) -> Result<()> {
        if let Some(id) = id {
            self.scene.actor_or_current(Some(id))?;
        }
        self.actor_step("Current Actor", |s| {
            s.animation.actors.current = id;
            Ok(())
        })
    }

    /// AA-03.
    pub fn add_to_actor(&mut self, id: u64, items: &[u64], channels: &[ChannelKey]) -> Result<()> {
        self.check_members(items, channels)?;
        self.actor_step("Add to Actor", |s| {
            // An override layer that plays takes the new members in at once.
            change(s, |actors| {
                let actor = actors.actor_mut(id)?;
                actor.items.extend(items);
                actor.channels.extend(channels.iter().cloned());
                Ok(())
            })
        })
    }

    /// AA-03, AA-06, PO-10: what leaves loses its values in every action
    /// and pose of the actor.
    pub fn remove_from_actor(
        &mut self,
        id: u64,
        items: &[u64],
        channels: &[ChannelKey],
    ) -> Result<()> {
        self.actor_step("Remove From Actor", |s| {
            change(s, |actors| {
                let actor = actors.actor_mut(id)?;
                actor.items.retain(|i| !items.contains(i));
                actor.channels.retain(|k| !channels.contains(k));
                let (items, channels) = (actor.items.clone(), actor.channels.clone());
                for action in &mut actor.actions {
                    let stays = |k: &ChannelKey| items.contains(&k.item) || channels.contains(k);
                    action.forget(|k| !stays(k));
                }
                for pose in &mut actor.poses {
                    let stays = |k: &ChannelKey| items.contains(&k.item) || channels.contains(k);
                    pose.values.retain(|k, _| stays(k));
                }
                Ok(())
            })
        })
    }

    /// AA-20..22: a new action of the current actor, made active. With
    /// `transfer` the scene-level keys move into it; without, it is empty
    /// and they show through.
    pub fn new_action(&mut self, name: &str, transfer: bool) -> Result<u64> {
        let name = checked(name)?.to_owned();
        let actor = self.scene.actor_or_current(None)?.clone();
        self.actor_step("New Action", |s| {
            let id = s.take_id()?;
            keep_edits(s, actor.id);
            change(s, |a| {
                a.actor_mut(actor.id)?.active = None;
                Ok(())
            })?;
            let mut action = Action::new(id, actor.free_action_name(&name, None));
            if transfer {
                action.values.extend(s.take_scene_keys(&actor));
            }
            change(s, |a| {
                let actor = a.actor_mut(actor.id)?;
                actor.actions.push(action);
                actor.active = Some(id);
                Ok(())
            })?;
            Ok(id)
        })
    }

    /// Makes `action` the active one of `actor` (AA-04, AA-26); `None` is
    /// the scene level (AA-25).
    pub fn activate_action(&mut self, actor: u64, action: Option<u64>) -> Result<()> {
        let known = self.scene.actor_or_current(Some(actor))?;
        if let Some(id) = action.filter(|id| known.action(*id).is_none()) {
            return Err(format!("{} has no action {id}", known.name));
        }
        self.actor_step("Active Action", |s| {
            play_actions(s, &BTreeMap::from([(actor, action)]))
        })
    }

    pub fn rename_action(&mut self, id: u64, name: &str) -> Result<()> {
        let name = checked(name)?.to_owned();
        let (actor, _) = self.scene.action_or_active(Some(id))?;
        let name = actor.free_action_name(&name, Some(id));
        self.actor_step("Rename Action", |s| {
            s.animation.actors.action_mut(id)?.name = name;
            Ok(())
        })
    }

    /// AA-29: an independent copy, right after its source.
    pub fn duplicate_action(&mut self, id: u64, name: &str, activate: bool) -> Result<u64> {
        let name = checked(name)?.to_owned();
        let actor = self.scene.action_or_active(Some(id))?.0.id;
        self.actor_step("Duplicate Action", |s| {
            let new = s.take_id()?;
            if activate {
                keep_edits(s, actor);
            }
            let source = s.action_or_active(Some(id))?.1.clone();
            // AL-18: its layers come along, with ids of their own.
            let mut ids = Some(new);
            let mut copy = source.moved(
                Some,
                |_| true,
                || match ids.take() {
                    Some(id) => Ok(id),
                    None => s.take_id(),
                },
            )?;
            copy.driven = source.driven;
            let from = s.animation.clone();
            copy_drivers(s, &from, id, new);
            copy_markers(s, &from.markers, (id, new));
            change(s, |a| {
                let actor = a.actor_mut(actor)?;
                copy.name = actor.free_action_name(&name, None);
                let at = actor.actions.iter().position(|x| x.id == id);
                let at = at.map_or(actor.actions.len(), |i| i + 1);
                actor.actions.insert(at, copy);
                if activate {
                    actor.active = Some(new);
                }
                Ok(())
            })?;
            Ok(new)
        })
    }

    /// AA-32: a new action of `actor` with the values of `source`, another
    /// actor's action, matched by place in the two parent-child trees.
    /// [ours] Only the actor's own items get values, and a mismatch says so.
    pub fn import_action(&mut self, actor: u64, source: u64, name: Option<&str>) -> Result<u64> {
        let to = self.scene.actor_or_current(Some(actor))?;
        let (from, action) = self.scene.action_or_active(Some(source))?;
        if from.id == to.id {
            return Err("That action is already this actor's; duplicate it instead".into());
        }
        let pairs = self.scene.matching_items(from, to)?;
        let name = checked(name.unwrap_or(&action.name))?;
        let ours = |key: &ChannelKey| to.has(key) && animation::read(&self.scene, key).is_some();
        // The layers come along; every id is given again in the step.
        let mut place = 0;
        let mut new = action.moved(
            |id| pairs.get(&id).copied(),
            ours,
            || {
                place += 1;
                Ok::<_, String>(place)
            },
        )?;
        new.name = to.free_action_name(name, None);
        if new.values.is_empty() {
            return Err(format!(
                "{} has nothing for {}'s items",
                action.name, to.name
            ));
        }
        self.actor_step("Import Action", |s| {
            keep_edits(s, actor);
            let new = new.moved(Some, |_| true, || s.take_id())?;
            let id = new.id;
            change(s, |a| {
                let actor = a.actor_mut(actor)?;
                actor.actions.push(new);
                actor.active = Some(id);
                Ok(())
            })?;
            Ok(id)
        })
    }

    /// AA-29: every key and value of the action goes; the action stays.
    pub fn clear_action(&mut self, id: u64) -> Result<()> {
        self.edit_action("Clear Action", id, |a| {
            // AL-24: its layers go too.
            *a = Action {
                interpolation: a.interpolation,
                driven: a.driven,
                ..Action::new(a.id, std::mem::take(&mut a.name))
            };
        })
    }

    /// AA-29: afterwards its actor has no active action, when it was it.
    pub fn delete_action(&mut self, id: u64) -> Result<()> {
        let (actor, _) = self.scene.action_or_active(Some(id))?;
        let actor = actor.id;
        self.actor_step("Delete Action", |s| {
            change(s, |a| {
                let actor = a.actor_mut(actor)?;
                actor.actions.retain(|x| x.id != id);
                actor.active = actor.active.filter(|x| *x != id);
                Ok(())
            })?;
            drop_drivers(s, &[id]);
            drop_markers(s, &[id]);
            Ok(())
        })
    }

    /// AA-29: how the whole action plays between keys. The keys keep their
    /// own slopes, so Curve brings the original back exactly.
    pub fn set_action_interpolation(&mut self, id: u64, to: PlayAs) -> Result<()> {
        self.edit_action("Action Interpolation", id, |a| a.interpolation = to)
    }

    /// AA-31: every key of the action moves `by` in time, and its layers'
    /// keys with them so they stay in step ([ours], AL-23).
    pub fn offset_action(&mut self, id: u64, by: Tick) -> Result<()> {
        self.edit_action("Offset Action", id, |a| {
            for held in a.maps_mut().flat_map(|m| m.values_mut()) {
                if let Held::Keys(c) = held {
                    for key in &mut c.keys {
                        key.time = key.time + by;
                    }
                }
            }
        })
    }

    fn edit_action(&mut self, label: &str, id: u64, edit: impl FnOnce(&mut Action)) -> Result<()> {
        self.actor_step(label, |s| {
            change(s, |a| {
                edit(a.action_mut(id)?);
                Ok(())
            })
        })
    }

    /// AA-30: the current range becomes the action's keys', when Auto Fit
    /// is on and it has some.
    fn fit_to_action(&mut self, action: Option<u64>) {
        if !self.action_auto_fit {
            return;
        }
        let actors = &self.scene.animation.actors;
        let range = action
            .and_then(|id| actors.find_action(id))
            .and_then(|(_, a)| a.key_range())
            .filter(|(a, b)| a < b);
        if range.is_some() {
            self.scene.animation.settings.current_range = range;
        }
    }

    /// AA-11: a key at the key time on every channel of the actor that has
    /// keys, whatever is selected. With a layer active the keys go into the
    /// layer (AL-24).
    pub fn key_actor(&mut self, id: u64) -> Result<usize> {
        let keys = self.actor_keyed_channels(id)?;
        if keys.is_empty() {
            return Err("The actor has no keys yet; key a channel first".into());
        }
        self.key_channels(&keys, "Key Actor")
    }

    /// AA-03: the actor's channels that have keys now. In a layer: those it
    /// keys, and those keyed below that it doesn't hold yet (AL-24).
    pub fn actor_keyed_channels(&self, id: u64) -> Result<Vec<ChannelKey>> {
        let actor = self.scene.actor_or_current(Some(id))?;
        let layer = actor
            .active_action()
            .and_then(|a| Some((a, a.edited_layer()?)));
        let below = |k: &ChannelKey| {
            layer.is_some_and(|(action, layer)| {
                let keyed = action.values.get(k).and_then(super::Held::curve);
                keyed.is_some() && !layer.values.contains_key(k) && layer.covers(k)
            })
        };
        let channels = self.scene.animation.channels.iter();
        Ok(channels
            .filter(|(k, c)| actor.has(k) && (c.curve.has_keys() || below(k)))
            .map(|(k, _)| k.clone())
            .collect())
    }
}
