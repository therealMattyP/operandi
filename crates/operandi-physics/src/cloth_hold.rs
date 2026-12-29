//! Liquid a closed cloth holds (`ClothDesc::push_bodies` and the liquid's
//! `push_bodies` both on): a water balloon, a water bag, a filled hose.
//! The liquid inside can't be squeezed, so the cloth keeps at least the
//! volume of liquid it holds, and the liquid moves with the cloth, so its
//! mass rides on the cloth's points (by their share of the cloth's area)
//! and weighs on whatever holds the cloth up. A torn or burnt cloth is
//! open and holds nothing: the liquid is let go.
//!
//! The liquid steps first, so the cloth meets the liquid as this frame
//! leaves it, counted per voxel (`cloth_liquid.rs`) by its particles:
//! liquid squeezed into fewer voxels still counts in full, so the cloth
//! can't squeeze it further frame by frame. Which voxels are inside comes
//! from a vertical ray through each column of voxel centres, crossing the
//! cloth's triangles (even-odd).
//!
//! Its points are marked `holding`. Once the cloth tore, those keep out
//! of the liquid: it can't be squeezed. So a popped water balloon's
//! rubber, pulled in by its stretch, can't press the water out of the
//! hole; it slides back along the water and leaves it whole, to fall as
//! a ball. A point out of the liquid holds nothing any more. (While it is
//! whole the volume it keeps does that job: the liquid it meets is the
//! frame's start, and a sagging balloon's points, held out of where the
//! water was, tore it at the knot.)
//!
//! Own design. Columns in order, triangles in cloth order: the same input
//! gives the same bits (PHYS-Q63).

use std::collections::HashMap;

use parry3d::math::Vector;

use crate::cloth::ClothFrame;
use crate::cloth_liquid::LiquidField;
use crate::values::{HOLDING, Values};

/// The columns' rays are nudged off the voxel centres by these shares of
/// a voxel, so that on a regular mesh they don't run along an edge
/// between two triangles and cross both or neither.
const NUDGE: [f32; 2] = [0.0137, 0.0071];
/// Less liquid than this share of the cloth's volume isn't held: a
/// splash caught in a fold, not a filling.
const LEAST_SHARE: f32 = 0.02;
/// Shorter than this a length counts as none.
const TINY: f32 = 1.0e-12;
/// A `holding` value above this marks a point as holding.
const HOLDS: f32 = 0.5;

/// What a closed cloth holds this frame.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Held {
    /// m³ of liquid inside.
    pub volume: f32,
    /// Per point, kg of liquid that moves with it.
    pub mass: Vec<f32>,
}

/// Whether every edge of `triangles` is shared by exactly two of them,
/// with the two going round it opposite ways: a closed surface that holds
/// a volume.
pub(crate) fn closed(triangles: &[[u32; 3]]) -> bool {
    if triangles.is_empty() {
        return false;
    }
    let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
    for t in triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (key, way) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
            let e = edges.entry(key).or_insert(0);
            // Twice round one way and never the other cancels too, so
            // count the uses as well: 1 + 1 for `a→b`, `b→a`.
            *e += way * 1000 + 1;
        }
    }
    edges.values().all(|&e| e == 2)
}

/// The liquid of `field` inside the closed cloth of `triangles` at `x`,
/// and the mass of it on each point; `None` when there is (next to)
/// none.
pub(crate) fn held(field: &LiquidField, triangles: &[[u32; 3]], x: &[Vector]) -> Option<Held> {
    let enclosed = volume_of(triangles, x);
    if enclosed <= TINY {
        return None;
    }
    let (volume, density) = (field.counted())
        .map(|(of, cells)| {
            let per_cell = of.per_cell.max(1.0);
            // Not capped at a full voxel: squeezed liquid counts in full.
            // Capped, a hanging teardrop balloon (2.5 mm voxels) lost a
            // fifth of its volume in 8 frames and burst its water out.
            let share = |key: [i32; 3]| cells.get(&key).map_or(0.0, |c| c.0 / per_cell);
            (
                inside_sum(triangles, x, of.dx, share) * of.dx.powi(3),
                of.density,
            )
        })
        .fold(
            (0.0f32, 0.0f32),
            |best, l| if l.0 > best.0 { l } else { best },
        );
    if volume < LEAST_SHARE * enclosed {
        return None;
    }
    let area = point_areas(triangles, x);
    let total: f32 = area.iter().sum();
    if total <= TINY {
        return None;
    }
    let mass = area.iter().map(|a| density * volume * a / total).collect();
    Some(Held { volume, mass })
}

/// Whether each point of `frame` is rubber peeling off the liquid it
/// held: its cloth has torn or burnt (`removed`), and the point still
/// lies on the liquid (`holding`). Such a point keeps out of the liquid
/// itself (`keep_out`) and isn't a wall for it: rubber is a hundredth or
/// so of the water's mass and can't push it. As a wall moving at the
/// rubber's snapping speed it threw the water of a popped balloon into
/// spray.
pub(crate) fn peeling<'a>(frame: &'a ClothFrame, removed: &'a [bool]) -> impl Fn(u32) -> bool + 'a {
    let cut = !frame.torn.is_empty() || removed.iter().any(|r| *r);
    let holding = frame.values.get(HOLDING).filter(|_| cut);
    move |i| {
        holding
            .and_then(|h| h.get(i as usize))
            .is_some_and(|h| *h > HOLDS)
    }
}

/// Marks every point of a cloth that `holds` liquid this frame
/// `holding`; a point that was holding and is out of the liquid now goes
/// back to 0.
pub(crate) fn mark(values: &mut Values, holds: bool, field: &LiquidField, x: &[Vector]) {
    if holds {
        values.channel_mut(HOLDING, x.len()).fill(1.0);
        return;
    }
    if values.get(HOLDING).is_none() {
        return;
    }
    for (h, p) in values.channel_mut(HOLDING, x.len()).iter_mut().zip(x) {
        if *h > HOLDS && field.at(*p).share <= 0.0 {
            *h = 0.0;
        }
    }
}

/// Moves each free point that is `holding` back out of the liquid as far
/// as it went in over the substep from `prev`. Only as far: pushed out
/// all the way, a point dragged the particles stopped on its side along
/// and was pushed out again, the cloth swelling frame by frame. And no
/// further than it moved inwards: the depth read jumps where the
/// liquid's surface flattens out (none at the start, a whole voxel a
/// hair further on), and a torn-off point there was pushed a voxel out
/// in one substep, hundreds of m/s in slow motion.
pub(crate) fn keep_out(
    field: &LiquidField,
    (holding, inv_mass): (&[f32], &[f32]),
    prev: &[Vector],
    x: &mut [Vector],
) {
    for (i, p) in x.iter_mut().enumerate() {
        let free = inv_mass.get(i).is_some_and(|m| *m > 0.0);
        if !(free && holding.get(i).is_some_and(|h| *h > HOLDS)) {
            continue;
        }
        let Some(out) = field.way_out(*p) else {
            continue;
        };
        let before = prev
            .get(i)
            .and_then(|q| field.way_out(*q))
            .map_or(0.0, |o| o.length());
        let way = out.normalize_or_zero();
        let inwards = prev.get(i).map_or(0.0, |q| (*q - *p).dot(way));
        let deeper = (out.length() - before).min(inwards);
        if deeper > 0.0 {
            *p += way * deeper;
        }
    }
}

/// The sum of `share` over the voxels (of size `dx`) whose centres the
/// closed cloth of `triangles` at `x` encloses.
fn inside_sum(
    triangles: &[[u32; 3]],
    x: &[Vector],
    dx: f32,
    share: impl Fn([i32; 3]) -> f32,
) -> f32 {
    let lo = x.iter().fold(Vector::INFINITY, |a, p| a.min(*p));
    let hi = x.iter().fold(Vector::NEG_INFINITY, |a, p| a.max(*p));
    if !(lo.is_finite() && hi.is_finite()) || dx <= TINY {
        return 0.0;
    }
    // Column `i` runs through x = (i + 0.5 + nudge) dx.
    let column = |v: f32, nudge: f32| v / dx - 0.5 - nudge;
    let (i0, k0) = (
        column(lo.x, NUDGE[0]).ceil() as i32,
        column(lo.z, NUDGE[1]).ceil() as i32,
    );
    let (i1, k1) = (
        column(hi.x, NUDGE[0]).floor() as i32,
        column(hi.z, NUDGE[1]).floor() as i32,
    );
    if i1 < i0 || k1 < k0 {
        return 0.0;
    }
    let (ni, nk) = ((i1 - i0 + 1) as usize, (k1 - k0 + 1) as usize);
    let mut bins: Vec<Vec<u32>> = vec![Vec::new(); ni * nk];
    for (n, t) in triangles.iter().enumerate() {
        let [a, b, c] = t.map(|i| x[i as usize]);
        let (tlo, thi) = (a.min(b).min(c), a.max(b).max(c));
        let (ia, ib) = (
            column(tlo.x, NUDGE[0]).ceil() as i32,
            column(thi.x, NUDGE[0]).floor() as i32,
        );
        let (ka, kb) = (
            column(tlo.z, NUDGE[1]).ceil() as i32,
            column(thi.z, NUDGE[1]).floor() as i32,
        );
        for k in ka.max(k0)..=kb.min(k1) {
            for i in ia.max(i0)..=ib.min(i1) {
                bins[(k - k0) as usize * ni + (i - i0) as usize].push(n as u32);
            }
        }
    }
    let mut sum = 0.0;
    let mut hits = Vec::new();
    for (b, bin) in bins.iter().enumerate() {
        let (i, k) = (i0 + (b % ni) as i32, k0 + (b / ni) as i32);
        let at = [
            (i as f32 + 0.5 + NUDGE[0]) * dx,
            (k as f32 + 0.5 + NUDGE[1]) * dx,
        ];
        hits.clear();
        hits.extend(
            bin.iter()
                .filter_map(|&n| crossing(triangles[n as usize].map(|v| x[v as usize]), at)),
        );
        if hits.len() % 2 == 1 {
            // A ray that grazes the cloth can't tell inside from out.
            continue;
        }
        hits.sort_by(f32::total_cmp);
        for &[enter, leave] in hits.as_chunks::<2>().0 {
            let j0 = (enter / dx - 0.5).ceil() as i32;
            let j1 = (leave / dx - 0.5).floor() as i32;
            sum += (j0..=j1).map(|j| share([i, j, k])).sum::<f32>();
        }
    }
    sum
}

/// Where the vertical line through `at` (x, z) crosses the triangle, its
/// height; `None` when it misses.
fn crossing([a, b, c]: [Vector; 3], at: [f32; 2]) -> Option<f32> {
    let (px, pz) = (at[0], at[1]);
    let det = (b.x - a.x) * (c.z - a.z) - (c.x - a.x) * (b.z - a.z);
    if det.abs() <= TINY {
        return None;
    }
    let u = ((px - a.x) * (c.z - a.z) - (c.x - a.x) * (pz - a.z)) / det;
    let v = ((b.x - a.x) * (pz - a.z) - (px - a.x) * (b.z - a.z)) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then_some(a.y + u * (b.y - a.y) + v * (c.y - a.y))
}

/// The volume the triangles at `x` enclose, positive when they face out.
fn volume_of(triangles: &[[u32; 3]], x: &[Vector]) -> f32 {
    (triangles.iter())
        .map(|t| {
            let [a, b, c] = t.map(|i| x[i as usize]);
            a.dot(b.cross(c)) / 6.0
        })
        .sum()
}

/// Each point's share of the cloth's area: a third of each triangle on
/// it.
fn point_areas(triangles: &[[u32; 3]], x: &[Vector]) -> Vec<f32> {
    let mut area = vec![0.0f32; x.len()];
    for t in triangles {
        let [a, b, c] = t.map(|i| x[i as usize]);
        let third = (b - a).cross(c - a).length() / 6.0;
        for &i in t {
            area[i as usize] += third;
        }
    }
    area
}
