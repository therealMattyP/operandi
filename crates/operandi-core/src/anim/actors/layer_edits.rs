//! The edits of action layers, each one undo step (AL-19). What plays
//! changes only through `play::change`.
use super::edits::{checked, free_name};
use super::{Action, Actor, Held, Layer, Mask, change, keep_edits};
use crate::anim::curve_mix::LayerKind;
use crate::animation::ChannelKey;
use crate::{Editor, Result, Scene};
use std::collections::BTreeSet;

/// AL-05: what happens to edits outside the first mask a layer gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Masked {
    /// They join the mask.
    #[default]
    Keep,
    /// They are cleared.
    Clear,
}

/// What a layer edit acts on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chosen {
    pub items: Vec<u64>,
    pub channels: Vec<ChannelKey>,
}

impl Chosen {
    pub fn has(&self, key: &ChannelKey) -> bool {
        self.items.contains(&key.item) || self.channels.contains(key)
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.channels.is_empty()
    }
}

impl Action {
    fn free_layer_name(&self, base: &str, but: Option<u64>) -> String {
        let taken = |n: &str| self.layers.iter().any(|l| Some(l.id) != but && l.name == n);
        free_name(base, taken)
    }
    /// Where a layer goes that comes right above layer `id`.
    fn above(&self, id: Option<u64>) -> usize {
        let at = self.layers.iter().position(|l| Some(l.id) == id);
        at.map_or(self.layers.len(), |i| i + 1)
    }
}

impl Scene {
    /// The layer called `id`, or the current actor's active one.
    pub fn layer_or_active(&self, id: Option<u64>) -> Result<(&Actor, &Action, &Layer)> {
        if let Some(id) = id {
            let mut actors = self.animation.actors.list.iter();
            let found = actors.find_map(|actor| {
                let mut actions = actor.actions.iter();
                actions.find_map(|a| Some((actor, a, a.layer(id)?)))
            });
            return found.ok_or_else(|| format!("No layer {id}"));
        }
        let (actor, action) = self.action_or_active(None)?;
        let layer = action.active_layer.and_then(|id| action.layer(id));
        layer
            .map(|l| (actor, action, l))
            .ok_or_else(|| format!("{} has no layers", action.name))
    }
}

impl Editor {
    /// One undo step on action `id`. Edits waiting for a key are keyed
    /// first, in the layer they were made in, as when the action changes
    /// (AA-26).
    fn layer_step(
        &mut self,
        label: &str,
        id: u64,
        edit: impl FnOnce(&mut Action) -> Result<()>,
    ) -> Result<()> {
        let actor = self.scene.action_or_active(Some(id))?.0;
        let playing = actor.active == Some(id);
        let actor = actor.id;
        self.actor_step(label, |s| {
            if playing {
                keep_edits(s, actor);
            }
            change(s, |a| edit(a.action_mut(id)?))
        })
    }

    /// [`Self::layer_step`] on layer `id` alone.
    fn edit_layer(&mut self, label: &str, id: u64, edit: impl FnOnce(&mut Layer)) -> Result<()> {
        let action = self.scene.layer_or_active(Some(id))?.1.id;
        self.layer_step(label, action, |a| {
            edit(a.layer_mut(id)?);
            Ok(())
        })
    }

    /// AL-01: a new layer of the active action, right above the active one,
    /// becomes active.
    pub fn new_layer(&mut self, kind: LayerKind, name: Option<&str>) -> Result<u64> {
        let name = checked(name.unwrap_or(kind.label()))?.to_owned();
        let action = self.scene.action_or_active(None)?.1.id;
        self.actor_step("New Layer", |s| {
            let id = s.take_id()?;
            let actor = s.action_or_active(Some(action))?.0.id;
            keep_edits(s, actor);
            change(s, |a| {
                let action = a.action_mut(action)?;
                let layer = Layer {
                    id,
                    name: action.free_layer_name(&name, None),
                    kind,
                    muted: false,
                    locked: false,
                    mask: None,
                    values: Default::default(),
                };
                action
                    .layers
                    .insert(action.above(action.active_layer), layer);
                action.active_layer = Some(id);
                Ok(())
            })?;
            Ok(id)
        })
    }

    /// AL-10: the copy goes above its source, becomes active and mutes it,
    /// so nothing moves.
    pub fn duplicate_layer(&mut self, id: u64) -> Result<u64> {
        let action = self.scene.layer_or_active(Some(id))?.1.id;
        self.actor_step("Duplicate Layer", |s| {
            let new = s.take_id()?;
            let actor = s.action_or_active(Some(action))?.0.id;
            keep_edits(s, actor);
            change(s, |a| {
                let action = a.action_mut(action)?;
                let mut copy = action.layer_mut(id)?.clone();
                copy.id = new;
                copy.name = action.free_layer_name(&copy.name, None);
                action.layer_mut(id)?.muted = true;
                action.solo = action.solo.map(|s| if s == id { new } else { s });
                action.layers.insert(action.above(Some(id)), copy);
                action.active_layer = Some(new);
                Ok(())
            })?;
            Ok(new)
        })
    }

    /// AL-10: the lowest layer left becomes active when the active one goes.
    pub fn delete_layer(&mut self, id: u64) -> Result<()> {
        let action = self.scene.layer_or_active(Some(id))?.1.id;
        self.actor_step("Delete Layer", |s| {
            change(s, |a| {
                let action = a.action_mut(action)?;
                action.layers.retain(|l| l.id != id);
                action.solo = action.solo.filter(|x| *x != id);
                if action.active_layer == Some(id) {
                    action.active_layer = action.layers.first().map(|l| l.id);
                }
                Ok(())
            })
        })
    }

    pub fn rename_layer(&mut self, id: u64, name: &str) -> Result<()> {
        let name = checked(name)?;
        let name = {
            let action = self.scene.layer_or_active(Some(id))?.1;
            action.free_layer_name(name, Some(id))
        };
        self.edit_layer("Rename Layer", id, |l| l.name = name)
    }

    /// AL-07: edits go to layer `id` from now on.
    pub fn activate_layer(&mut self, id: u64) -> Result<()> {
        let action = self.scene.layer_or_active(Some(id))?.1.id;
        self.layer_step("Active Layer", action, |a| {
            a.active_layer = Some(id);
            Ok(())
        })
    }

    pub fn mute_layer(&mut self, id: u64, on: bool) -> Result<()> {
        self.edit_layer(if on { "Mute Layer" } else { "Unmute Layer" }, id, |l| {
            l.muted = on;
        })
    }

    pub fn lock_layer(&mut self, id: u64, on: bool) -> Result<()> {
        self.edit_layer(if on { "Lock Layer" } else { "Unlock Layer" }, id, |l| {
            l.locked = on;
        })
    }

    /// AL-09: only this layer plays over the action; soloing another moves
    /// the solo.
    pub fn solo_layer(&mut self, id: u64, on: bool) -> Result<()> {
        let action = self.scene.layer_or_active(Some(id))?.1.id;
        self.layer_step(if on { "Solo Layer" } else { "End Solo" }, action, |a| {
            a.solo = match on {
                true => Some(id),
                false => a.solo.filter(|x| *x != id),
            };
            Ok(())
        })
    }

    /// AL-07: off, the action plays and is edited alone.
    pub fn enable_layers(&mut self, action: u64, on: bool) -> Result<()> {
        let label = if on { "Layers On" } else { "Layers Off" };
        self.layer_step(label, action, |a| {
            a.layers_off = !on;
            Ok(())
        })
    }

    /// AL-05: the override layer replaces only what its mask holds, and
    /// `chosen` joins it.
    pub fn mask_layer(&mut self, id: u64, chosen: &Chosen, edited: Masked) -> Result<()> {
        let layer = self.layer_open(id)?;
        if layer.kind != LayerKind::Override {
            return Err("Only an override layer can have a mask".into());
        }
        if chosen.is_empty() {
            return Err("Select items or channels to mask".into());
        }
        self.edit_layer("Mask Layer", id, |l| {
            let first = l.mask.is_none();
            let mask = l.mask.get_or_insert_default();
            mask.items.extend(&chosen.items);
            mask.channels.extend(chosen.channels.iter().cloned());
            if !first {
                return;
            }
            let outside: Vec<ChannelKey> =
                l.values.keys().filter(|k| !mask.has(k)).cloned().collect();
            match edited {
                Masked::Keep => mask.channels.extend(outside),
                Masked::Clear => l.values.retain(|k, _| mask.has(k)),
            }
        })
    }

    /// AL-05: the layer replaces every channel of the actor again.
    pub fn clear_mask(&mut self, id: u64) -> Result<()> {
        self.layer_open(id)?;
        self.edit_layer("Clear Mask", id, |l| l.mask = None)
    }

    /// AL-11: the layer lets go of `chosen`, or of everything.
    pub fn clear_layer(&mut self, id: u64, chosen: Option<&Chosen>) -> Result<()> {
        self.layer_open(id)?;
        self.edit_layer("Clear Layer", id, |l| {
            l.values.retain(|k, _| chosen.is_some_and(|c| !c.has(k)));
        })
    }

    /// Layer `id`, when it isn't locked.
    fn layer_open(&self, id: u64) -> Result<&Layer> {
        let layer = self.scene.layer_or_active(Some(id))?.2;
        match layer.locked {
            true => Err(format!("{} is locked", layer.name)),
            false => Ok(layer),
        }
    }

    /// AL-12: what the active action and its layers play goes into the
    /// action for `items`, one key a frame over the scene range, and the
    /// layers let go of those items. [ours] A channel plain everywhere
    /// stays plain.
    pub fn bake_layers(&mut self, items: &[u64]) -> Result<()> {
        let (actor, action) = self.scene.action_or_active(None)?;
        if action.edited_layer().is_none() {
            return Err(format!("{} has no layers turned on", action.name));
        }
        let ours = |k: &&ChannelKey| items.contains(&k.item) && actor.has(k);
        let channels = &self.scene.animation.channels;
        let keys: BTreeSet<ChannelKey> = channels.keys().filter(ours).cloned().collect();
        if keys.is_empty() {
            return Err("Select items the action or its layers animate".into());
        }
        let (actor, action) = (actor.id, action.id);
        self.actor_step("Bake Layers", |s| {
            keep_edits(s, actor);
            let mut baked = Vec::new();
            for key in keys {
                let Some(c) = s.animation.channels.get(&key) else {
                    continue;
                };
                if c.curve.mix.is_none() {
                    continue;
                }
                let curve = c.curve.key_per_frame(&s.time, (s.time.start, s.time.end));
                let plain = || Held::Plain(c.curve.value_at(s.time.current));
                baked.push((key, curve.map_or_else(plain, Held::Keys)));
            }
            change(s, |a| {
                let actor = a.actor_mut(actor)?;
                let everything = Mask {
                    items: actor.items.clone(),
                    channels: actor.channels.clone(),
                };
                let action = a.action_mut(action)?;
                for layer in &mut action.layers {
                    layer.values.retain(|k, _| !items.contains(&k.item));
                    if layer.kind == LayerKind::Override {
                        // Else it would put the baked items at their setup
                        // values (AL-04).
                        let mask = layer.mask.get_or_insert_with(|| everything.clone());
                        mask.items.retain(|id| !items.contains(id));
                        mask.channels.retain(|k| !items.contains(&k.item));
                    }
                }
                action.values.extend(baked);
                Ok(())
            })
        })
    }
}
