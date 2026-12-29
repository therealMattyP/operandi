//! `operandi.key.addMany` (#1965): many keys on many channels of one item
//! as one undo step, for scripts that write whole animations (a sprung
//! settle with a key on every turn) without one call per key.
//!
//! Acceptance criteria:
//! 1. Every key given lands on its channel at its frame with its value;
//!    a key at a frame that has one replaces its value.
//! 2. All of them are one undo step; undo takes every key away, redo
//!    puts them back.
//! 3. `slope` sets both sides of each new key (as `operandi.key.slope`).
//! 4. An unknown item or channel, a channel that can't hold keys, an
//!    empty list or a value that isn't a finite number is refused and
//!    nothing changes.
use crate::anim_curve::{Curve, Slope};
use crate::animation::{self, AnimChannel, ChannelKey};
use crate::time_tick::Tick;
use crate::{Editor, Result};
use serde_json::{Map, Value};

/// Most keys one call writes.
pub const MAX_KEYS: usize = 1_000_000;

/// One channel's keys: (time, value) pairs.
pub type ChannelKeys = (ChannelKey, Vec<(Tick, f64)>);

impl Editor {
    /// Puts every key of `list` on its channel as one undo step "Add
    /// Keys", each side's slope `slope` when given. Returns how many keys
    /// were written.
    pub fn add_keys(&mut self, list: Vec<ChannelKeys>, slope: Option<Slope>) -> Result<usize> {
        let count: usize = list.iter().map(|(_, keys)| keys.len()).sum();
        if count == 0 {
            return Err("Give at least one key".into());
        }
        if count > MAX_KEYS {
            return Err(format!("At most {MAX_KEYS} keys in one call"));
        }
        let mut prepared = Vec::with_capacity(list.len());
        for (channel, keys) in list {
            if !self.scene.owns_channels(channel.item) {
                return Err(format!("No item {}", channel.item));
            }
            let now = animation::read(&self.scene, &channel)
                .ok_or_else(|| format!("{} has no value", channel.channel))?;
            if channel.transform_part().is_none()
                && !animation::keyable(&self.scene, channel.item, &channel.channel)
            {
                return Err(animation::cannot_key(&self.scene, &channel));
            }
            if let Some((_, v)) = keys.iter().find(|(_, v)| !v.is_finite()) {
                return Err(format!("{}: {v} isn't a number", channel.channel));
            }
            let stepped = animation::is_stepped(&self.scene, &channel);
            prepared.push((channel, keys, now, stepped));
        }
        let snap = self.scene.animation.settings.snap;
        let rate = self.scene.time.rate;
        self.anim_step("Add Keys", move |e| {
            for (channel, keys, now, stepped) in prepared {
                let c = e
                    .scene
                    .animation
                    .channels
                    .entry(channel)
                    .or_insert_with(|| AnimChannel {
                        curve: Curve {
                            keys: Default::default(),
                            stepped,
                            ..Default::default()
                        },
                        rest: now,
                    });
                for (t, v) in keys {
                    let t = if snap {
                        animation::nearest_frame(rate, t)
                    } else {
                        t
                    };
                    c.curve.set_own(t, v);
                    if let Some(slope) = slope
                        && let Some(i) = c.curve.key_at(t)
                    {
                        let key = &mut c.curve.keys[i];
                        key.slope_in = slope;
                        key.slope_out = slope;
                    }
                }
            }
            animation::repose(&mut e.scene);
            Ok(true)
        })?;
        Ok(count)
    }
}

/// The registry entry's handler: the keys are written here; no command
/// is left to dispatch.
pub(crate) fn command(
    e: &mut Editor,
    _: &str,
    a: &Map<String, Value>,
) -> Result<Option<crate::Command>> {
    run(e, a).map(|()| None)
}

/// The command's arguments as channel key lists: `item`, `keys` (an
/// object of channel name to `[[frame, value], ...]`), optional `slope`.
fn run(e: &mut Editor, a: &Map<String, Value>) -> Result<()> {
    let item = crate::command_exec::opt_u64(a, "item")?
        .or(e.scene.selection.item)
        .ok_or("Give item: (or select one)")?;
    let keys = match a.get("keys") {
        Some(Value::String(text)) => {
            serde_json::from_str::<Value>(text).map_err(|err| format!("keys: {err}"))?
        }
        Some(v) => v.clone(),
        None => return Err("keys is required".into()),
    };
    let Value::Object(by_channel) = keys else {
        return Err("keys is an object of channel name to [[frame, value], ...]".into());
    };
    let rate = e.scene.time.rate;
    let mut list = Vec::with_capacity(by_channel.len());
    for (name, pairs) in by_channel {
        let pairs = pairs
            .as_array()
            .ok_or_else(|| format!("keys.{name} is a list of [frame, value]"))?;
        let keys = pairs
            .iter()
            .map(|p| match p.as_array().map(Vec::as_slice) {
                Some([f, v]) => match (f.as_f64(), v.as_f64()) {
                    (Some(f), Some(v)) if f.is_finite() => Ok((animation::at_frames(rate, f), v)),
                    _ => Err(format!("keys.{name}: [frame, value] are numbers")),
                },
                _ => Err(format!("keys.{name}: each key is [frame, value]")),
            })
            .collect::<Result<Vec<_>>>()?;
        list.push((ChannelKey::new(item, &name), keys));
    }
    let slope = match a.get("slope").and_then(Value::as_str) {
        None => None,
        Some(w) => Some(Slope::parse(w).ok_or_else(|| {
            format!("slope is auto, smoothFlat, autoFlat, flat, linear, stepped or manual, not {w}")
        })?),
    };
    e.add_keys(list, slope).map(|_| ())
}
