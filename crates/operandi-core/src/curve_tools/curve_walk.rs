//! Where the Freeze step in a Mesh Stack cuts an open curve (FREEZE-CURVES,
//! FZC-01..12, measured 2026-12-31). Places are in the curve's own
//! parameter: 2.5 is half way through the third span.
//!
//! With Fixed Spans on every span gets the same even steps. With it off the
//! cut walks along the curve: a step ends where the curve has turned by
//! twice the Curve Refinement Angle, but is never longer than 1/7 or
//! shorter than 1/18 of a span. Smooth points of the curve don't stop the
//! walk, corners do. From 0.3 radians up that is 7 even steps in every span
//! that bends, exactly as measured. Below, it is close, not exact: how the
//! reference picks the step within about 1.8 to 2.1 times the angle isn't
//! known (FZC-10), and it may have a point more on sharp bends.
//!
//! Ours (FZC-13): an S-shaped span always gets points, and the end of a
//! straight span is always hit.
use super::curves::{CurveKind, sample_spans, span_count};
use glam::DVec3;

/// The fewest steps a span gets with Fixed Spans (FZC-01).
const FEWEST_FIXED: f64 = 3.;
/// Longest and shortest step of the walk, in spans (FZC-10).
const LONGEST: f64 = 1. / 7.;
const SHORTEST: f64 = 1. / 18.;
/// A rest shorter than this at the end joins the last step (FZC-12).
const LAST_REST: f64 = 1. / 36.;
/// A step turns by this many Curve Refinement Angles (FZC-10).
const TURN_PER_STEP: f64 = 2.;
/// Places tried between the shortest and the longest step.
const STEP_TRIES: usize = 48;
/// Two directions this close (radians) are one: no corner, no bend.
const SAME_WAY: f64 = 1e-5;
/// Places this close are the same.
const SAME_PLACE: f64 = 1e-9;

/// A curve cut into straight pieces: its points, and where each lies in the
/// curve's parameter.
pub(crate) struct Cut {
    pub(crate) points: Vec<DVec3>,
    pub(crate) places: Vec<f64>,
}

/// Cut the open curve through `points`; `None` with too few points for a
/// curve. `angle` is the Curve Refinement Angle in radians, above 0.
pub(crate) fn cut_open(points: &[DVec3], kind: CurveKind, fixed: bool, angle: f64) -> Option<Cut> {
    let spans = Spans::of(points, kind)?;
    let count = spans.0.len();
    let places = if fixed {
        let steps = (std::f64::consts::PI / angle + SAME_PLACE)
            .floor()
            .max(FEWEST_FIXED) as usize;
        (0..=count * steps)
            .map(|i| i as f64 / steps as f64)
            .collect()
    } else {
        spans.walk(angle * TURN_PER_STEP)
    };
    let points = places.iter().map(|&s| spans.at(s)).collect();
    Some(Cut { points, places })
}

/// A curve's spans, each as the cubic `a + bt + ct² + dt³`. Every curve kind
/// is one, so four of a span's points give it exactly.
struct Spans(Vec<[DVec3; 4]>);

impl Spans {
    fn of(points: &[DVec3], kind: CurveKind) -> Option<Self> {
        let count = span_count(points, kind, false);
        let thirds = sample_spans(points, kind, false, &|_| 3);
        if count == 0 || thirds.len() != 3 * count + 1 {
            return None;
        }
        let cubic = |i: usize| {
            let [p, q, r, s] = [0, 1, 2, 3].map(|k| thirds[3 * i + k]);
            let b = (p * -11. + q * 18. - r * 9. + s * 2.) / 2.;
            let c = (p * 2. - q * 5. + r * 4. - s) * 4.5;
            let d = (s - p + (q - r) * 3.) * 4.5;
            [p, b, c, d]
        };
        Some(Self((0..count).map(cubic).collect()))
    }

    /// The span `place` lies in, and how far along it. A point between two
    /// spans belongs to the later one, or with `before` to the earlier.
    fn locate(&self, place: f64, before: bool) -> (&[DVec3; 4], f64) {
        let mut i = place.floor() as usize;
        if before && i > 0 && place == place.floor() {
            i -= 1;
        }
        let i = i.min(self.0.len() - 1);
        (&self.0[i], place - i as f64)
    }

    fn at(&self, place: f64) -> DVec3 {
        let ([a, b, c, d], t) = self.locate(place, false);
        *a + (*b + (*c + *d * t) * t) * t
    }

    /// Which way the curve runs at `place`: leaving it, or with `before`
    /// arriving there. Where a handle lies on its point the curve has no
    /// speed, and the way it bends off counts.
    fn direction(&self, place: f64, before: bool) -> DVec3 {
        let ([_, b, c, d], t) = self.locate(place, before);
        let size = b.length() + c.length() + d.length();
        let still = |v: DVec3| v.length() <= size * SAME_PLACE;
        let speed = *b + (*c * 2. + *d * (3. * t)) * t;
        if !still(speed) {
            return speed.normalize_or_zero();
        }
        let bend = *c * 2. + *d * (6. * t);
        if still(bend) {
            return d.normalize_or_zero();
        }
        bend.normalize_or_zero() * if before { -1. } else { 1. }
    }

    fn is_straight(&self, span: usize) -> bool {
        let [_, b, c, d] = self.0[span];
        let along = (b + c + d).normalize_or_zero();
        let off = [b, c, d].map(|v| v.cross(along).length());
        off.iter().all(|&o| o <= SAME_WAY * (b + c + d).length())
    }

    /// The places the walk stops at, both ends included.
    fn walk(&self, turn: f64) -> Vec<f64> {
        let count = self.0.len();
        let straight: Vec<bool> = (0..count).map(|i| self.is_straight(i)).collect();
        let corner = |i: usize| {
            let at = i as f64;
            angle_between(self.direction(at, true), self.direction(at, false)) > SAME_WAY
        };
        let mut places = vec![0.];
        let mut start = 0;
        for end in 1..=count {
            if end == count || corner(end) {
                self.walk_section(start, end, turn, &straight, &mut places);
                start = end;
            }
        }
        places
    }

    /// Walk between two corners (or ends), adding every stop after `start`.
    fn walk_section(
        &self,
        start: usize,
        end: usize,
        turn: f64,
        straight: &[bool],
        places: &mut Vec<f64>,
    ) {
        let end = end as f64;
        let mut place = start as f64;
        while place < end {
            let span = place.floor();
            let mut next = if straight[span as usize] {
                span + 1.
            } else {
                place + self.step(place, turn)
            };
            // Even sevenths add up to the span's end.
            if (next - next.round()).abs() < SAME_PLACE {
                next = next.round();
            }
            let rest = end - next;
            next = if rest < LAST_REST {
                end
            } else if rest < SHORTEST - SAME_PLACE {
                end - SHORTEST
            } else {
                next
            };
            places.push(next);
            place = next;
        }
    }

    /// How far the walk goes from `place`: the longest step the curve turns
    /// by no more than `turn` in.
    fn step(&self, place: f64, turn: f64) -> f64 {
        let from = self.direction(place, false);
        let last = self.0.len() as f64;
        let within = |step: f64| {
            let to = (place + step).min(last);
            angle_between(from, self.direction(to, true)) <= turn
        };
        let (mut good, mut bad) = (SHORTEST, None);
        for i in 0..=STEP_TRIES {
            let step = SHORTEST + (LONGEST - SHORTEST) * i as f64 / STEP_TRIES as f64;
            if !within(step) {
                bad = Some(step);
                break;
            }
            good = step;
        }
        let Some(mut bad) = bad else {
            return LONGEST;
        };
        while bad - good > SAME_PLACE {
            let middle = (good + bad) / 2.;
            if within(middle) {
                good = middle;
            } else {
                bad = middle;
            }
        }
        good
    }
}

fn angle_between(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b))
}
