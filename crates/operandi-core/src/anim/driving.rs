//! What a channel plays while driven actions move it (spec DA-02..16).
//!
//! A driven action is played by its drivers: ordinary percentage channels,
//! where 0 is the action's first key and 1 its last. One driver's keys make
//! one [`Run`]. `actors/driven.rs` builds the runs of each channel.
use super::curve_mix::Source;
use crate::anim_curve::Curve;
use crate::time_tick::Tick;
use std::cmp::Reverse;
use std::sync::Arc;

/// One driver's keys playing one channel of its action.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub driver: Arc<Curve>,
    /// The driver's first and last key (DA-04).
    pub range: (Tick, Tick),
    /// The action's first and last key: 0% and 100% (DA-02).
    pub clip: (Tick, Tick),
    /// What the action plays on the channel at its own times.
    pub plays: Source,
}

impl Run {
    fn at(&self, t: Tick) -> f64 {
        let percent = self.driver.value_at(t.clamp(self.range.0, self.range.1));
        let (first, last) = self.clip;
        let into = (last.0 - first.0) as f64 * percent;
        self.plays.at(Tick(first.0 + into.round() as i64))
    }
}

/// Every run that holds one channel: the action highest in the actor's list
/// first, and of one action the driver added first. Never empty.
#[derive(Clone, Debug, PartialEq)]
pub struct Driving(pub(crate) Vec<Run>);

impl Driving {
    fn run_at(&self, t: Tick) -> Option<&Run> {
        let runs = || self.0.iter();
        // DA-05, DA-11: both ends belong to the range.
        let inside = runs().find(|r| r.range.0 <= t && t <= r.range.1);
        // DA-08: the one that ended last holds; of two, the one that
        // started earlier (DA-12). `rev` because `max_by_key` gives the last
        // of equals, and the highest should win.
        let ended = || {
            let over = runs().rev().filter(|r| r.range.1 < t);
            over.max_by_key(|r| (r.range.1, Reverse(r.range.0)))
        };
        let next = || runs().min_by_key(|r| r.range.0);
        inside.or_else(ended).or_else(next)
    }

    pub(crate) fn value_at(&self, t: Tick) -> f64 {
        self.run_at(t).map_or(0., |r| r.at(t))
    }

    /// The first and last time anything moves here.
    pub(crate) fn span(&self) -> Option<(Tick, Tick)> {
        let ranges = self.0.iter().map(|r| r.range);
        ranges.reduce(|(a, b), (x, y)| (a.min(x), b.max(y)))
    }
}
