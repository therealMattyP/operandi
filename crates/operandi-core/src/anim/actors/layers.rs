//! Action layers (spec AL-01..24): changes laid over an action, which stays
//! as it is. This file holds what a layer is and what it adds to playback;
//! `layer_edits.rs` has the edits.
use super::{Action, Held, Playing, by_channel};
use crate::Result;
use crate::anim::curve_mix::{Closed, LayerKind, Mix, Part, Source};
use crate::animation::ChannelKey;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// AL-05: what an override layer replaces.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mask {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub items: BTreeSet<u64>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub channels: BTreeSet<ChannelKey>,
}

impl Mask {
    pub fn has(&self, key: &ChannelKey) -> bool {
        self.items.contains(&key.item) || self.channels.contains(key)
    }
}

/// One layer of an action.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    /// From the scene's id counter, so renames keep links.
    pub id: u64,
    pub name: String,
    pub kind: LayerKind,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Override layers only. `None`: every channel of the actor (AL-04).
    /// A mask whose items are gone stays, empty: the layer must not
    /// suddenly replace everything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<Mask>,
    /// The layer's own values: the difference (additive) or the value
    /// itself (override).
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        with = "by_channel"
    )]
    pub values: BTreeMap<ChannelKey, Held>,
}

impl Layer {
    /// Whether the layer can change `key` at all.
    pub fn covers(&self, key: &ChannelKey) -> bool {
        self.mask.as_ref().is_none_or(|m| m.has(key))
    }

    /// What it adds to `key`, whose setup value is `setup`.
    fn part(&self, key: &ChannelKey, setup: f64) -> Option<Part> {
        if !self.covers(key) {
            return None;
        }
        let source = match self.values.get(key) {
            Some(Held::Keys(c)) => Source::Keys(c.clone()),
            Some(Held::Plain(v)) => Source::Plain(*v),
            None if self.kind == LayerKind::Override => Source::Plain(setup),
            None => return None,
        };
        let kind = self.kind;
        Some(Part { kind, source })
    }
}

impl Action {
    /// The layer edits go to and the timeline shows (AL-07, AL-13); none
    /// while layers are off.
    pub fn edited_layer(&self) -> Option<&Layer> {
        if self.layers_off {
            return None;
        }
        self.active_layer.and_then(|id| self.layer(id))
    }
    pub fn layer(&self, id: u64) -> Option<&Layer> {
        self.layers.iter().find(|l| l.id == id)
    }
    pub(super) fn layer_mut(&mut self, id: u64) -> Result<&mut Layer> {
        let mut layers = self.layers.iter_mut();
        let found = layers.find(|l| l.id == id);
        found.ok_or_else(|| format!("No layer {id}"))
    }
    /// AL-09: a muted layer that is soloed stays silent.
    pub fn is_playing(&self, layer: &Layer) -> bool {
        !self.layers_off && !layer.muted && self.solo.is_none_or(|id| id == layer.id)
    }

    /// Whether a playing override layer replaces `key`.
    pub(super) fn overrides(&self, key: &ChannelKey) -> bool {
        let mut layers = self.layers.iter();
        layers.any(|l| l.kind == LayerKind::Override && self.is_playing(l) && l.covers(key))
    }

    /// What plays on `key`, whose setup value is `setup`; `None` when
    /// neither the action nor an override layer has a say.
    pub(super) fn plays(&self, key: &ChannelKey, setup: f64) -> Option<Playing> {
        let base = self.values.get(key);
        let mut playing = Playing {
            action: self.id,
            layer: None,
            interpolation: self.interpolation,
            held: base.cloned(),
            mix: None,
        };
        let Some(edited) = self.edited_layer() else {
            return base.is_some().then_some(playing);
        };
        playing.layer = Some(edited.id);
        // AL-22: the action's Interpolation isn't the layers'.
        playing.interpolation = Default::default();
        let mut mix = Mix {
            kind: edited.kind,
            below: Vec::new(),
            above: Vec::new(),
            plain: None,
            setup,
            silent: false,
            closed: None,
            driven: None,
        };
        let Some(base) = base else {
            // AL-03: a layer adds nothing to a channel the action doesn't
            // hold, but an override still puts it at its setup value.
            playing.held = None;
            mix.kind = LayerKind::Override;
            mix.closed = Some(Closed::NotInAction);
            playing.mix = Some(Arc::new(mix));
            return self.overrides(key).then_some(playing);
        };
        mix.below.push(Part {
            kind: LayerKind::Override,
            source: match base {
                Held::Keys(c) => Source::Keys(c.with_play_as(self.interpolation)),
                Held::Plain(v) => Source::Plain(*v),
            },
        });
        let mut passed = false;
        for layer in &self.layers {
            if layer.id == edited.id {
                passed = true;
            } else if let Some(part) = layer.part(key, setup).filter(|_| self.is_playing(layer)) {
                let side = if passed {
                    &mut mix.above
                } else {
                    &mut mix.below
                };
                side.push(part);
            }
        }
        playing.held = edited.values.get(key).cloned();
        if let Some(Held::Plain(v)) = &playing.held {
            mix.plain = Some(*v);
        }
        let heard = self.is_playing(edited);
        mix.silent = !heard || !edited.covers(key);
        mix.closed = if edited.locked {
            Some(Closed::Locked)
        } else if !heard {
            Some(Closed::Silent)
        } else if !edited.covers(key) {
            Some(Closed::NotMasked)
        } else {
            let hidden = mix.above.iter().any(|p| p.kind == LayerKind::Override);
            hidden.then_some(Closed::Covered)
        };
        playing.mix = Some(Arc::new(mix));
        Some(playing)
    }

    /// The action's own values, then each layer's.
    pub(super) fn maps(&self) -> impl Iterator<Item = &BTreeMap<ChannelKey, Held>> {
        std::iter::once(&self.values).chain(self.layers.iter().map(|l| &l.values))
    }
    pub(super) fn maps_mut(&mut self) -> impl Iterator<Item = &mut BTreeMap<ChannelKey, Held>> {
        std::iter::once(&mut self.values).chain(self.layers.iter_mut().map(|l| &mut l.values))
    }

    /// Takes every channel `gone` names out of the action and its layers.
    pub(super) fn forget(&mut self, gone: impl Fn(&ChannelKey) -> bool) {
        for values in self.maps_mut() {
            values.retain(|k, _| !gone(k));
        }
        for mask in self.layers.iter_mut().filter_map(|l| l.mask.as_mut()) {
            mask.channels.retain(|k| !gone(k));
        }
    }

    /// Channel `old` is called `new` now.
    pub(super) fn rename_channel(&mut self, old: &ChannelKey, new: &ChannelKey) {
        for values in self.maps_mut() {
            if let Some(v) = values.remove(old) {
                values.insert(new.clone(), v);
            }
        }
        for mask in self.layers.iter_mut().filter_map(|l| l.mask.as_mut()) {
            if mask.channels.remove(old) {
                mask.channels.insert(new.clone());
            }
        }
    }

    /// AL-18: item `to` gets a copy of what `from` has here.
    pub(super) fn copy_item(&mut self, from: u64, to: u64) {
        for values in self.maps_mut() {
            let ours = values.iter().filter(|(k, _)| k.item == from);
            let copies: Vec<(ChannelKey, Held)> = ours
                .map(|(k, held)| (ChannelKey::new(to, &k.channel), held.clone()))
                .collect();
            values.extend(copies);
        }
        for mask in self.layers.iter_mut().filter_map(|l| l.mask.as_mut()) {
            if mask.items.contains(&from) {
                mask.items.insert(to);
            }
            let single = mask.channels.iter().filter(|k| k.item == from);
            let copies: Vec<_> = single.map(|k| ChannelKey::new(to, &k.channel)).collect();
            mask.channels.extend(copies);
        }
    }

    /// The same action for other items: `moved` gives each channel's new
    /// place, `new_id` the ids. Channels without a place are left out, and
    /// so is the driving: its drivers are channels of the scene.
    pub(super) fn moved<E>(
        &self,
        item: impl Fn(u64) -> Option<u64>,
        keep: impl Fn(&ChannelKey) -> bool,
        mut new_id: impl FnMut() -> std::result::Result<u64, E>,
    ) -> std::result::Result<Action, E> {
        let moved = |k: &ChannelKey| {
            let key = ChannelKey::new(item(k.item)?, &k.channel);
            keep(&key).then_some(key)
        };
        let values = |map: &BTreeMap<ChannelKey, Held>| {
            let list = map.iter();
            list.filter_map(|(k, held)| Some((moved(k)?, held.clone())))
                .collect()
        };
        let mut out = Action::new(new_id()?, self.name.clone());
        out.interpolation = self.interpolation;
        out.layers_off = self.layers_off;
        out.values = values(&self.values);
        for layer in &self.layers {
            let id = new_id()?;
            if self.active_layer == Some(layer.id) {
                out.active_layer = Some(id);
            }
            if self.solo == Some(layer.id) {
                out.solo = Some(id);
            }
            out.layers.push(Layer {
                id,
                mask: layer.mask.as_ref().map(|m| Mask {
                    items: m.items.iter().filter_map(|i| item(*i)).collect(),
                    channels: m.channels.iter().filter_map(moved).collect(),
                }),
                values: values(&layer.values),
                name: layer.name.clone(),
                ..*layer
            });
        }
        Ok(out)
    }
}
