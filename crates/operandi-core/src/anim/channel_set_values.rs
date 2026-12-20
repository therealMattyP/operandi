//! Batch channel edit (FreeHaul stage 1): `operandi.channel.setValues`
//! sets many number channels, each to its own value, as ONE undo step.
//! Channel Haul records one of these when a drag ends, so a drag over a
//! thousand channels is one command line and one checkpoint, never one
//! step per channel per frame (UIC-53: one drag = one undo step).
//!
//! Every channel goes through the same checks as a single edit
//! ([`refusal`]): a locked channel (CHL-97), a driven one (CHL-98) or a
//! locked item (Assembly > Lock) refuses the whole command, so a script
//! sees the same answers as the Channels panel. Only numbers: text and
//! item-reference channels can't be set here.
use crate::animation::{self, ChannelKey};
use crate::time_tick::Tick;
use crate::{Editor, Result, Scene};
use serde_json::{Map, Value};

type Args = Map<String, Value>;

/// The undo step's name.
pub const STEP_LABEL: &str = "Channel Haul";

/// Why `key` can't be set to a number now, if it can't.
pub fn refusal(scene: &Scene, key: &ChannelKey) -> Option<String> {
    let name = key.text();
    if animation::read(scene, key).is_none() {
        return Some(format!("No channel {name}"));
    }
    if !animation::keyable(scene, key.item, &key.channel) {
        return Some(format!("Channel {name} isn't a number"));
    }
    if scene.is_channel_locked(key) {
        return Some(format!("Channel {name} is locked (Unlock it first)"));
    }
    if crate::rig::driven_by(scene, key.item, &key.channel).is_some() {
        return Some(format!("Channel {name} is driven"));
    }
    scene.refuse_locked(&[key.item]).err()
}

/// `value` kept inside the channel's own limits (a Texture Locator's Size
/// stops at 1 mm, as Item Transform does).
fn limited(scene: &Scene, key: &ChannelKey, value: f64) -> f64 {
    let Some((group, axis)) = animation::transform_part(&key.channel) else {
        return value;
    };
    match scene.item(key.item) {
        Some(item) if group == "scl" && item.texture_locator().is_some() => {
            let mut scale = item.transform.scale;
            scale[axis] = value;
            crate::texture_locator::clamp_size(scale)[axis]
        }
        _ => value,
    }
}

/// Writes `value` into `key` with no undo step (a drag's preview), after
/// the same checks and limits as [`run`].
pub fn write_checked(scene: &mut Scene, key: &ChannelKey, value: f64) -> Result<()> {
    if let Some(why) = refusal(scene, key) {
        return Err(why);
    }
    let value = limited(scene, key, value);
    animation::write(scene, key, value)
}

/// The command line that sets `pairs` with keys landing at `time`.
pub fn line(pairs: &[(ChannelKey, f64)], time: Tick) -> String {
    let channels: Vec<String> = pairs.iter().map(|(k, _)| k.text()).collect();
    let values: Vec<String> = pairs.iter().map(|(_, v)| v.to_string()).collect();
    format!(
        "operandi.channel.setValues channels:{} values:{} time:{}",
        channels.join(","),
        values.join(","),
        time.seconds()
    )
}

/// `values:1,2.5,-3` (or a JSON list) as numbers.
fn values_arg(a: &Args) -> Result<Vec<f64>> {
    let parse = |t: &str| {
        t.trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("values are numbers, not \"{}\"", t.trim()))
    };
    match a.get("values") {
        Some(Value::String(s)) => s.split(',').map(parse).collect(),
        Some(Value::Array(v)) => v
            .iter()
            .map(|x| {
                x.as_f64()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| "values are numbers".to_string())
            })
            .collect(),
        Some(Value::Number(n)) => n
            .as_f64()
            .map(|v| vec![v])
            .ok_or_else(|| "values are numbers".to_string()),
        _ => Err("Give values".into()),
    }
}

/// `time:` (seconds), the key time the drag ended at.
fn time_arg(a: &Args) -> Result<Option<Tick>> {
    match a.get("time") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            .filter(|s| s.is_finite())
            .map(|s| Some(Tick::from_seconds(s)))
            .ok_or_else(|| "time must be a number of seconds".into()),
    }
}

/// `operandi.channel.setValues channels:<..> values:<..> [time:<s>]`: one
/// undo step ("Channel Haul"), none when every value is already there.
/// `time` is where Auto Key puts keys (the key time when the drag ended),
/// so a replayed line keys where the drag did.
pub fn run(e: &mut Editor, _name: &str, a: &Args) -> Result<Option<crate::Command>> {
    let list = crate::channel_sets::channels(e, a)?;
    let values = values_arg(a)?;
    if list.is_empty() {
        return Err("Name channels to set".into());
    }
    if list.len() != values.len() {
        return Err(format!(
            "Give one value per channel ({} channels, {} values)",
            list.len(),
            values.len()
        ));
    }
    if let Some(why) = list.iter().find_map(|k| refusal(&e.scene, k)) {
        return Err(why);
    }
    let pairs: Vec<(ChannelKey, f64)> = list
        .into_iter()
        .zip(values)
        .map(|(k, v)| {
            let v = limited(&e.scene, &k, v);
            (k, v)
        })
        .collect();
    let saved = e.anim.key_time;
    if let Some(t) = time_arg(a)? {
        e.anim.key_time = Some(t).filter(|t| *t != e.scene.time.current);
    }
    let result = e.write_channels(STEP_LABEL, pairs);
    e.anim.key_time = saved;
    result.map(|()| None)
}
