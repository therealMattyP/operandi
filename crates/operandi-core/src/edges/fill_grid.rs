//! Fill Quads with Grid Pattern on: one quad per grid cell of a four-sided
//! hole (FQ-01), its inner points blended from the four sides (FQ-03). A
//! hole open on one side, its other three sides selected, first gets a row
//! of points along the open side (FQ-04). `sides` finds the four corners
//! (FQ-06).
use crate::Result;
use glam::DVec3;
use std::collections::BTreeMap;

const REFUSED: &str = "Fill Quads with Grid Pattern needs a round hole with an even number of edges, or a hole with four corners (points touching three polygons) and the same number of edges on facing sides, or three sides of one; turn Grid Pattern off to fill this one";

/// Cosines of border angles closer than this are equally sharp.
const TIE: f64 = 1e-6;

/// A new point as a blend of border points. Its place and its UVs both
/// follow it.
type Blend = BTreeMap<u32, f64>;

pub(crate) struct Grid {
    /// New points, numbered from the first free point id.
    pub points: Vec<Blend>,
    pub quads: Vec<[u32; 4]>,
}

/// The grid inside `border` (the hole's points in the fill's winding), whose
/// new points are numbered from `first_new`. `touching` counts the polygons
/// at a border point.
pub(crate) fn grid(
    border: &[u32],
    closed: bool,
    p: impl Fn(u32) -> DVec3,
    touching: impl Fn(u32) -> usize,
    first_new: u32,
) -> Result<Grid> {
    let (ring, n, m) = sides(border, closed, p, touching).ok_or(REFUSED)?;
    // The four sides: bottom and top run with i, left and right with j. On
    // an open hole the top is the missing side.
    let one = |id: u32| Blend::from([(id, 1.)]);
    let left = |j: usize| one(ring[m - j]);
    let bottom = |i: usize| one(ring[m + i]);
    let right = |j: usize| one(ring[m + n + j]);
    let top = |i: usize| {
        if closed || i == 0 || i == n {
            return one(ring[(2 * m + 2 * n - i) % ring.len()]);
        }
        // FQ-04: the facing side's shape, carried over by its two ends.
        let t = i as f64 / n as f64;
        mix(&[
            (1., bottom(i)),
            (1. - t, left(m)),
            (t - 1., left(0)),
            (t, right(m)),
            (-t, right(0)),
        ])
    };

    let mut points: Vec<Blend> = Vec::new();
    let mut ids = vec![vec![0u32; m + 1]; n + 1];
    for (i, column) in ids.iter_mut().enumerate() {
        for (j, id) in column.iter_mut().enumerate() {
            let point = if j == 0 {
                bottom(i)
            } else if i == 0 {
                left(j)
            } else if i == n {
                right(j)
            } else if j == m {
                top(i)
            } else {
                // FQ-03: counted in edges, not distance.
                let (u, w) = (ease(i, n), ease(j, m));
                mix(&[
                    (1. - w, bottom(i)),
                    (w, top(i)),
                    (1. - u, left(j)),
                    (u, right(j)),
                    ((u - 1.) * (1. - w), bottom(0)),
                    (-u * (1. - w), bottom(n)),
                    ((u - 1.) * w, left(m)),
                    (-u * w, right(m)),
                ])
            };
            *id = match point.first_key_value() {
                Some((&border_point, _)) if point.len() == 1 => border_point,
                _ => {
                    let id = u32::try_from(points.len())
                        .ok()
                        .and_then(|made| first_new.checked_add(made))
                        .ok_or("Mesh point budget exceeded")?;
                    points.push(point);
                    id
                }
            };
        }
    }
    let quads = (0..n)
        .flat_map(|i| (0..m).map(move |j| (i, j)))
        .map(|(i, j)| [ids[i][j], ids[i + 1][j], ids[i + 1][j + 1], ids[i][j + 1]])
        .collect();
    Ok(Grid { points, quads })
}

/// 3t² - 2t³ at `i` of `n` steps.
fn ease(i: usize, n: usize) -> f64 {
    let t = i as f64 / n as f64;
    t * t * (3. - 2. * t)
}

fn mix(parts: &[(f64, Blend)]) -> Blend {
    let mut out = Blend::new();
    for (weight, blend) in parts {
        for (&id, w) in blend {
            *out.entry(id).or_insert(0.) += weight * w;
        }
    }
    out
}

/// The border from one corner: down the left (`m` edges), along the bottom
/// (`n`), up the right (`m`) and, when closed, back along the top (FQ-06).
///
/// Where some points touch three polygons and the rest two, as round a hole
/// cut from a grid, the ones touching three are the corners, whatever their
/// angles. A closed ring whose points all touch two is split as squarely as
/// it goes, its short side first from the sharpest point. `None` for
/// anything else.
fn sides(
    border: &[u32],
    closed: bool,
    p: impl Fn(u32) -> DVec3,
    touching: impl Fn(u32) -> usize,
) -> Option<(Vec<u32>, usize, usize)> {
    let len = border.len();
    // An open border's two ends lie on the open side.
    let between = if closed { 0..len } else { 1..len - 1 };
    let mut corners = Vec::new();
    for i in between {
        match touching(border[i]) {
            2 => {}
            3 => corners.push(i),
            _ => return None,
        }
    }
    let (start, m, n) = match corners[..] {
        [m, b] if !closed && len - 1 - b == m => (0, m, b - m),
        [a, b, c, d] if closed && d - c == b - a && len - (d - a) == c - b => (a, b - a, c - b),
        [] if closed && len >= 4 && len.is_multiple_of(2) => {
            (sharpest(border, p), len / 4, len / 2 - len / 4)
        }
        _ => return None,
    };
    let mut ring = border.to_vec();
    ring.rotate_left(start);
    Some((ring, n, m))
}

/// The border point with the sharpest angle between its two edges; among
/// ties the lowest-numbered (FQ-Q2).
fn sharpest(border: &[u32], p: impl Fn(u32) -> DVec3) -> usize {
    let len = border.len();
    let cosines: Vec<f64> = (0..len)
        .map(|i| {
            let here = p(border[i]);
            let before = (p(border[(i + len - 1) % len]) - here).normalize_or_zero();
            let after = (p(border[(i + 1) % len]) - here).normalize_or_zero();
            before.dot(after)
        })
        .collect();
    let best = cosines.iter().copied().fold(f64::MIN, f64::max);
    (0..len)
        .filter(|&i| best - cosines[i] <= TIE)
        .min_by_key(|&i| border[i])
        .unwrap_or(0)
}
