//! Onion skinning (spec OS-01..14): see-through copies of an actor at
//! earlier and later times. This file holds an actor's settings, which are
//! saved with it, and works out the copies; the app draws them.
use super::{Action, Actor, Held};
use crate::time_tick::Tick;
use crate::{Editor, Result, Scene, animation};
use serde::{Deserialize, Serialize};

/// OS-02: the most copies each way.
pub const MOST_STEPS: u32 = 5;
/// OS-05: a copy never gets fainter than this.
pub const LEAST_ALPHA: f64 = 0.1;

/// Which times get a copy (OS-03).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkinMode {
    /// Every so many frames (OS-06).
    #[default]
    Frames,
    /// The active action's keys (OS-07).
    Keys,
    /// The actor's and the active action's markers (OS-08).
    Markers,
}

impl SkinMode {
    pub const NAMES: [(&'static str, SkinMode, &'static str); 3] = [
        ("frames", SkinMode::Frames, "Frames"),
        ("keys", SkinMode::Keys, "Keys"),
        ("markers", SkinMode::Markers, "Time Markers"),
    ];
}

/// Which of the actor's items get copies (OS-09).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkinItems {
    None,
    Selected,
    All,
}

impl SkinItems {
    pub const NAMES: [(&'static str, SkinItems, &'static str); 3] = [
        ("none", SkinItems::None, "None"),
        ("selected", SkinItems::Selected, "Selected"),
        ("all", SkinItems::All, "All"),
    ];
}

/// An actor's onion skinning. The starting values are OS-01's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnionSkin {
    pub enabled: bool,
    pub mode: SkinMode,
    pub before: u32,
    pub after: u32,
    /// Frames between copies, in Frames mode.
    pub frame_step: u32,
    pub color_before: [f64; 3],
    pub color_after: [f64; 3],
    pub alpha: f64,
    /// What each further copy loses of it.
    pub alpha_step: f64,
    /// How far each further copy goes towards grey.
    pub grey_step: f64,
    pub meshes: SkinItems,
    /// Items that aren't meshes.
    pub locators: SkinItems,
    /// The copies are redrawn once an edit is finished (OS-12).
    pub lazy: bool,
}

impl Default for OnionSkin {
    fn default() -> Self {
        OnionSkin {
            enabled: true,
            mode: SkinMode::Frames,
            before: 1,
            after: 1,
            frame_step: 5,
            color_before: [0.5, 1., 0.5],
            color_after: [0.5, 0.5, 1.],
            alpha: 0.3,
            alpha_step: 0.1,
            grey_step: 0.2,
            meshes: SkinItems::All,
            locators: SkinItems::Selected,
            lazy: true,
        }
    }
}

/// Which actors' copies show, in every scene (OS-11).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkinActors {
    Off,
    #[default]
    Active,
    All,
}

impl SkinActors {
    pub const NAMES: [(&'static str, SkinActors, &'static str); 3] = [
        ("off", SkinActors::Off, "Off"),
        ("active", SkinActors::Active, "Active Actor"),
        ("all", SkinActors::All, "All Actors"),
    ];
}

/// The app-wide choices (OS-11): a preference, not scene data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OnionView {
    pub actors: SkinActors,
    /// In every 3D view, not just the active one.
    pub every_view: bool,
}

/// One copy: the actor at `time`, in `color` at `alpha`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    pub time: Tick,
    pub color: [f64; 3],
    pub alpha: f64,
}

impl OnionSkin {
    fn validate(&self) -> Result<()> {
        if self.before > MOST_STEPS || self.after > MOST_STEPS {
            return Err(format!("Onion skins go up to {MOST_STEPS} steps each way"));
        }
        if self.frame_step == 0 {
            return Err("The frame step is at least 1".into());
        }
        let shares = [self.alpha, self.alpha_step, self.grey_step];
        let colours = self.color_before.iter().chain(&self.color_after);
        if !shares.iter().chain(colours).all(|v| (0. ..=1.).contains(v)) {
            return Err("Onion skin colors, alpha and steps are from 0 to 1".into());
        }
        Ok(())
    }

    /// Copy `n`, counted from 1, in `color` (OS-05).
    fn faded(&self, n: usize, color: [f64; 3], time: Tick) -> Skin {
        let further = n.saturating_sub(1) as f64;
        let [r, g, b] = color;
        let grey = 0.299 * r + 0.587 * g + 0.114 * b;
        let share = (further * self.grey_step).min(1.);
        Skin {
            time,
            color: color.map(|c| c + (grey - c) * share),
            alpha: (self.alpha - further * self.alpha_step).max(LEAST_ALPHA),
        }
    }
}

/// Every key time of what gets the edits of `action` (OS-07): its active
/// layer, else the action itself.
fn key_times(action: &Action) -> Vec<Tick> {
    let values = action
        .edited_layer()
        .map_or(&action.values, |layer| &layer.values);
    let curves = values.values().filter_map(Held::curve);
    curves.flat_map(|c| c.times()).collect()
}

impl Scene {
    /// The copies `actor` shows now, the nearest first on each side; none
    /// with no action active (OS-10).
    pub fn onion_skins(&self, actor: &Actor) -> Vec<Skin> {
        let Some(onion) = actor.onion.as_ref().filter(|o| o.enabled) else {
            return Vec::new();
        };
        let Some(action) = actor.active_action() else {
            return Vec::new();
        };
        let now = self.time.current;
        let (before, after) = (onion.before as usize, onion.after as usize);
        let (earlier, later): (Vec<Tick>, Vec<Tick>) = match onion.mode {
            SkinMode::Frames => {
                let step = self.time.rate.frame_duration().0 * i64::from(onion.frame_step);
                let at = |n: usize, way: i64| now + Tick(way * step * n as i64);
                let times = |most: usize, way| (1..=most).map(|n| at(n, way)).collect();
                (times(before, -1), times(after, 1))
            }
            mode => {
                let mut times = match mode {
                    SkinMode::Keys => key_times(action),
                    _ => {
                        let owners = [Some(actor.id), Some(action.id)];
                        let all = self.animation.markers.iter();
                        all.filter(|m| owners.contains(&m.owner))
                            .map(|m| m.time)
                            .collect()
                    }
                };
                times.sort();
                times.dedup();
                // One at the current time is the actor itself.
                let earlier = times.iter().rev().filter(|t| **t < now).take(before);
                let later = times.iter().filter(|t| **t > now).take(after);
                (earlier.copied().collect(), later.copied().collect())
            }
        };
        let side = |times: Vec<Tick>, color| {
            let numbered = times.into_iter().enumerate();
            numbered.map(move |(i, t)| onion.faded(i + 1, color, t))
        };
        side(earlier, onion.color_before)
            .chain(side(later, onion.color_after))
            .collect()
    }

    /// The items of `actor` that get copies (OS-09): its own members that
    /// are asked for. Hidden ones don't, which is ours on purpose.
    pub fn onion_items(&self, actor: &Actor) -> Vec<u64> {
        let Some(onion) = &actor.onion else {
            return Vec::new();
        };
        let selected = self.selected_items();
        let shown = |id: &u64| {
            let Some(item) = self.item(*id) else {
                return false;
            };
            let which = match item.is_mesh() {
                true => onion.meshes,
                false => onion.locators,
            };
            let asked = match which {
                SkinItems::None => false,
                SkinItems::Selected => selected.contains(id),
                SkinItems::All => true,
            };
            asked && item.visible && !self.is_display_hidden(*id)
        };
        actor.items.iter().copied().filter(shown).collect()
    }
}

/// The markers of the actor or actions `owners` go with them.
pub(super) fn drop_markers(scene: &mut Scene, owners: &[u64]) {
    let gone = |id: u64| owners.contains(&id);
    let markers = &mut scene.animation.markers;
    markers.retain(|m| !m.owner.is_some_and(gone));
}

/// `new` gets copies of the markers `old` has in `from`.
pub(super) fn copy_markers(scene: &mut Scene, from: &[animation::Marker], (old, new): (u64, u64)) {
    for marker in from.iter().filter(|m| m.owner == Some(old)) {
        let markers = &mut scene.animation.markers;
        let id = markers.iter().map(|m| m.id).max().unwrap_or(0) + 1;
        markers.push(animation::Marker {
            id,
            owner: Some(new),
            ..marker.clone()
        });
    }
}

impl Editor {
    /// OS-01: gives the actor onion skinning, at the starting values.
    pub fn assign_onion(&mut self, actor: u64) -> Result<()> {
        if self.scene.actor_or_current(Some(actor))?.onion.is_some() {
            return Err("The actor has onion skinning already".into());
        }
        self.anim_step("Add Onion Skinning", |e| {
            e.scene.animation.actors.actor_mut(actor)?.onion = Some(OnionSkin::default());
            Ok(true)
        })
    }

    pub fn remove_onion(&mut self, actor: u64) -> Result<()> {
        if self.scene.actor_or_current(Some(actor))?.onion.is_none() {
            return Err("The actor has no onion skinning".into());
        }
        self.anim_step("Remove Onion Skinning", |e| {
            e.scene.animation.actors.actor_mut(actor)?.onion = None;
            Ok(true)
        })
    }

    /// OS-13: one undo step for the settings `edit` changes together.
    pub fn edit_onion(
        &mut self,
        actor: u64,
        edit: impl FnOnce(&mut OnionSkin) -> Result<()>,
    ) -> Result<()> {
        let found = &self.scene.actor_or_current(Some(actor))?.onion;
        let mut onion = found.clone().ok_or("Add onion skinning first")?;
        let before = onion.clone();
        edit(&mut onion)?;
        onion.validate()?;
        if onion == before {
            return Ok(());
        }
        self.anim_step("Onion Skinning", |e| {
            e.scene.animation.actors.actor_mut(actor)?.onion = Some(onion);
            Ok(true)
        })
    }
}
