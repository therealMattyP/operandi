//! `operandi.action.query`: the keys and values of one action, or of an
//! actor's animation outside every action, whichever plays now. Kits read
//! actions with it without switching what plays.
use super::commands::{actor_id, id, is_none};
use super::play::{live_channel, scene_level};
use super::{Action, Actor, Held, Layer, Playing};
use crate::anim::anim_commands::{Args, channels_arg, curve_row, frames_arg};
use crate::anim_curve::Curve;
use crate::animation::{self, ChannelKey};
use crate::{Editor, Result, Scene};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(crate) const NAME: &str = "operandi.action.query";

/// Whose keys and values are asked for.
#[derive(Clone, Copy)]
enum Asked<'a> {
    /// The animation outside every action.
    Outside,
    /// An action as it plays, its layers included.
    Plays(&'a Action),
    /// An action's own values, without its layers.
    Own(&'a Action),
    /// What one layer of an action holds.
    Layer(&'a Action, &'a Layer),
}

impl<'a> Asked<'a> {
    fn action(self) -> Option<&'a Action> {
        match self {
            Asked::Outside => None,
            Asked::Plays(a) | Asked::Own(a) | Asked::Layer(a, _) => Some(a),
        }
    }

    /// The layer whose keys the answer holds.
    fn layer(self) -> Option<&'a Layer> {
        match self {
            Asked::Plays(a) => a.edited_layer(),
            Asked::Layer(_, layer) => Some(layer),
            Asked::Outside | Asked::Own(_) => None,
        }
    }

    /// What it has for `key`, whose setup value is `rest`.
    fn playing(self, key: &ChannelKey, rest: f64) -> Option<Playing> {
        let alone = |held: &Held, action: &Action| Playing {
            action: action.id,
            layer: None,
            interpolation: action.interpolation,
            held: Some(held.clone()),
            mix: None,
        };
        match self {
            Asked::Outside => None,
            Asked::Plays(a) => a.plays(key, rest),
            Asked::Own(a) => Some(alone(a.values.get(key)?, a)),
            // AL-22: the action's Interpolation isn't the layers'.
            Asked::Layer(a, layer) => Some(Playing {
                interpolation: Default::default(),
                ..alone(layer.values.get(key)?, a)
            }),
        }
    }
}

pub(crate) fn answer(e: &Editor, a: &Args) -> Result<String> {
    let scene = &e.scene;
    let (actor, asked) = asked(e, a)?;
    let frames = frames_arg(a)?;
    let item = id(a, "item")?;
    let keys = match channels_arg(a)? {
        Some(list) => named(scene, actor, list)?,
        None => held(scene, actor, asked),
    };
    let rows: Vec<Value> = keys
        .iter()
        .filter(|k| item.is_none_or(|id| k.item == id))
        .map(|k| row(scene, asked, k, &frames))
        .collect();
    let rate = scene.time.rate;
    let action = asked.action();
    let range = action.and_then(Action::key_range);
    Ok(json!({
        "actor": actor.id,
        "id": action.map(|x| x.id),
        "name": action.map(|x| &x.name),
        "active": actor.active == action.map(|x| x.id),
        "layer": asked.layer().map(|l| l.id),
        "interpolation": action.map(|x| x.interpolation.name()),
        "keyRange": range.map(|(x, y)| [animation::frames(rate, x), animation::frames(rate, y)]),
        "channels": rows,
    })
    .to_string())
}

/// What `action:`, `actor:` and `layer:` ask for.
fn asked<'a>(e: &'a Editor, a: &Args) -> Result<(&'a Actor, Asked<'a>)> {
    let scene = &e.scene;
    if is_none(a, "action") {
        let actor = scene.actor_or_current(Some(actor_id(e, a)?))?;
        return Ok((actor, Asked::Outside));
    }
    let (actor, action) = scene.action_or_active(id(a, "action")?)?;
    if is_none(a, "layer") {
        return Ok((actor, Asked::Own(action)));
    }
    let Some(layer) = id(a, "layer")? else {
        return Ok((actor, Asked::Plays(action)));
    };
    let found = action.layer(layer);
    let layer = found.ok_or_else(|| format!("{} has no layer {layer}", action.name))?;
    Ok((actor, Asked::Layer(action, layer)))
}

/// `list`, refused when one isn't a channel of `actor`.
fn named(scene: &Scene, actor: &Actor, list: Vec<ChannelKey>) -> Result<BTreeSet<ChannelKey>> {
    let ours = |k: &&ChannelKey| actor.has(k) && animation::read(scene, k).is_some();
    match list.iter().find(|k| !ours(k)) {
        Some(k) => Err(format!("{} is no channel of {}", k.text(), actor.name)),
        None => Ok(list.into_iter().collect()),
    }
}

/// The channels `asked` has a say in; outside every action, the actor's
/// with keys there.
fn held(scene: &Scene, actor: &Actor, asked: Asked) -> BTreeSet<ChannelKey> {
    let anim = &scene.animation;
    let ours = anim.channels.keys().filter(|k| actor.has(k));
    match asked {
        Asked::Outside => ours
            .filter(|k| scene_level(scene, k).is_some_and(|c| !c.is_empty()))
            .cloned()
            .collect(),
        Asked::Own(action) => action.values.keys().cloned().collect(),
        Asked::Layer(_, layer) => layer.values.keys().cloned().collect(),
        // AL-04: an override layer also hides the scene level's keys.
        Asked::Plays(action) => ours
            .filter(|k| action.edited_layer().is_some() && action.overrides(k))
            .chain(action.values.keys())
            .cloned()
            .collect(),
    }
}

/// `key`'s row: what `asked` has for it, else the scene level's keys, else
/// the setup value (AA-23, AA-25). A layer has nothing to fall back on.
fn row(scene: &Scene, asked: Asked, key: &ChannelKey, frames: &[f64]) -> Value {
    let live = scene.animation.channels.get(key);
    let rest = live.map(|c| c.rest).or_else(|| animation::read(scene, key));
    let rest = rest.unwrap_or(0.);
    let outside = scene_level(scene, key).filter(|c| !c.is_empty());
    let (from, curve, value) = if let Some(now) = asked.playing(key, rest) {
        let value = match now.held {
            Some(Held::Plain(v)) => Some(v),
            _ => None,
        };
        let from = asked.layer().map_or("action", |_| "layer");
        (from, live_channel(scene, key, &now, rest).curve, value)
    } else if let Asked::Layer(..) = asked {
        ("none", Curve::default(), None)
    } else if let Some(curve) = outside {
        ("scene", curve.clone(), None)
    } else {
        ("setup", Curve::default(), Some(rest))
    };
    let nothing = curve.is_empty() && value.is_none();
    let shown = if nothing { &[] } else { frames };
    let mut row = curve_row(scene.time.rate, key, &curve, rest, shown);
    if let Some(v) = value {
        row.insert("value".into(), json!(v));
        if curve.is_empty() {
            let values = frames.iter().map(|f| (f.to_string(), json!(v)));
            row.insert("values".into(), Value::Object(values.collect()));
        }
    }
    row.insert("from".into(), json!(from));
    Value::Object(row)
}
