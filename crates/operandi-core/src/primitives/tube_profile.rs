//! A profile along a Tube (#1457; measured spec TUBE-PROFILE, TP-01..32):
//! where the rings land and how wide each one is. `shapes.rs` puts the
//! rings on the tube's curve.
use crate::{CurveKind, Profile, Result};
use glam::DVec2;

/// The Tube's Profiles section (TP-08 defaults).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TubeProfile {
    /// `None` = a plain round tube.
    pub shape: Option<Profile>,
    /// How far the profile pulls the tube in: 0 leaves it plain, 1 closes
    /// it to a point where the profile is narrowest, more turns it inside
    /// out there (TP-29), below 0 pushes out.
    pub scale: f64,
    /// The whole profile between each two control points instead of once
    /// over the tube.
    pub repeat: bool,
    pub reverse_inset: bool,
    pub reverse_direction: bool,
}
impl Default for TubeProfile {
    fn default() -> Self {
        Self {
            shape: None,
            scale: 0.5,
            repeat: true,
            reverse_inset: false,
            reverse_direction: false,
        }
    }
}

/// One ring of a tube.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TubeRing {
    /// Place along the whole tube, 0..=1 (an equal share per span).
    pub along: f64,
    /// Times the tube's Radius.
    pub width: f64,
}

/// A profile laid out over one repeat: `x` along and `y` across, both
/// stretched to 0..=1 (TP-15).
enum Laid {
    /// Straight pieces between the points.
    Pieces(Vec<DVec2>),
    /// One Bezier piece: its four control points.
    Bezier([DVec2; 4]),
}

/// Smallest along or across size a profile can be stretched from.
const FLAT: f64 = 1e-12;
/// How finely a Bezier profile is checked for running past its ends.
const BEZIER_CHECKS: u32 = 64;

/// `t*t*(3-2t)`: a straight piece's steps bunch towards its ends (TP-06).
fn ease(t: f64) -> f64 {
    t * t * (3. - 2. * t)
}

fn bezier(p: &[DVec2; 4], t: f64) -> DVec2 {
    let q = 1. - t;
    p[0] * (q * q * q) + p[1] * (3. * q * q * t) + p[2] * (3. * q * t * t) + p[3] * (t * t * t)
}

/// `steps` shared over `pieces` as evenly as possible, the extra ones going
/// to the first pieces (TP-05, TP-10).
fn shared(steps: usize, pieces: usize) -> impl Iterator<Item = usize> {
    (0..pieces).map(move |i| steps / pieces + usize::from(i < steps % pieces))
}

impl TubeProfile {
    /// The rings of a tube with `spans` spans of `segments` steps: one more
    /// than the steps, or as many when `closed`.
    pub(crate) fn rings(
        &self,
        spans: usize,
        segments: usize,
        closed: bool,
    ) -> Result<Vec<TubeRing>> {
        let steps = spans * segments;
        let count = if closed { steps } else { steps + 1 };
        let Some(shape) = &self.shape else {
            return Ok((0..count)
                .map(|k| TubeRing {
                    along: k as f64 / steps as f64,
                    width: 1.,
                })
                .collect());
        };
        let laid = self.laid(shape)?;
        // TP-13: the whole profile per span, or once over the tube.
        let (repeats, each) = if self.repeat {
            (spans, segments)
        } else {
            (1, steps)
        };
        let one = self.one_repeat(&laid, each);
        // TP-24: a joint is one ring, the next repeat's first. Only an open
        // tube's end shows the profile's last point. TP-19: a closed tube
        // with Repeat off runs back to its first ring over every step, so
        // no two rings share a place (a deliberate difference).
        Ok((0..count)
            .map(|k| {
                let repeat = (k / each).min(repeats - 1);
                let at = one[k - repeat * each];
                TubeRing {
                    along: (repeat as f64 + at.x) / repeats as f64,
                    width: self.width(at.y),
                }
            })
            .collect())
    }

    /// TP-01..03: a ring's share of the Radius from its place across.
    fn width(&self, across: f64) -> f64 {
        let inset = if self.reverse_inset {
            across
        } else {
            1. - across
        };
        1. - self.scale * inset
    }

    /// The `steps` + 1 rings of one repeat, in order along it.
    fn one_repeat(&self, laid: &Laid, steps: usize) -> Vec<DVec2> {
        let mut rings: Vec<DVec2> = match laid {
            // TP-26: even steps of the curve's own parameter, not eased.
            Laid::Bezier(p) => (0..=steps)
                .map(|k| bezier(p, k as f64 / steps as f64))
                .collect(),
            // TP-09, TP-16, TP-23: too few steps for every point; the
            // first points win and the last ring is always the end.
            Laid::Pieces(points) if steps < points.len() - 1 => points[..steps]
                .iter()
                .chain(points.last())
                .copied()
                .collect(),
            Laid::Pieces(points) => {
                let mut out = vec![points[0]];
                for (pair, n) in points.windows(2).zip(shared(steps, points.len() - 1)) {
                    out.extend((1..=n).map(|k| pair[0].lerp(pair[1], ease(k as f64 / n as f64))));
                }
                out
            }
        };
        // TP-07, TP-22: read from the other end, each piece keeping its
        // own number of steps.
        if self.reverse_direction {
            rings.reverse();
            for q in &mut rings {
                q.x = 1. - q.x;
            }
        }
        rings
    }

    fn laid(&self, shape: &Profile) -> Result<Laid> {
        if !self.scale.is_finite() {
            return Err("Profile Scale must be a number".into());
        }
        let curve = match shape {
            Profile::Shape(_) => None,
            Profile::Custom(c) => (c.source.as_ref())
                .filter(|s| !s.curve.is_line())
                .map(|s| (s, c.axis)),
        };
        let Some((source, axis)) = curve else {
            return Ok(Laid::Pieces(
                self.stretched(shape.points(), |p| p.to_vec())?,
            ));
        };
        let one_piece: Option<[glam::DVec3; 4]> = (source.curve == CurveKind::Bezier
            && !source.closed)
            .then(|| source.points.as_slice().try_into().ok())
            .flatten();
        // TP-27: how several pieces share the steps isn't known.
        let Some(controls) = one_piece else {
            return Err(
                "Tube can't use a curved profile with more than one piece yet; use one with straight pieces or a single Bezier piece"
                    .into(),
            );
        };
        let mut flat = controls.map(|p| crate::profile_preset::flatten(p, axis));
        // Left to right, as the profile was saved.
        if flat[0].x > flat[3].x {
            flat.reverse();
        }
        let points = self.stretched(flat.to_vec(), |p| {
            let p = [p[0], p[1], p[2], p[3]];
            (0..=BEZIER_CHECKS)
                .map(|k| bezier(&p, f64::from(k) / f64::from(BEZIER_CHECKS)))
                .collect()
        })?;
        Ok(Laid::Bezier([points[0], points[1], points[2], points[3]]))
    }

    /// `points` stretched to 0..=1 along and across (TP-15; a Bezier's
    /// handles count across, TP-26). `path` gives the places the profile
    /// passes through, to refuse one that runs past its ends.
    fn stretched(
        &self,
        points: Vec<DVec2>,
        path: impl Fn(&[DVec2]) -> Vec<DVec2>,
    ) -> Result<Vec<DVec2>> {
        let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
            return Err("The profile has no points".into());
        };
        // TP-31: a profile may double back between its ends. What one that
        // runs past an end does isn't measured.
        let length = last.x - first.x;
        let outside = |p: &DVec2| p.x < first.x - FLAT || p.x > last.x + FLAT;
        if length <= FLAT || path(&points).iter().any(outside) {
            return Err(
                "Tube can't use a profile that runs past its own ends; pick another".into(),
            );
        }
        let low = points.iter().fold(f64::MAX, |m, p| m.min(p.y));
        let high = points.iter().fold(f64::MIN, |m, p| m.max(p.y));
        if high - low <= FLAT {
            return Err("The profile is flat, so it can't shape a Tube; pick another".into());
        }
        Ok(points
            .into_iter()
            .map(|p| DVec2::new((p.x - first.x) / length, (p.y - low) / (high - low)))
            .collect())
    }
}
