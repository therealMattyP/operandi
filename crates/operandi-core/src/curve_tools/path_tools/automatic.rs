//! Automatic for Curve Extrude and Curve Clone in a Mesh Stack
//! (CURVE-EXTRUDE-SECTIONS, CES-20..27, measured 2026-12-31): the path is
//! walked in steps, and every length is a share of the whole path.
//!
//! Measured: the smallest and the largest step for a Smoothing Angle, that a
//! step on a dead straight span is the smallest one, and how the last two
//! steps fit the path's end. Ours, because how the reference picks a step in
//! between isn't known (CES-23, 26): a step ends where the path has turned
//! by twice the Smoothing Angle. On even bends that gives the same number of
//! steps, elsewhere mostly a few fewer.
use super::{LIVE_STEPS, LengthList, PathShape};
use glam::DVec3;

/// From this Smoothing Angle (radians) up: a span takes at most so many
/// steps, and at least so many (CES-21).
const STEPS_PER_SPAN: [(f64, f64, f64); 6] = [
    (0.4, 7., 2.),
    (0.1, 8., 3.),
    (0.05, 12., 4.),
    (0.03, 15., 5.),
    (0.01, 18., 6.),
    (0., 20., 8.),
];
/// A step turns by this many Smoothing Angles (ours, CES-23).
const TURN_PER_STEP: f64 = 2.;
/// A span turning less than this in all (radians) is dead straight.
const STRAIGHT: f64 = 1e-6;
/// Shares and angles this close are the same.
const SAME: f64 = 1e-9;

/// The sections' places in the run `from`..`to` (shares of the path's
/// length; on a closed path `to` may pass 1), both ends included, as curve
/// parameters. `whole` says the run comes back to where a closed path
/// starts; `angle` is the Smoothing Angle in radians.
pub(super) fn places(
    shape: &PathShape,
    (from, to): (f64, f64),
    whole: bool,
    angle: f64,
) -> Vec<f64> {
    let walk = Walk::new(shape, angle);
    let (smallest, largest) = walk.limits(angle);
    let fits_end = whole || (to - 1.).abs() < SAME;
    let mut shares = vec![from];
    let mut at = from;
    while to - at > SAME {
        let mut next = at + walk.step(at).clamp(smallest, largest);
        let rest = to - next;
        if fits_end && rest > -SAME {
            if rest < smallest / 2. - SAME {
                next = to;
            } else if rest < smallest - SAME {
                next = to - smallest;
            }
        }
        at = if to - next > SAME { next } else { to };
        shares.push(at);
    }
    shares.into_iter().map(|share| walk.place(share)).collect()
}

struct Walk {
    list: LengthList,
    spans: usize,
    /// How far the path has turned up to each of the list's places.
    turned: Vec<f64>,
    turn_per_step: f64,
}

impl Walk {
    fn new(shape: &PathShape, angle: f64) -> Self {
        let mut points = shape.sample(LIVE_STEPS);
        if shape.closed() {
            points.push(points[0]);
        }
        let ways: Vec<DVec3> = points.windows(2).map(|w| w[1] - w[0]).collect();
        let mut turned = vec![0.; points.len()];
        for k in 1..points.len() {
            // A corner between two spans is not a bend (CES-25).
            let bend = if k < ways.len() && !k.is_multiple_of(LIVE_STEPS) {
                ways[k - 1]
                    .cross(ways[k])
                    .length()
                    .atan2(ways[k - 1].dot(ways[k]))
            } else {
                0.
            };
            turned[k] = turned[k - 1] + bend;
        }
        Self {
            list: LengthList::of(shape),
            spans: shape.spans(),
            turned,
            turn_per_step: angle * TURN_PER_STEP,
        }
    }

    /// The smallest and the largest step (CES-21).
    fn limits(&self, angle: f64) -> (f64, f64) {
        let row = STEPS_PER_SPAN
            .iter()
            .find(|(from, ..)| angle >= from - SAME);
        let &(_, most, fewest) = row.unwrap_or(&STEPS_PER_SPAN[STEPS_PER_SPAN.len() - 1]);
        let spans = self.spans as f64;
        (1. / (spans * most), 1. / (spans * fewest))
    }

    /// How far to go from `share` before Smallest and Largest: 0 on a dead
    /// straight span, else until the path has turned enough.
    fn step(&self, share: f64) -> f64 {
        let place = self.place(share.rem_euclid(1.));
        let span = (place as usize).min(self.spans - 1);
        let first = span * LIVE_STEPS;
        if self.turned[first + LIVE_STEPS] - self.turned[first] < STRAIGHT {
            return 0.;
        }
        let k = place * LIVE_STEPS as f64;
        let before = (k as usize).min(self.turned.len() - 2);
        let part = k - before as f64;
        let here = self.turned[before] * (1. - part) + self.turned[before + 1] * part;
        let last = self.turned.len() - 1;
        let all = self.turned[last];
        // Past the end of a closed path the walk goes on round it.
        let wanted = here + self.turn_per_step;
        let (laps, wanted) = if wanted > all {
            (1., wanted - all)
        } else {
            (0., wanted)
        };
        let end = self.turned.partition_point(|&t| t < wanted).min(last);
        laps + self.list.share(end) - share.rem_euclid(1.)
    }

    /// The curve parameter at `share`, going on round a closed path.
    fn place(&self, share: f64) -> f64 {
        if share <= 1. {
            return self.list.param(share);
        }
        share.floor() * self.spans as f64 + self.list.param(share.fract())
    }
}
