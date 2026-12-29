//! Per-instance time (Replicators 2.0, RP2-Q09, provisional): each copy of
//! an animated prototype plays its animation at its own time, so a field
//! of windmills or flickering lights doesn't move in lockstep.
//!
//! A copy's time is `start + (now − start) · speed − offset`, where offset
//! is Time Offset plus a random share of Random Time and speed is Speed
//! plus a random share of ±Random Speed (both from the Instancer's Seed and
//! the copy's instance id, so a copy keeps its timing when other points
//! change). Loop wraps that time into the scene's range (Hold leaves it,
//! so curves hold their first and last keys). Times are rounded to whole
//! frames and the scene is posed once per distinct frame (at most
//! [`MAX_POSES`] per Instancer; past that, frames are grouped more
//! coarsely), so a thousand copies cost a handful of poses. Instancers
//! share the poses of one evaluation, and only the prototypes' channels
//! are posed.
//!
//! What follows the copy's time: the prototype's (and with Hierarchy its
//! children's) animated channels: transforms of children, light and
//! camera channels, and every other keyable item channel. The copy's own
//! placement comes from its point; with Use Source Transforms, the
//! prototype's own turn and size are read at the copy's time too (#1957).
//! Mesh deformation (a Mesh Stack's deformers, skin, caches) follows the
//! copy's time too (instance_time_mesh.rs); simulated cloth and smoke
//! still show the current time for every copy.
use crate::time_tick::Tick;
use crate::{Result, Scene};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Most scene poses one Instancer evaluates per frame.
pub const MAX_POSES: usize = 64;

/// How a copy's time behaves past the scene's range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeLoop {
    /// Times past the range hold the animation's first or last pose.
    #[default]
    Hold,
    /// Times wrap round to the range's start.
    Loop,
    /// Times bounce back and forth through the range.
    PingPong,
}

impl TimeLoop {
    pub const ALL: [TimeLoop; 3] = [TimeLoop::Hold, TimeLoop::Loop, TimeLoop::PingPong];
    pub fn label(self) -> &'static str {
        match self {
            TimeLoop::Hold => "Hold",
            TimeLoop::Loop => "Loop",
            TimeLoop::PingPong => "Ping-Pong",
        }
    }
}

/// An Instancer's per-instance time settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InstanceTime {
    /// Seconds every copy runs behind the scene.
    pub offset: f64,
    /// Up to this many more seconds behind, per copy at random.
    pub random_offset: f64,
    /// Percent of the scene's speed.
    pub speed: f64,
    /// ± percent, per copy at random.
    pub random_speed: f64,
    #[serde(rename = "loop")]
    pub looping: TimeLoop,
}

impl Default for InstanceTime {
    fn default() -> Self {
        Self {
            offset: 0.,
            random_offset: 0.,
            speed: 100.,
            random_speed: 0.,
            looping: TimeLoop::Hold,
        }
    }
}

impl InstanceTime {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn validate(&self) -> Result<()> {
        let finite = [
            self.offset,
            self.random_offset,
            self.speed,
            self.random_speed,
        ]
        .iter()
        .all(|v| v.is_finite());
        if !finite {
            return Err("Time settings must be finite".into());
        }
        if self.random_offset < 0. || self.random_speed < 0. || self.speed < 0. {
            return Err("Speed and the random ranges are 0 or more".into());
        }
        Ok(())
    }

    /// Copy `id`'s time when the scene is at `scene.time.current`, on a
    /// whole frame. `random(c)` is the copy's repeatable random value in
    /// [0, 1) for channel `c`.
    pub fn copy_time(&self, scene: &Scene, random: impl Fn(u64) -> f64) -> Tick {
        self.copy_time_with(scene, random, 0., 1.)
    }

    /// [`Self::copy_time`] with the point's own `time_offset` (seconds,
    /// added to the offset) and `time_scale` (a factor on the speed) from
    /// the point stream (point_set.rs).
    pub fn copy_time_with(
        &self,
        scene: &Scene,
        random: impl Fn(u64) -> f64,
        own_offset: f64,
        own_scale: f64,
    ) -> Tick {
        let time = &scene.time;
        let start = time.start.seconds();
        let end = time.end.seconds();
        let now = time.current.seconds();
        let speed = (self.speed + (random(12) * 2. - 1.) * self.random_speed).max(0.) / 100.
            * own_scale.max(0.);
        let offset = self.offset + random(11) * self.random_offset + own_offset;
        let mut t = start + (now - start) * speed - offset;
        let span = end - start;
        if span > 0. {
            match self.looping {
                TimeLoop::Hold => {}
                TimeLoop::Loop => t = start + (t - start).rem_euclid(span),
                TimeLoop::PingPong => {
                    let u = (t - start).rem_euclid(2. * span);
                    t = start + if u > span { 2. * span - u } else { u };
                }
            }
        }
        // The nearest whole frame.
        let half = Tick(time.rate.frame_duration().0 / 2);
        time.rate.snap(Tick::from_seconds(t) + half)
    }
}

/// The scene posed at each copy's time, each distinct time posed once.
pub(crate) struct Poses<'a> {
    scene: &'a Scene,
    posed: BTreeMap<Tick, Cow<'a, Scene>>,
}

impl<'a> Poses<'a> {
    /// Poses `scene` at `times` (one per copy); returns the poses and, per
    /// copy, the time it reads.
    ///
    /// Only the channels of `items` (the prototypes and their children,
    /// all a copy reads from its pose) are posed: posing every channel of
    /// a big scene once per copy time made an animated office of 91
    /// Instancers play at under 5 frames a second (2026-12-22). With none
    /// of them animated nothing is posed at all.
    pub(crate) fn new(
        scene: &'a Scene,
        times: &[Tick],
        items: &std::collections::HashSet<u64>,
    ) -> (Self, Vec<Tick>) {
        let times = bucket_times(times);
        let poses = Self::at_times(scene, times.iter().copied(), items);
        (poses, times)
    }

    /// The scene posed at each of `times`. Only the channels of `items`
    /// (the prototypes and their children: all a copy reads from its pose)
    /// are posed: posing every channel of a big scene for each copy time
    /// of each Instancer made an animated office of 91 Instancers play at
    /// under 5 frames a second (2026-12-22). With none of them animated
    /// nothing is posed at all.
    pub(crate) fn at_times(
        scene: &'a Scene,
        times: impl Iterator<Item = Tick>,
        items: &std::collections::HashSet<u64>,
    ) -> Self {
        let mut posed = BTreeMap::new();
        let animated = scene
            .animation
            .channels
            .iter()
            .any(|(k, c)| !c.curve.is_empty() && items.contains(&k.item));
        if !animated {
            return Self { scene, posed };
        }
        for t in times {
            posed.entry(t).or_insert_with(|| {
                if t == scene.time.current {
                    return Cow::Borrowed(scene);
                }
                let values = crate::animation::pose_values(scene, t, |id| items.contains(&id));
                let mut s = items_only(scene);
                crate::animation::write_values(&mut s, values);
                s.time.current = t;
                Cow::Owned(s)
            });
        }
        Self { scene, posed }
    }

    /// The scene at `time` (the document scene for a time not posed).
    pub(crate) fn at(&self, time: Tick) -> &Scene {
        self.posed.get(&time).map_or(self.scene, |s| s.as_ref())
    }
}

/// A scene with `scene`'s items, time, rig, simulated placements and live
/// drag and nothing else: what a copy reads from its pose (its prototype
/// and children, their Mesh Instance sources, and where they are), posed without copying the animation's keys,
/// the shader tree or the rest of a big scene for every copy time. (A
/// whole copy of an animated office cost a third of each playback frame,
/// 2026-12-22.)
fn items_only(scene: &Scene) -> Scene {
    let mut s = Scene {
        items: scene.items.clone(),
        next_id: scene.next_id,
        time: scene.time,
        physics_poses: scene.physics_poses.clone(),
        carried: scene.carried.clone(),
        ..Scene::default()
    };
    s.animation.rig = scene.animation.rig.clone();
    s.animation.setup = scene.animation.setup;
    s
}

pub(crate) fn bucket_times(times: &[Tick]) -> Vec<Tick> {
    let mut distinct = times.to_vec();
    distinct.sort_unstable();
    distinct.dedup();
    if distinct.len() <= MAX_POSES {
        return times.to_vec();
    }
    // Widen first so even opposite saturated ticks can share the range.
    let lo = i128::from(distinct[0].0);
    let hi = i128::from(distinct[distinct.len() - 1].0);
    let steps = (MAX_POSES - 1) as i128;
    let span = hi - lo;
    times
        .iter()
        .map(|t| {
            let bucket = ((i128::from(t.0) - lo) * steps + span / 2) / span;
            Tick((lo + bucket * span / steps) as i64)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pose_buckets_cap_samples_at_extreme_tick_values() {
        let times: Vec<_> = (0..=MAX_POSES * 2)
            .map(|i| {
                Tick(
                    ((i64::MIN as i128)
                        + (i as i128) * (u64::MAX as i128) / ((MAX_POSES * 2) as i128))
                        as i64,
                )
            })
            .collect();
        let buckets = bucket_times(&times);
        assert_eq!(buckets.first(), times.first());
        assert_eq!(buckets.last(), times.last());
        assert_eq!(
            buckets
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            MAX_POSES
        );
    }
}
