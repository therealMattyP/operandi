//! `operandi.actor.*` and `operandi.action.*`: every edit of actors and
//! actions as a named command (AA-51), and `operandi.actor.query`.
use super::{Action, Actor, Held, Layer, Pose, PoseChoice, PoseSource};
use crate::anim_curve::PlayAs;
use crate::animation::{self, ChannelKey};
use crate::command_args;
use crate::{Command, Editor, Result};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub(super) type Args = Map<String, Value>;

pub(super) fn text<'a>(a: &'a Args, name: &str) -> Option<&'a str> {
    a.get(name).and_then(Value::as_str)
}

/// `name:` as an id, when given.
pub(super) fn id(a: &Args, name: &str) -> Result<Option<u64>> {
    match a.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(v) => v
            .as_u64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            .map(Some)
            .ok_or_else(|| format!("{name} is an id, not {v}")),
    }
}

pub(super) fn is_none(a: &Args, name: &str) -> bool {
    text(a, name).is_some_and(|s| s.eq_ignore_ascii_case("none"))
}

pub(super) fn flag(a: &Args, name: &str) -> Result<Option<bool>> {
    match a.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(Value::String(s)) => command_args::boolean(name, s).map(Some),
        Some(v) => Err(format!("{name} is true or false, not {v}")),
    }
}

/// `items:1,2`, else the selected items.
pub(super) fn items(e: &Editor, a: &Args) -> Result<Vec<u64>> {
    let bad = |t: &str| format!("items are item ids, not \"{t}\"");
    match a.get("items") {
        None | Some(Value::Null) => Ok(e.scene.selected_items()),
        Some(Value::Number(n)) => Ok(n.as_u64().into_iter().collect()),
        Some(Value::Array(list)) => list
            .iter()
            .map(|v| v.as_u64().ok_or_else(|| bad(&v.to_string())))
            .collect(),
        Some(v) => v
            .as_str()
            .unwrap_or_default()
            .split(',')
            .filter(|t| !t.trim().is_empty())
            .map(|t| t.trim().parse().map_err(|_| bad(t)))
            .collect(),
    }
}

/// What New Actor, Add and Remove act on: `from:items`, `channels` or
/// (New Actor only) `empty`.
pub(super) fn members(
    e: &Editor,
    a: &Args,
    may_be_empty: bool,
) -> Result<(Vec<u64>, Vec<ChannelKey>)> {
    let given = if a.contains_key("channels") {
        "channels"
    } else {
        "items"
    };
    match text(a, "from").unwrap_or(given) {
        "empty" if may_be_empty => Ok((Vec::new(), Vec::new())),
        "items" => match items(e, a)? {
            list if list.is_empty() => Err("Select items first".into()),
            list => Ok((list, Vec::new())),
        },
        "channels" => match crate::channel_sets::channels(e, a)? {
            list if list.is_empty() => {
                Err("Select channels first (click a property's label)".into())
            }
            list => Ok((Vec::new(), list)),
        },
        other => Err(format!("from is items or channels, not \"{other}\"")),
    }
}

pub(super) fn actor_id(e: &Editor, a: &Args) -> Result<u64> {
    e.scene.actor_or_current(id(a, "actor")?).map(|x| x.id)
}

pub(super) fn action_id(e: &Editor, a: &Args) -> Result<u64> {
    e.scene.action_or_active(id(a, "action")?).map(|x| x.1.id)
}

pub(super) fn name_arg(a: &Args) -> Result<&str> {
    text(a, "name").ok_or_else(|| "Give a name".into())
}

/// The handler of every `operandi.actor.*` line.
pub fn run_actor(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    match name {
        // Answered by `query`; it changes nothing.
        "operandi.actor.query" => {}
        "operandi.actor.new" => {
            let (items, channels) = members(e, a, true)?;
            e.new_actor(text(a, "name").unwrap_or("Actor"), &items, &channels)?;
        }
        "operandi.actor.current" if is_none(a, "actor") => e.set_current_actor(None)?,
        "operandi.actor.current" => {
            let id = id(a, "actor")?.ok_or("Give actor: an id or none")?;
            e.set_current_actor(Some(id))?;
        }
        "operandi.actor.rename" => e.rename_actor(actor_id(e, a)?, name_arg(a)?)?,
        "operandi.actor.delete" => e.delete_actor(actor_id(e, a)?)?,
        "operandi.actor.add" => {
            let (items, channels) = members(e, a, false)?;
            e.add_to_actor(actor_id(e, a)?, &items, &channels)?;
        }
        "operandi.actor.remove" => {
            let (items, channels) = members(e, a, false)?;
            e.remove_from_actor(actor_id(e, a)?, &items, &channels)?;
        }
        "operandi.actor.key" => {
            e.key_actor(actor_id(e, a)?)?;
        }
        "operandi.actor.selectItems" => {
            let actor = e.scene.actor_or_current(id(a, "actor")?)?;
            let items: Vec<u64> = actor.items.iter().copied().collect();
            if items.is_empty() {
                return Err(format!("{} has no items", actor.name));
            }
            return Ok(Some(Command::SelectItems(items)));
        }
        "operandi.actor.selectChannels" => {
            let keys = e.actor_keyed_channels(actor_id(e, a)?)?;
            e.select_channels(&keys, false);
        }
        _ => return Err(format!("Unknown actor command {name}")),
    }
    Ok(None)
}

/// The handler of every `operandi.action.*` line.
pub fn run_action(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    match name {
        // Answered by `action_query`; it changes nothing.
        super::action_query::NAME => {}
        "operandi.action.new" => {
            let transfer = flag(a, "transfer")?.unwrap_or(false);
            e.new_action(text(a, "name").unwrap_or("Action"), transfer)?;
        }
        "operandi.action.activate" if is_none(a, "action") => {
            e.activate_action(actor_id(e, a)?, None)?;
        }
        "operandi.action.activate" => {
            let id = id(a, "action")?.ok_or("Give action: an id or none")?;
            let actor = e.scene.action_or_active(Some(id))?.0.id;
            e.activate_action(actor, Some(id))?;
        }
        "operandi.action.rename" => e.rename_action(action_id(e, a)?, name_arg(a)?)?,
        "operandi.action.duplicate" => {
            let id = action_id(e, a)?;
            let base = e.scene.action_or_active(Some(id))?.1.name.clone();
            let activate = flag(a, "activate")?.unwrap_or(false);
            e.duplicate_action(id, text(a, "name").unwrap_or(&base), activate)?;
        }
        "operandi.action.import" => {
            let source = id(a, "from")?.ok_or("Give from: an action of another actor")?;
            e.import_action(actor_id(e, a)?, source, text(a, "name"))?;
        }
        "operandi.action.clear" => e.clear_action(action_id(e, a)?)?,
        "operandi.action.delete" => e.delete_action(action_id(e, a)?)?,
        "operandi.action.interpolation" => {
            let word = text(a, "type").ok_or("Give type: curve, linear or stepped")?;
            let to = PlayAs::parse(word)
                .ok_or_else(|| format!("type is curve, linear or stepped, not \"{word}\""))?;
            e.set_action_interpolation(action_id(e, a)?, to)?;
        }
        "operandi.action.offset" => {
            let frames = a.get("frames").and_then(|v| {
                v.as_f64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            });
            let frames = frames
                .filter(|f| f.is_finite())
                .ok_or("Give frames: a number")?;
            let by = animation::at_frames(e.scene.time.rate, frames);
            e.offset_action(action_id(e, a)?, by)?;
        }
        "operandi.action.move" => {
            let by = a.get("by").and_then(|v| {
                v.as_f64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            });
            let by = by
                .filter(|b| b.fract() == 0.)
                .ok_or("Give by: a whole number, negative to move up")?;
            e.move_action(action_id(e, a)?, by as i64)?;
        }
        "operandi.action.autoFit" => {
            e.action_auto_fit = flag(a, "on")?.unwrap_or(!e.action_auto_fit);
        }
        _ => return Err(format!("Unknown action command {name}")),
    }
    Ok(None)
}

fn pose_id(e: &Editor, a: &Args) -> Result<u64> {
    e.scene.pose_or_active(id(a, "pose")?).map(|x| x.1.id)
}

/// Which channels Store and Add read (PO-01).
fn pose_choice(e: &Editor, a: &Args, from: &str) -> Result<PoseChoice> {
    let given = if a.contains_key("items") {
        "items"
    } else {
        from
    };
    let items = match text(a, "from").unwrap_or(given) {
        "actor" => None,
        "items" => match items(e, a)? {
            list if list.is_empty() => return Err("Select items first".into()),
            list => Some(list),
        },
        other => return Err(format!("from is actor or items, not \"{other}\"")),
    };
    let word = text(a, "channels").unwrap_or("edited");
    let source = PoseSource::parse(word)
        .ok_or_else(|| format!("channels is edited, animated or all, not \"{word}\""))?;
    Ok(PoseChoice {
        items,
        source,
        transforms_only: flag(a, "transformsOnly")?.unwrap_or(false),
    })
}

/// The handler of every `operandi.actorPose.*` line (PO-01..07).
pub fn run_pose(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    match name {
        "operandi.actorPose.store" => {
            let choice = pose_choice(e, a, "actor")?;
            e.store_pose(text(a, "name").unwrap_or("Pose"), &choice)?;
        }
        "operandi.actorPose.activate" if is_none(a, "pose") => {
            e.activate_pose(actor_id(e, a)?, None)?;
        }
        "operandi.actorPose.activate" => {
            let id = id(a, "pose")?.ok_or("Give pose: an id or none")?;
            let actor = e.scene.pose_or_active(Some(id))?.0.id;
            e.activate_pose(actor, Some(id))?;
        }
        "operandi.actorPose.set" => {
            e.set_pose(pose_id(e, a)?)?;
        }
        "operandi.actorPose.update" => e.update_pose(pose_id(e, a)?)?,
        "operandi.actorPose.add" => {
            let choice = pose_choice(e, a, "items")?;
            e.add_to_pose(pose_id(e, a)?, &choice)?;
        }
        "operandi.actorPose.remove" => match items(e, a)? {
            list if list.is_empty() => return Err("Select items first".into()),
            list => e.remove_from_pose(pose_id(e, a)?, &list)?,
        },
        "operandi.actorPose.rename" => e.rename_pose(pose_id(e, a)?, name_arg(a)?)?,
        "operandi.actorPose.duplicate" => {
            let id = pose_id(e, a)?;
            let base = e.scene.pose_or_active(Some(id))?.1.name.clone();
            e.duplicate_pose(id, text(a, "name").unwrap_or(&base))?;
        }
        "operandi.actorPose.delete" => e.delete_pose(pose_id(e, a)?)?,
        _ => return Err(format!("Unknown pose command {name}")),
    }
    Ok(None)
}

/// `operandi.actor.query`: every actor with its members, actions and
/// poses, as JSON.
pub fn query(e: &Editor) -> String {
    let rate = e.scene.time.rate;
    let actors = &e.scene.animation.actors;
    let held = |values: &BTreeMap<ChannelKey, Held>| -> Vec<Value> {
        let one = |(k, held): (&ChannelKey, &Held)| match held {
            Held::Keys(c) => json!({"channel": k.text(), "keys": c.keys.len()}),
            Held::Plain(v) => json!({"channel": k.text(), "keys": 0, "value": v}),
        };
        values.iter().map(one).collect()
    };
    let layer = |l: &Layer| {
        let mask = l.mask.as_ref().map(|m| {
            json!({
                "items": m.items,
                "channels": m.channels.iter().map(ChannelKey::text).collect::<Vec<_>>(),
            })
        });
        json!({
            "id": l.id,
            "name": l.name,
            "type": l.kind.name(),
            "muted": l.muted,
            "locked": l.locked,
            "mask": mask,
            "channels": held(&l.values),
        })
    };
    let action = |a: &Action| {
        let range = a.key_range();
        let range = range.map(|(x, y)| [animation::frames(rate, x), animation::frames(rate, y)]);
        json!({
            "id": a.id,
            "name": a.name,
            "interpolation": a.interpolation.name(),
            "keyRange": range,
            "channels": held(&a.values),
            "layersOn": !a.layers_off,
            "activeLayer": a.active_layer,
            "soloLayer": a.solo,
            "driven": a.driven.map(|d| json!({
                "on": !d.off,
                "drivers": e.scene.animation.drivers(a.id).map(|k| k.text()).collect::<Vec<_>>(),
            })),
            // The lowest first.
            "layers": a.layers.iter().map(layer).collect::<Vec<_>>(),
        })
    };
    let pose = |p: &Pose| {
        let values = p.values.iter().map(|(k, v)| (k.text(), json!(v)));
        json!({
            "id": p.id,
            "name": p.name,
            "values": values.collect::<Map<_, _>>(),
        })
    };
    let actor = |a: &Actor| {
        json!({
            "id": a.id,
            "name": a.name,
            "items": a.items,
            "channels": a.channels.iter().map(ChannelKey::text).collect::<Vec<_>>(),
            "active": a.active,
            "drivenActionsOff": a.driving_off,
            "onionSkin": a.onion,
            "actions": a.actions.iter().map(action).collect::<Vec<_>>(),
            "activePose": a.active_pose,
            "poses": a.poses.iter().map(pose).collect::<Vec<_>>(),
        })
    };
    json!({
        "current": actors.current,
        "autoFit": e.action_auto_fit,
        "onionSkinView": e.onion_view,
        "actors": actors.list.iter().map(actor).collect::<Vec<_>>(),
    })
    .to_string()
}
