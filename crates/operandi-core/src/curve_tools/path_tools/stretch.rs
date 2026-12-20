//! Start, End and Slide for the path tools (EC-21, spec v1.1): only a
//! piece of the path is used, measured along its length (0 = its first
//! point, 1 = its last).
//!
//! - Start and End are held to 0..1 when used (the fields keep whatever
//!   was typed) and Start past End acts as if they were swapped.
//! - The piece is Start + Slide .. End + Slide. On an open path whatever
//!   goes past an end is cut off, so the piece gets shorter and the steps
//!   squeeze into what is left; Slide 100 % puts every section on the end
//!   point. On a closed path Slide wraps round the loop and the piece may
//!   cross the seam.
//! - Steps are spaced evenly by length inside a piece. A piece of a closed
//!   path is an open run (both ends on, EC-23); the whole loop stays a
//!   loop.
//!
//! The whole path with no Slide gives exactly the path as before.
use super::{Section, by_length, unit_or};
use crate::Result;
use crate::curves::CurveKind;
use glam::DVec3;

/// The stretch of the path the tool follows (EC-21).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PathStretch {
    /// Fraction of the path's length where the piece starts.
    pub start: f64,
    /// Fraction of the path's length where it ends.
    pub end: f64,
    /// Added to Start and End.
    pub slide: f64,
}
impl Default for PathStretch {
    /// The whole path (the live op's observed defaults, EC-21).
    fn default() -> Self {
        Self {
            start: 0.,
            end: 1.,
            slide: 0.,
        }
    }
}

/// The part of the path a [`PathStretch`] uses, as length fractions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    /// The whole path, as before.
    Whole,
    /// An open run from `from` to `to` (`from <= to`). On a closed path
    /// `to` may pass 1: the run carries on across the seam.
    Part { from: f64, to: f64 },
    /// The whole of a closed path, starting `from` round it (0 < from < 1).
    Loop { from: f64 },
}
impl Piece {
    /// The run's two ends; the whole path counts as 0..1.
    pub fn ends(self) -> (f64, f64) {
        match self {
            Piece::Whole => (0., 1.),
            Piece::Part { from, to } => (from, to),
            Piece::Loop { from } => (from, from + 1.),
        }
    }
}

impl PathStretch {
    /// The piece of an open or `closed` path these values use. An error
    /// only when a value isn't a number.
    pub fn piece(&self, closed: bool) -> Result<Piece> {
        if !(self.start.is_finite() && self.end.is_finite() && self.slide.is_finite()) {
            return Err("Start, End and Slide must be numbers".into());
        }
        let (s, e) = (self.start.clamp(0., 1.), self.end.clamp(0., 1.));
        let (s, e) = (s.min(e), s.max(e));
        if closed {
            let from = (s + self.slide).rem_euclid(1.);
            return Ok(if e - s < 1. {
                Piece::Part {
                    from,
                    to: from + (e - s),
                }
            } else if from == 0. {
                Piece::Whole
            } else {
                Piece::Loop { from }
            });
        }
        let from = (s + self.slide).clamp(0., 1.);
        let to = (e + self.slide).clamp(0., 1.);
        Ok(if from == 0. && to == 1. {
            Piece::Whole
        } else {
            Piece::Part { from, to }
        })
    }
}

/// Curve parameters for length fractions `fractions`; on a closed path a
/// fraction past 1 goes on round the loop (its parameter passes the last
/// span, which the sections wrap).
fn length_params(
    points: &[DVec3],
    kind: CurveKind,
    closed: bool,
    spans: usize,
    fractions: &[f64],
) -> Vec<f64> {
    let laps: Vec<f64> = fractions
        .iter()
        .map(|&f| if closed && f > 1. { f.floor() } else { 0. })
        .collect();
    let inside: Vec<f64> = fractions.iter().zip(&laps).map(|(f, l)| f - l).collect();
    by_length(points, kind, closed, spans, &inside)
        .into_iter()
        .zip(laps)
        .map(|(u, l)| u + l * spans as f64)
        .collect()
}

/// The curve parameters of a smooth path's sections in the run `from` ..
/// `to`: `fractions` (0..1) spread over it evenly by length.
pub(super) fn params(
    points: &[DVec3],
    kind: CurveKind,
    closed: bool,
    spans: usize,
    (from, to): (f64, f64),
    fractions: &[f64],
) -> Vec<f64> {
    let wanted: Vec<f64> = fractions.iter().map(|f| from + f * (to - from)).collect();
    length_params(points, kind, closed, spans, &wanted)
}

/// Automatic Steps in the run `from` .. `to`: its ends plus every
/// automatic step (`steps`, curve parameters over one lap) strictly
/// between them.
pub(super) fn automatic(
    points: &[DVec3],
    kind: CurveKind,
    closed: bool,
    spans: usize,
    (from, to): (f64, f64),
    steps: &[f64],
) -> Vec<f64> {
    let ends = length_params(points, kind, closed, spans, &[from, to]);
    let (ua, ub) = (ends[0], ends[1]);
    let lap = spans as f64;
    let mut out = vec![ua];
    // A closed path's run may cross the seam into a second lap.
    out.extend(
        steps
            .iter()
            .copied()
            .chain(steps.iter().map(|u| u + lap))
            .filter(|&u| u > ua && u < ub),
    );
    out.dedup();
    out.push(ub);
    out
}

/// Pen sections in the run `from` .. `to`: one where it starts, one on
/// each point strictly inside it and one where it ends. The ends face
/// along their segment; a point inside faces the average of its two
/// (CX-22). A closed path's run may go on across the seam.
pub(super) fn pen_sections(
    points: &[DVec3],
    closed: bool,
    (from, to): (f64, f64),
) -> Result<Vec<Section>> {
    // The polyline's corners in order: twice round a closed path (a run
    // may cross the seam), and the length run up to each.
    let mut run: Vec<DVec3> = points.to_vec();
    if closed {
        run.extend_from_slice(points);
        if let Some(&first) = points.first() {
            run.push(first);
        }
    }
    let mut lengths = vec![0.];
    for w in run.windows(2) {
        lengths.push(lengths.last().copied().unwrap_or(0.) + w[0].distance(w[1]));
    }
    let laps = if closed { 2. } else { 1. };
    let total = lengths.last().copied().unwrap_or(0.) / laps;
    if run.len() < 2 || !total.is_finite() || total <= 0. {
        return Err("The path has no length".into());
    }
    let segments = run.len() - 1;
    let seg = |i: usize| unit_or(run[i + 1] - run[i], DVec3::Y);
    // The point `along` metres in, and the segment it lies on.
    let at = |along: f64| {
        let i = lengths
            .partition_point(|&l| l <= along)
            .saturating_sub(1)
            .min(segments - 1);
        let span = lengths[i + 1] - lengths[i];
        let t = if span > 0. {
            (along - lengths[i]) / span
        } else {
            0.
        };
        Section {
            position: run[i].lerp(run[i + 1], t.clamp(0., 1.)),
            tangent: seg(i),
        }
    };
    let (la, lb) = (from * total, to * total);
    let gap = SAME_PLACE * total;
    let mut out = vec![at(la)];
    for i in 1..segments {
        if lengths[i] > la + gap && lengths[i] < lb - gap {
            out.push(Section {
                position: run[i],
                tangent: unit_or(seg(i - 1) + seg(i), seg(i)),
            });
        }
    }
    out.push(at(lb));
    Ok(out)
}

/// A point this close to a piece's end (as a fraction of the path's
/// length) is the end itself, not a point inside: well under one of
/// 10 000 steps.
const SAME_PLACE: f64 = 1e-9;
