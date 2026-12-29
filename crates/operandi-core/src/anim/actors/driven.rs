//! Driven actions (spec DA-01..17): an action played by percentage channels,
//! its **drivers**, so it can be moved, stretched, reversed or repeated.
//!
//! A driver is a user channel on the action's own id. So the graph editor,
//! keys and channel links work on it as on any channel (DA-07), and it is
//! saved with the others. What its keys make a channel play is in
//! `anim/driving.rs`.
use super::play::{Playing, change_scene};
use super::{Action, Actor, keep_edits};
use crate::anim::curve_mix::{Closed, LayerKind, Mix, Source};
use crate::anim::driving::{Driving, Run};
use crate::anim_curve::{Curve, Key, PlayAs, Slope};
use crate::animation::{AnimChannel, Animation, ChannelKey};
use crate::rig::{UserChannel, UserType};
use crate::time_tick::{TICKS_PER_SECOND, Tick};
use crate::{Editor, Result, Scene};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The first driver's name; the next are Driver1, Driver2 (DA-17).
const DRIVER: &str = "Driver";
/// DA-16: how long Key Forward makes an action with fewer than two keys.
const NO_LENGTH: Tick = Tick(TICKS_PER_SECOND);
/// DA-14: a driver with fewer keys plays nothing.
const FEWEST_KEYS: usize = 2;

/// What makes an action a driven one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Driven {
    /// Enable is off: the drivers keep their keys and play nothing (DA-06).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
}

impl Animation {
    /// The drivers of action `action`, the one added first in front.
    pub fn drivers(&self, action: u64) -> impl Iterator<Item = ChannelKey> {
        let user = self.rig.user.iter().filter(move |u| u.item == action);
        user.map(move |u| ChannelKey::new(action, &u.name))
    }

    /// The driven actions of the actors that hold any of `items`: whoever
    /// lists the channels of selected items lists theirs too.
    pub fn driven_actions_of(&self, items: &[u64]) -> Vec<u64> {
        let actors = self.actors.list.iter();
        actors
            .filter(|a| items.iter().any(|id| a.items.contains(id)))
            .flat_map(|a| &a.actions)
            .filter(|a| a.driven.is_some())
            .map(|a| a.id)
            .collect()
    }

    /// Every driver's keys.
    pub(super) fn driver_curves(&self) -> BTreeMap<ChannelKey, &Curve> {
        let actions = self.actors.list.iter().flat_map(|a| &a.actions);
        actions
            .filter(|a| a.driven.is_some())
            .flat_map(|a| self.drivers(a.id))
            .filter_map(|k| Some((self.channels.get(&k)?, k)))
            .filter(|(c, _)| c.curve.has_keys())
            .map(|(c, k)| (k, &c.curve))
            .collect()
    }

    /// The runs of `action`, with what they play still open.
    fn runs(&self, action: &Action) -> Vec<Run> {
        if action.driven.is_none_or(|d| d.off) {
            return Vec::new();
        }
        let clip = action.key_range().unwrap_or((Tick::ZERO, Tick::ZERO));
        self.drivers(action.id)
            .filter_map(|k| self.channels.get(&k))
            .filter(|c| c.curve.keys.len() >= FEWEST_KEYS)
            .filter_map(|c| {
                Some(Run {
                    range: (c.curve.keys.first()?.time, c.curve.keys.last()?.time),
                    driver: Arc::new(c.curve.without_mix()),
                    clip,
                    plays: Source::Plain(0.),
                })
            })
            .collect()
    }

    /// DA-03: what the driven actions of `actor` play goes over `playing`,
    /// what its active action plays.
    pub(super) fn drive(
        &self,
        actor: &Actor,
        playing: &mut BTreeMap<ChannelKey, Playing>,
        setup: impl Fn(&ChannelKey) -> f64,
    ) {
        if actor.driving_off {
            return;
        }
        // DA-09: worked out for each channel, among the actions that hold it.
        let mut driven: BTreeMap<ChannelKey, (u64, Vec<Run>)> = BTreeMap::new();
        for action in &actor.actions {
            let runs = self.runs(action);
            if runs.is_empty() {
                continue;
            }
            for key in action.values.keys() {
                let Some(plays) = action.plays(key, setup(key)).map(|p| p.source()) else {
                    continue;
                };
                let ours = runs.iter().map(|run| Run {
                    plays: plays.clone(),
                    ..run.clone()
                });
                let (_, all) = driven
                    .entry(key.clone())
                    .or_insert_with(|| (action.id, Vec::new()));
                all.extend(ours);
            }
        }
        for (key, (action, runs)) in driven {
            let setup = setup(&key);
            let under = playing.remove(&key).unwrap_or(Playing {
                action,
                layer: None,
                interpolation: PlayAs::Curve,
                held: None,
                mix: None,
            });
            playing.insert(key, under.driven_by(Driving(runs), setup));
        }
    }
}

impl Playing {
    /// What it plays by itself.
    fn source(self) -> Source {
        match (self.held, self.mix) {
            (Some(super::Held::Plain(v)), None) => Source::Plain(v),
            (held, mix) => {
                let keys = held.as_ref().and_then(super::Held::curve);
                let mut curve = keys.cloned().unwrap_or_default();
                curve.play_as = self.interpolation;
                curve.mix = mix;
                Source::Keys(curve)
            }
        }
    }

    /// The same, with `driving` heard instead. Its keys stay in the
    /// timeline.
    fn driven_by(mut self, driving: Driving, setup: f64) -> Playing {
        let mut mix = match &self.mix {
            Some(mix) => (**mix).clone(),
            None => Mix {
                kind: LayerKind::Override,
                below: Vec::new(),
                above: Vec::new(),
                plain: match self.held {
                    Some(super::Held::Plain(v)) => Some(v),
                    _ => None,
                },
                setup,
                silent: false,
                closed: None,
                driven: None,
            },
        };
        mix.closed = Some(Closed::Driven);
        mix.driven = Some(Arc::new(driving));
        self.mix = Some(Arc::new(mix));
        self
    }
}

/// The channel of driver `name` of `action`.
pub(crate) fn driver(action: u64, name: String) -> UserChannel {
    UserChannel {
        item: action,
        name,
        display: String::new(),
        ty: UserType::Percentage,
        mode: "scalar".into(),
        default: 0.,
        min: None,
        max: None,
        choices: Vec::new(),
        values: BTreeMap::new(),
        text: String::new(),
    }
}

/// A new driver of `action`, without keys.
fn add_driver(scene: &mut Scene, action: u64) -> ChannelKey {
    let taken: BTreeSet<String> = scene
        .animation
        .drivers(action)
        .map(|k| k.channel.to_string())
        .collect();
    let numbered = (1..).map(|n| format!("{DRIVER}{n}"));
    let name = std::iter::once(DRIVER.to_owned())
        .chain(numbered)
        .find(|name| !taken.contains(name))
        .unwrap_or_default();
    let key = ChannelKey::new(action, &name);
    scene.animation.rig.user.push(driver(action, name));
    key
}

/// The drivers of `actions` go, with their keys.
pub(super) fn drop_drivers(scene: &mut Scene, actions: &[u64]) {
    let gone = |id: &u64| actions.contains(id);
    let animation = &mut scene.animation;
    animation.rig.user.retain(|u| !gone(&u.item));
    animation.channels.retain(|k, _| !gone(&k.item));
}

/// AA-29: action `new` of `scene` gets copies of the drivers action `old`
/// has in `from`.
pub(super) fn copy_drivers(scene: &mut Scene, from: &Animation, old: u64, new: u64) {
    for u in from.rig.user.iter().filter(|u| u.item == old) {
        let channel = from.channels.get(&ChannelKey::new(old, &u.name));
        if let Some(channel) = channel {
            let key = ChannelKey::new(new, &u.name);
            scene.animation.channels.insert(key, channel.clone());
        }
        scene.animation.rig.user.push(UserChannel {
            item: new,
            ..u.clone()
        });
    }
}

impl Editor {
    /// DA-01: action `id` gets a driver. Nothing moves until it is keyed.
    pub fn set_driven(&mut self, id: u64) -> Result<()> {
        let (_, action) = self.scene.action_or_active(Some(id))?;
        if action.driven.is_some() {
            return Err(format!("{} is a driven action already", action.name));
        }
        self.actor_step("Set Driven Action", |s| {
            add_driver(s, id);
            s.animation.actors.action_mut(id)?.driven = Some(Driven::default());
            Ok(())
        })
    }

    fn driven_action(&self, id: u64) -> Result<(u64, Driven)> {
        let (actor, action) = self.scene.action_or_active(Some(id))?;
        let driven = action.driven.ok_or_else(|| {
            let name = &action.name;
            format!("{name} isn't a driven action; use Set Driven Action first")
        })?;
        Ok((actor.id, driven))
    }

    /// DA-06: the drivers go, and the action plays as an ordinary one.
    pub fn remove_driven(&mut self, id: u64) -> Result<()> {
        self.driven_action(id)?;
        self.actor_step("Remove Driven Action", |s| {
            change_scene(s, |s| {
                s.animation.actors.action_mut(id)?.driven = None;
                drop_drivers(s, &[id]);
                Ok(())
            })
        })
    }

    /// DA-02, DA-13, DA-16: plays action `id` once from the key time on,
    /// over its own length, forward or in `reverse`.
    pub fn key_driven(&mut self, id: u64, reverse: bool) -> Result<()> {
        let (actor, _) = self.driven_action(id)?;
        let label = if reverse {
            "Key Reverse"
        } else {
            "Key Forward"
        };
        let from = self.key_time();
        self.actor_step(label, |s| {
            keep_edits(s, actor);
            change_scene(s, |s| {
                let range = s.animation.actors.action_mut(id)?.key_range();
                let length = range.map(|(a, b)| Tick(b.0 - a.0));
                let length = length.filter(|l| *l > Tick::ZERO).unwrap_or(NO_LENGTH);
                let free = s.animation.drivers(id).find(|k| !s.animation.has_keys(k));
                let driver = free.unwrap_or_else(|| add_driver(s, id));
                let rest = crate::animation::read(s, &driver).unwrap_or(0.);
                let mut curve = Curve::default();
                let ends = if reverse { [1., 0.] } else { [0., 1.] };
                for (time, percent) in [from, from + length].into_iter().zip(ends) {
                    curve.put(Key {
                        slope_in: Slope::Linear,
                        slope_out: Slope::Linear,
                        ..Key::new(time, percent)
                    });
                }
                let shown = curve.value_at(s.time.current);
                let channel = AnimChannel { curve, rest };
                s.animation.channels.insert(driver.clone(), channel);
                crate::animation::write(s, &driver, shown)
            })
        })
    }

    /// DA-06: Enable, for one action.
    pub fn enable_driven(&mut self, id: u64, on: bool) -> Result<()> {
        let (actor, _) = self.driven_action(id)?;
        self.actor_step("Enable Driven Action", |s| {
            keep_edits(s, actor);
            change_scene(s, |s| {
                s.animation.actors.action_mut(id)?.driven = Some(Driven { off: !on });
                Ok(())
            })
        })
    }

    /// DA-06: Disable All, for the actor.
    pub fn disable_driving(&mut self, actor: u64, off: bool) -> Result<()> {
        self.scene.actor_or_current(Some(actor))?;
        self.actor_step("Disable All Driven Actions", |s| {
            keep_edits(s, actor);
            change_scene(s, |s| {
                s.animation.actors.actor_mut(actor)?.driving_off = off;
                Ok(())
            })
        })
    }

    /// DA-05: moves action `id` `by` places down its actor's list, up when
    /// negative. The highest driven action wins where two overlap.
    pub fn move_action(&mut self, id: u64, by: i64) -> Result<()> {
        let (actor, _) = self.scene.action_or_active(Some(id))?;
        let actor = actor.id;
        self.actor_step("Move Action", |s| {
            change_scene(s, |s| {
                let actions = &mut s.animation.actors.actor_mut(actor)?.actions;
                let at = actions.iter().position(|a| a.id == id).unwrap_or(0);
                let to = at as i64 + by;
                let to = to.clamp(0, actions.len() as i64 - 1) as usize;
                let action = actions.remove(at);
                actions.insert(to, action);
                Ok(())
            })
        })
    }
}
