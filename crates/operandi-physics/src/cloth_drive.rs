//! What a cloth's point values make its solver do (values.rs): `inflate`
//! pushes along the normal, `stiffness` scales the springs, `restScale`
//! scales their rest lengths, `pin` holds a point (and moves it to
//! `pinX/Y/Z`), `goal` pulls it to `goalX/Y/Z` or its start place. The
//! values are read once at the start of a frame; a rule that changes them
//! takes hold in the next frame.
//!
//! Every name and unit is Operandi's own and *provisional* (PHYS-Q37,
//! PHYS-Q65).

use rapier3d::math::Vector;

use crate::values::{GOAL, GOAL_AT, INFLATE, PIN, PIN_AT, REST_SCALE, STIFFNESS, Values};

/// A pin value above this holds the point.
const HELD: f32 = 0.5;
/// The range a point's `restScale` is held to: a spring can shrink to a
/// twentieth of its length or grow twentyfold (our own choice).
pub const MIN_REST_SCALE: f32 = 0.05;
pub const MAX_REST_SCALE: f32 = 20.0;
/// The compliance (m/N) a spring of a cloth that doesn't stretch gets at
/// stiffness 1/2: below 1, `stiffness` softens even such a cloth.
/// Provisional.
pub(crate) const SOFT_COMPLIANCE: f32 = 1.0e-2;

/// One frame's drive of a cloth, from its points' values. Each part is
/// `None` when no point has its channel.
#[derive(Debug, Default)]
pub(crate) struct Drive {
    /// Pascals per point.
    pub inflate: Option<Vec<f32>>,
    /// Spring scale per point.
    pub stiffness: Option<Vec<f32>>,
    /// Rest length scale per point.
    pub rest_scale: Option<Vec<f32>>,
    /// Per point: held, and where it is at the end of the frame (where it
    /// starts on an axis without a target).
    pub held: Option<Vec<Option<Vector>>>,
    /// Per point: the share per frame and where it is pulled to.
    pub goal: Option<Vec<(f32, Vector)>>,
}

impl Drive {
    /// The drive of a cloth whose points are at `x` and started at
    /// `rest`; `None` when its values ask for nothing.
    pub fn of(values: &Values, x: &[Vector], rest: &[[f32; 3]]) -> Option<Drive> {
        let n = x.len();
        let channel = |name: &str| values.get(name).filter(|d| d.len() == n);
        let finite = |d: &[f32], or: f32| -> Vec<f32> {
            d.iter()
                .map(|v| if v.is_finite() { *v } else { or })
                .collect()
        };
        let inflate = channel(INFLATE)
            .filter(|d| d.iter().any(|v| *v != 0.0 && v.is_finite()))
            .map(|d| finite(d, 0.0));
        let stiffness = channel(STIFFNESS)
            .filter(|d| d.iter().any(|v| *v != 1.0))
            .map(|d| finite(d, 1.0).into_iter().map(|v| v.max(0.0)).collect());
        let rest_scale = channel(REST_SCALE)
            .filter(|d| d.iter().any(|v| *v != 1.0 && v.is_finite()))
            .map(|d| {
                (finite(d, 1.0).into_iter())
                    .map(|v| v.clamp(MIN_REST_SCALE, MAX_REST_SCALE))
                    .collect()
            });
        let held = channel(PIN)
            .filter(|d| d.iter().any(|v| *v > HELD))
            .map(|d| {
                let at = PIN_AT.map(channel);
                (0..n)
                    .map(|i| (d[i] > HELD).then(|| target(&at, i, x[i])))
                    .collect()
            });
        let goal = channel(GOAL)
            .filter(|d| d.iter().any(|v| *v > 0.0))
            .map(|d| {
                let at = GOAL_AT.map(channel);
                (0..n)
                    .map(|i| {
                        let share = if d[i].is_finite() {
                            d[i].clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let start = rest.get(i).map_or(x[i], |r| Vector::new(r[0], r[1], r[2]));
                        (share, target(&at, i, start))
                    })
                    .collect()
            });
        let drive = Drive {
            inflate,
            stiffness,
            rest_scale,
            held,
            goal,
        };
        let any = drive.inflate.is_some()
            || drive.stiffness.is_some()
            || drive.rest_scale.is_some()
            || drive.held.is_some()
            || drive.goal.is_some();
        any.then_some(drive)
    }

    /// Whether the cloth's springs or masses change: it needs a run of its
    /// own this frame.
    pub fn reshapes(&self) -> bool {
        self.stiffness.is_some() || self.rest_scale.is_some() || self.held.is_some()
    }

    /// Which points are held.
    pub fn held_mask(&self, n: usize) -> Vec<bool> {
        match &self.held {
            Some(h) => h.iter().map(Option::is_some).collect(),
            None => vec![false; n],
        }
    }
}

/// Point `i`'s target from the three axis channels; an axis without one
/// keeps `or`'s.
fn target(at: &[Option<&[f32]>; 3], i: usize, or: Vector) -> Vector {
    let pick = |a: usize, v: f32| {
        at[a]
            .and_then(|d| d.get(i).copied())
            .filter(|t| t.is_finite())
            .unwrap_or(v)
    };
    Vector::new(pick(0, or.x), pick(1, or.y), pick(2, or.z))
}

/// The scale of the spring between `i` and `j`: the mean of their
/// `scale` (stiffness or rest scale; 1 past the end).
pub(crate) fn pair_scale(scale: &[f32], i: u32, j: u32) -> f32 {
    let at = |k: u32| scale.get(k as usize).copied().unwrap_or(1.0);
    0.5 * (at(i) + at(j))
}

/// `pairs` (two points and a rest length) with each rest length times
/// the mean of its points' `scale` (`pair_scale`).
pub(crate) fn scaled_rest(pairs: &[(u32, u32, f32)], scale: &[f32]) -> Vec<(u32, u32, f32)> {
    (pairs.iter())
        .map(|&(i, j, rest)| (i, j, rest * pair_scale(scale, i, j)))
        .collect()
}

/// The compliance of a spring of `compliance` at `scale` (`pair_scale`);
/// `None` leaves the spring out. Above 1 it is stiffer; below 1 softer,
/// and soft even where `compliance` is 0.
pub(crate) fn scaled_compliance(compliance: f32, scale: f32) -> Option<f32> {
    if scale.is_nan() || scale <= 0.0 {
        return None;
    }
    let softer = (1.0 / scale - 1.0).max(0.0);
    Some(compliance / scale + SOFT_COMPLIANCE * softer)
}

/// Adds each point's inflate pressure times its share of the area
/// around it (a third of each triangle's area vector) to its velocity
/// change over `h` seconds.
pub(crate) fn inflate(
    triangles: &[[u32; 3]],
    pressure: &[f32],
    x: &[Vector],
    w: &[f32],
    h: f32,
    dv: &mut [Vector],
) {
    for t in triangles {
        let [a, b, c] = t.map(|i| x[i as usize]);
        // Half the cross product is the area vector; a third of it to each
        // corner.
        let share = (b - a).cross(c - a) / 6.0;
        for &i in t {
            let i = i as usize;
            dv[i] += share * (pressure[i] * w[i] * h);
        }
    }
}

/// Puts the held points where they are `t` through the frame: from
/// `start` (where the frame began) straight to their target.
pub(crate) fn hold(held: &[Option<Vector>], start: &[Vector], t: f32, x: &mut [Vector]) {
    for (i, h) in held.iter().enumerate() {
        if let Some(to) = h {
            x[i] = start[i] + (*to - start[i]) * t;
        }
    }
}

/// Moves every point with a goal its share of the way there, the share
/// per frame spread over `substeps`.
pub(crate) fn pull(goal: &[(f32, Vector)], w: &[f32], substeps: u32, x: &mut [Vector]) {
    let per = 1.0 / substeps.max(1) as f32;
    for (i, (share, to)) in goal.iter().enumerate() {
        if *share <= 0.0 || w[i] <= 0.0 {
            continue;
        }
        let step = if *share >= 1.0 {
            1.0
        } else {
            1.0 - (1.0 - share).powf(per)
        };
        x[i] += (*to - x[i]) * step;
    }
}
