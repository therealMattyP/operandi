//! The drawn shape of a smooth path: a point anywhere along it, and the
//! path cut into straight pieces. `crate::curves` draws every kind; a
//! B-Spline whose points have a Weight is worked out here.
//!
//! Weight (ESR-09): a point pulls with strength 1 + Weight, and not at all
//! from -100 % down, so the path is
//! the usual blend of its points with each one's share multiplied by its
//! strength and the shares brought back to a total of 1. All points at the
//! same Weight therefore draw the plain B-Spline.
use super::{PathCurve, PathKind};
use crate::curves::{self, CurveKind, Steps};
use glam::DVec3;

/// The strength of a point at -100 % or less. Not quite 0, so the path still
/// starts and ends on its end points when they are the ones let go.
const NO_PULL: f64 = 1e-9;

/// A smooth path ready to be evaluated.
pub(crate) struct PathShape<'a> {
    points: &'a [DVec3],
    kind: CurveKind,
    closed: bool,
    spans: usize,
    pull: Option<Pull>,
    live: bool,
}

/// A weighted B-Spline as two plain ones over the same spans: the points
/// times their strengths, and the strengths alone.
struct Pull {
    points: Vec<DVec3>,
    /// Each strength in all three axes, so the same drawing code runs.
    strengths: Vec<DVec3>,
}

impl<'a> PathShape<'a> {
    pub(crate) fn of(curve: &'a PathCurve) -> Self {
        let kind = curve.curve_kind();
        let spans = curves::span_count(&curve.points, kind, curve.closed);
        Self {
            points: &curve.points,
            kind,
            closed: curve.closed,
            spans,
            pull: Pull::of(curve),
            live: curve.live && spans > 0,
        }
    }
    pub(crate) fn closed(&self) -> bool {
        self.closed
    }
    /// Whether lengths along it are measured as the live ops do (CES-03).
    pub(crate) fn live(&self) -> bool {
        self.live
    }
    /// Spans of the drawn path (0 when it has too few points).
    pub(crate) fn spans(&self) -> usize {
        self.spans
    }
    /// The point at `u` (`0..=spans`), as [`curves::point_at`].
    pub(crate) fn point_at(&self, u: f64) -> DVec3 {
        let at = |points: &[DVec3]| {
            curves::point_at(points, self.kind, self.closed, u).unwrap_or_default()
        };
        match &self.pull {
            Some(pull) if self.spans > 0 => at(&pull.points) / at(&pull.strengths),
            _ => at(self.points),
        }
    }
    /// The path drawn with `steps` segments for each span.
    pub(crate) fn sample(&self, steps: usize) -> Vec<DVec3> {
        self.draw(&|_| steps)
    }
    fn draw(&self, steps: Steps) -> Vec<DVec3> {
        let draw = |points: &[DVec3]| curves::sample_spans(points, self.kind, self.closed, steps);
        match &self.pull {
            Some(pull) if self.spans > 0 => draw(&pull.points)
                .into_iter()
                .zip(draw(&pull.strengths))
                .map(|(p, strength)| p / strength)
                .collect(),
            _ => draw(self.points),
        }
    }
    /// Segments for each span so none turns more than `angle` (radians).
    pub(crate) fn adaptive_counts(&self, angle: f64) -> Vec<usize> {
        curves::adaptive_counts_of(&|steps| self.draw(steps), self.spans, angle)
    }
}

impl Pull {
    /// `None` when every point pulls the same (the plain B-Spline) and for
    /// the kinds without a Weight.
    fn of(curve: &PathCurve) -> Option<Self> {
        if curve.kind != PathKind::BSpline {
            return None;
        }
        let strengths: Vec<f64> = (0..curve.points.len())
            .map(|i| (1. + curve.weight(i)).max(NO_PULL))
            .collect();
        if strengths.windows(2).all(|w| w[0] == w[1]) {
            return None;
        }
        Some(Self {
            points: curve
                .points
                .iter()
                .zip(&strengths)
                .map(|(&p, &s)| p * s)
                .collect(),
            strengths: strengths.into_iter().map(DVec3::splat).collect(),
        })
    }
}
