//! A liquid as a field (B2 of the node plan): how deep under the
//! liquid's surface a place is, and how the liquid flows there. Rules read
//! it (`depth(Item)`, `flowx(Item)`, ... of a liquid; rule_fields.rs) and
//! a Liquid Flow force pulls elements towards the liquid's velocity
//! (forces.rs), so bubbles, flotsam and foam ride the liquid and a rule
//! knows when a bubble has reached the top.
//!
//! The field is made from a liquid's frame, on voxels of the liquid's own
//! size over the box around its particles and a margin: a voxel holding a
//! particle (or a deep voxel of a narrow band) is liquid, and one past a
//! closed wall of the liquid's domain is wall, neither liquid nor air.
//! Depth is the distance from a liquid voxel's centre to the nearest air
//! voxel (from an air voxel's: to the nearest liquid one), less half a
//! voxel: above 0 in the liquid, below 0 in the air, and
//! [`AIR_FAR`] past the margin. Flow is the mean velocity of the particles
//! in a voxel, sampled trilinearly over the liquid voxels only; in the air
//! there is none. Distances come from a chamfer pass over the 26
//! neighbours (within 8 % of the true distance).
//!
//! Every solver but the liquid steps before it, so they read the liquid
//! of the frame before; rules on the liquid read it as just stepped.
//! Names and timing are Operandi's own and *provisional* (PHYS-Q30).

use crate::flip::{FlipFrame, FlipId};
use crate::setup::Vec3;

/// What `depth()` reads where no field reaches, metres: far up in the
/// air, so a `depth(Item) > d` test doesn't hold.
pub const AIR_FAR: f32 = -1.0e6;

/// Voxels under the surface a liquid with no air reads, at most.
const FULL: f32 = 1.0e4;

/// Voxels of air kept around the liquid.
const MARGIN: usize = 4;

/// The most voxels a field holds; a bigger liquid gets coarser voxels.
const MAX_CELLS: usize = 1 << 24;

/// Where a liquid's domain holds it: its box and which of its sides
/// (−X, +X, −Y, +Y, −Z, +Z) are closed walls.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Walls {
    pub min: Vec3,
    pub max: Vec3,
    pub closed: [bool; 6],
}

impl Walls {
    /// Whether `at` is past one of the closed walls.
    fn behind(&self, at: Vec3) -> bool {
        (0..3).any(|a| {
            (self.closed[2 * a] && at[a] < self.min[a])
                || (self.closed[2 * a + 1] && at[a] > self.max[a])
        })
    }
}

/// One liquid as a field.
pub(crate) struct LiquidField {
    pub id: FlipId,
    origin: Vec3,
    dx: f32,
    n: [usize; 3],
    /// Per voxel: metres under the surface (below 0 above it).
    depth: Vec<f32>,
    /// Per voxel: the liquid's velocity, when it is liquid.
    flow: Vec<Option<Vec3>>,
}

impl LiquidField {
    /// The field of `frame` (the liquid `id`); `None` without liquid.
    pub fn of(id: FlipId, frame: &FlipFrame, walls: Option<Walls>) -> Option<LiquidField> {
        let mut points: Vec<(Vec3, Vec3)> = (frame.positions.iter().copied())
            .zip(frame.velocities.iter().copied())
            .collect();
        points.extend((frame.interior.iter()).map(|c| (frame.interior_centre(c), c.velocity)));
        let (lo, hi) = bounds(&points)?;
        let mut dx = frame.voxel_size.max(1.0e-4);
        let size =
            |dx: f32| [0, 1, 2].map(|a| ((hi[a] - lo[a]) / dx).floor() as usize + 1 + 2 * MARGIN);
        let mut n = size(dx);
        while n.iter().product::<usize>() > MAX_CELLS {
            dx *= 2.0;
            n = size(dx);
        }
        let origin = [0, 1, 2].map(|a| lo[a] - MARGIN as f32 * dx);
        let mut field = LiquidField {
            id,
            origin,
            dx,
            n,
            depth: Vec::new(),
            flow: Vec::new(),
        };
        let cells = n.iter().product();
        let mut sum = vec![([0.0f32; 3], 0u32); cells];
        for (p, v) in &points {
            let c = field.cell_of(*p).expect("inside its own box");
            let s = &mut sum[c];
            (0..3).for_each(|a| s.0[a] += v[a]);
            s.1 += 1;
        }
        field.flow = (sum.iter())
            .map(|(v, k)| (*k > 0).then(|| v.map(|x| x / *k as f32)))
            .collect();
        let liquid: Vec<bool> = field.flow.iter().map(Option::is_some).collect();
        let air: Vec<bool> = (0..cells)
            .map(|c| !liquid[c] && !walls.is_some_and(|w| w.behind(field.centre(c))))
            .collect();
        field.depth = signed_depth(n, (&liquid, &air), dx);
        Some(field)
    }

    /// The centre of voxel `c`.
    fn centre(&self, c: usize) -> Vec3 {
        let ijk = [
            c % self.n[0],
            (c / self.n[0]) % self.n[1],
            c / (self.n[0] * self.n[1]),
        ];
        [0, 1, 2].map(|a| self.origin[a] + (ijk[a] as f32 + 0.5) * self.dx)
    }

    fn cell_of(&self, at: Vec3) -> Option<usize> {
        let mut ijk = [0usize; 3];
        for a in 0..3 {
            let g = (at[a] - self.origin[a]) / self.dx;
            if !(g >= 0.0 && g < self.n[a] as f32) {
                return None;
            }
            ijk[a] = g as usize;
        }
        Some(ijk[0] + self.n[0] * (ijk[1] + self.n[1] * ijk[2]))
    }

    /// Metres under the surface at `at` (the voxel there).
    pub fn depth(&self, at: Vec3) -> f32 {
        self.cell_of(at).map_or(AIR_FAR, |c| self.depth[c])
    }

    /// The liquid's velocity at `at`: trilinear over the liquid voxels
    /// around it, `None` where none is.
    pub fn flow(&self, at: Vec3) -> Option<Vec3> {
        let g = [0, 1, 2].map(|a| (at[a] - self.origin[a]) / self.dx - 0.5);
        let base = g.map(|v| v.floor());
        let mut sum = [0.0f32; 3];
        let mut weight = 0.0f32;
        for corner in 0..8 {
            let mut idx = [0usize; 3];
            let mut w = 1.0;
            let mut outside = false;
            for a in 0..3 {
                let up = (corner >> a) & 1 == 1;
                let i = base[a] + if up { 1.0 } else { 0.0 };
                let f = g[a] - base[a];
                w *= if up { f } else { 1.0 - f };
                outside |= i < 0.0 || i >= self.n[a] as f32;
                idx[a] = i.max(0.0) as usize;
            }
            if outside || w <= 0.0 {
                continue;
            }
            let c = idx[0] + self.n[0] * (idx[1] + self.n[1] * idx[2]);
            if let Some(v) = self.flow[c] {
                (0..3).for_each(|a| sum[a] += w * v[a]);
                weight += w;
            }
        }
        (weight > 0.0).then(|| sum.map(|s| s / weight))
    }
}

/// The box around `points`; `None` when there are none or one isn't
/// finite.
fn bounds(points: &[(Vec3, Vec3)]) -> Option<(Vec3, Vec3)> {
    if points.is_empty() {
        return None;
    }
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for (p, _) in points {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    (0..3)
        .all(|a| lo[a].is_finite() && hi[a].is_finite())
        .then_some((lo, hi))
}

/// Per voxel, metres: in the liquid the distance to the nearest air
/// voxel less half a voxel (above 0), elsewhere minus the distance to
/// the nearest liquid voxel less half a voxel.
fn signed_depth(n: [usize; 3], (liquid, air): (&[bool], &[bool]), dx: f32) -> Vec<f32> {
    let inside = chamfer(n, |c| air[c]);
    let outside = chamfer(n, |c| liquid[c]);
    (0..liquid.len())
        .map(|c| {
            if liquid[c] {
                // A liquid with no air in reach (a full, closed tank).
                (inside[c].min(FULL) - 0.5) * dx
            } else if outside[c].is_finite() {
                -(outside[c] - 0.5) * dx
            } else {
                AIR_FAR
            }
        })
        .collect()
}

/// Per voxel, the distance in voxels to the nearest voxel `seed` holds
/// for (0 there), from a forward and a backward pass over the 26
/// neighbours; infinite when there is none.
fn chamfer(n: [usize; 3], seed: impl Fn(usize) -> bool) -> Vec<f32> {
    let cells = n[0] * n[1] * n[2];
    let mut d: Vec<f32> = (0..cells)
        .map(|c| if seed(c) { 0.0 } else { f32::INFINITY })
        .collect();
    let at = |i: usize, j: usize, k: usize| i + n[0] * (j + n[1] * k);
    let step = |di: i64, dj: i64, dk: i64| ((di * di + dj * dj + dk * dk) as f32).sqrt();
    // The neighbours before a voxel in x-fastest order; the backward pass
    // mirrors them.
    let mut before = Vec::new();
    for dk in -1i64..=0 {
        for dj in -1i64..=1 {
            for di in -1i64..=1 {
                let earlier = dk < 0 || (dk == 0 && (dj < 0 || (dj == 0 && di < 0)));
                if earlier {
                    before.push((di, dj, dk, step(di, dj, dk)));
                }
            }
        }
    }
    let size = n.map(|v| v as i64);
    for backward in [false, true] {
        for kk in 0..n[2] {
            for jj in 0..n[1] {
                for ii in 0..n[0] {
                    let (i, j, k) = if backward {
                        (n[0] - 1 - ii, n[1] - 1 - jj, n[2] - 1 - kk)
                    } else {
                        (ii, jj, kk)
                    };
                    let here = at(i, j, k);
                    let mut best = d[here];
                    for &(di, dj, dk, cost) in &before {
                        let s = if backward { -1 } else { 1 };
                        let q = [i as i64 + s * di, j as i64 + s * dj, k as i64 + s * dk];
                        if (0..3).any(|a| q[a] < 0 || q[a] >= size[a]) {
                            continue;
                        }
                        let other = d[at(q[0] as usize, q[1] as usize, q[2] as usize)];
                        best = best.min(other + cost);
                    }
                    d[here] = best;
                }
            }
        }
    }
    d
}

/// The fields of the liquids some rule or force reads, as their frames
/// stand.
#[derive(Default)]
pub(crate) struct LiquidFields {
    fields: Vec<LiquidField>,
}

impl LiquidFields {
    /// The fields of the liquids `wanted` names, from `frames`.
    /// `wanted` pairs each liquid with its domain's walls.
    pub fn of(wanted: &[(FlipId, Walls)], frames: &[FlipFrame]) -> LiquidFields {
        let fields = (frames.iter())
            .filter_map(|f| {
                let (_, walls) = wanted.iter().find(|(id, _)| *id == f.flip)?;
                LiquidField::of(f.flip, f, Some(*walls))
            })
            .collect();
        LiquidFields { fields }
    }

    fn get(&self, id: FlipId) -> Option<&LiquidField> {
        self.fields.iter().find(|f| f.id == id)
    }

    /// Metres under liquid `id`'s surface at `at`.
    pub fn depth(&self, id: FlipId, at: Vec3) -> f32 {
        self.get(id).map_or(AIR_FAR, |f| f.depth(at))
    }

    /// How liquid `id` flows at `at`; `None` outside it.
    pub fn flow(&self, id: FlipId, at: Vec3) -> Option<Vec3> {
        self.get(id)?.flow(at)
    }
}
