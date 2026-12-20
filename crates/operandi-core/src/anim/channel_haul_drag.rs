//! Channel Haul's drag (FreeHaul stage 1): one drag is one transaction
//! (UIC-53: one drag, one undo step). The tool's slot is
//! `tools/channel_haul_session.rs`; the drag lives here, in
//! `AnimSession::channel_haul_drag`, beside the channel selection it reads.
//! - press: the drag keeps a copy of the scene and each channel's start;
//! - motion: the values are previewed straight into the scene, with no
//!   history at all (no checkpoint, so redo and Max Undo are untouched);
//! - release: the scene goes back to the copy and ONE
//!   `operandi.channel.setValues` line is handed to the caller to run, or
//!   nothing when every value ended where it started;
//! - cancel (Esc, focus loss, any command, a time change or a document
//!   switch arriving mid-drag): the scene goes back to the copy and
//!   history is as it was.
use crate::animation::ChannelKey;
use crate::haul::{Axis, Button, Pair, Tracker};
use crate::time_tick::Tick;
use crate::{Editor, Scene};

/// How far one pixel moves a channel: `per_px` in the channel's stored
/// units, rounded to whole numbers when `whole` (the Channels panel's
/// Value-column rates, `channels_list_values::drag_step`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HaulRate {
    pub per_px: f64,
    pub whole: bool,
}

/// One channel a held drag moves.
#[derive(Clone, Debug, PartialEq)]
pub struct HaulTarget {
    pub key: ChannelKey,
    pub axis: Axis,
    pub start: f64,
    pub rate: HaulRate,
}

/// A held Channel Haul drag.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelDrag {
    button: Button,
    tracker: Tracker,
    /// The scene at the press: cancel and release go back to it.
    start: Scene,
    targets: Vec<HaulTarget>,
    /// The tracker's distance at the last motion, so a speed change only
    /// affects motion from then on (no jump when Shift goes down).
    last: f32,
    /// Speed-scaled pixels moved so far along the locked axis.
    moved: f64,
}

impl ChannelDrag {
    /// Each target's value for the distance moved so far.
    fn values(&self) -> impl Iterator<Item = (&HaulTarget, f64)> + '_ {
        let axis = self.tracker.axis;
        self.targets.iter().map(move |t| {
            if Some(t.axis) != axis {
                return (t, t.start);
            }
            let v = t.start + self.moved * t.rate.per_px;
            (t, if t.rate.whole { v.round() } else { v })
        })
    }
}

/// The targets a press of `button` drags: the haul targets assigned to
/// it, minus the ones a single edit would refuse (locked, driven, locked
/// item, not a number), each with its start value and rate.
fn press_targets(
    e: &Editor,
    button: Button,
    rate: &dyn Fn(&Scene, &ChannelKey) -> HaulRate,
) -> Vec<HaulTarget> {
    let items = e.scene.selected_items();
    crate::haul_assign::haul_targets(&e.scene, &e.anim.selected_channels, &items)
        .into_iter()
        .filter(|(_, slot)| slot.button == button)
        .filter(|(key, _)| crate::anim::channel_set_values::refusal(&e.scene, key).is_none())
        .filter_map(|(key, slot)| {
            let start = crate::animation::read(&e.scene, &key)?;
            let rate = rate(&e.scene, &key);
            Some(HaulTarget {
                key,
                axis: slot.axis,
                start,
                rate,
            })
        })
        .collect()
}

/// The tracker's value pair: which directions this drag has channels on.
fn pair_for(targets: &[HaulTarget]) -> Pair {
    let has = |axis| {
        targets
            .iter()
            .any(|t| t.axis == axis)
            .then(|| "channel".to_string())
    };
    Pair {
        sideways: has(Axis::Sideways),
        up: has(Axis::Up),
    }
}

impl Editor {
    /// A press of `button` at screen point `at` (y down) while Channel
    /// Haul is on. Starts a drag and answers true when the button drives
    /// at least one editable channel; false (nothing happens, UIC-78)
    /// otherwise, or when the tool is off or a drag is already held.
    pub fn channel_haul_press(
        &mut self,
        button: Button,
        at: [f32; 2],
        rate: &dyn Fn(&Scene, &ChannelKey) -> HaulRate,
    ) -> bool {
        if self.session.channel_haul.is_none() || self.anim.channel_haul_drag.is_some() {
            return false;
        }
        let targets = press_targets(self, button, rate);
        if targets.is_empty() {
            return false;
        }
        let mut tracker = Tracker::new(at, &pair_for(&targets));
        // OH-01/OH-10: choose the gesture's direction even for one assigned axis,
        // so drift across that axis during an unassigned drag can't change a value.
        tracker.axis = None;
        let drag = ChannelDrag {
            button,
            tracker,
            start: self.scene.clone(),
            targets,
            last: 0.,
            moved: 0.,
        };
        self.anim.channel_haul_drag = Some(drag);
        true
    }

    /// The channels the held drag moves (for the overlay), if one is held.
    pub fn channel_haul_targets(&self) -> Option<&[HaulTarget]> {
        self.anim
            .channel_haul_drag
            .as_ref()
            .map(|d| d.targets.as_slice())
    }

    /// The button the held drag started with, if one is held.
    pub fn channel_haul_button(&self) -> Option<Button> {
        self.anim.channel_haul_drag.as_ref().map(|d| d.button)
    }

    /// The pointer moved to `at` during a held drag; `speed` scales the
    /// motion from here on (UIC-53: Shift 10 times faster, Ctrl 10 times
    /// slower) and `feel` is the user's drag feel (DF-01). Previews the
    /// new values with no undo step. Answers whether the scene changed.
    pub fn channel_haul_motion(
        &mut self,
        at: [f32; 2],
        speed: f64,
        feel: &crate::haul::Feel,
    ) -> bool {
        let Some(drag) = self.anim.channel_haul_drag.as_mut() else {
            return false;
        };
        let Some((_, distance)) = drag.tracker.update(at, feel) else {
            return false;
        };
        drag.moved += f64::from(distance - drag.last) * speed;
        drag.last = distance;
        let values: Vec<(ChannelKey, f64)> =
            drag.values().map(|(t, v)| (t.key.clone(), v)).collect();
        let mut changed = false;
        for (key, v) in values {
            if crate::animation::read(&self.scene, &key) == Some(v) {
                continue;
            }
            // Checked when the drag started; a refusal now (a lock from a
            // script mid-drag) just leaves that channel where it is.
            changed |=
                crate::anim::channel_set_values::write_checked(&mut self.scene, &key, v).is_ok();
        }
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    /// Ends the held drag: the scene goes back to how it was at the press
    /// and the answer is the one command line that makes the drag's
    /// change (run it to record ONE undo step), or `None` when no value
    /// moved or no drag was held.
    pub fn channel_haul_release(&mut self) -> Option<String> {
        let drag = self.anim.channel_haul_drag.take()?;
        let pairs: Vec<(ChannelKey, f64)> = drag
            .values()
            .filter(|(t, v)| *v != t.start)
            .map(|(t, v)| (t.key.clone(), v))
            .collect();
        self.scene = drag.start;
        self.revision = self.revision.wrapping_add(1);
        let time: Tick = self.key_time();
        (!pairs.is_empty()).then(|| crate::anim::channel_set_values::line(&pairs, time))
    }

    /// Cancels a held drag (Esc, focus loss, or anything else arriving
    /// before its release): the scene goes back to how it was at the
    /// press; history was never touched. Does nothing with no drag held.
    pub fn cancel_channel_haul_drag(&mut self) {
        let Some(drag) = self.anim.channel_haul_drag.take() else {
            return;
        };
        self.scene = drag.start;
        self.revision = self.revision.wrapping_add(1);
    }
}
