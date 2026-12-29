//! Cloth is a wall the liquid can't flow through (`ClothDesc::push_bodies`
//! and `FlipDesc::push_bodies` both on): a sheet held under a tap catches
//! the water, a flag dragged through a tank pushes it along, a hammock
//! holds what is poured in.
//!
//! The liquid steps before the cloth, so it meets the cloth of the frame
//! before, moved on along its velocities to the step in hand. Every
//! voxel face whose link between the two voxel centres goes through a
//! cloth triangle is shut in the pressure projection, with the cloth's
//! velocity there across it, the way a body's faces are: no liquid flows
//! through, and the cloth's motion across itself pushes the liquid (its
//! motion along itself doesn't). A particle whose hop
//! would take it through a triangle stops on its own side, with the
//! cloth's velocity across it. What the liquid does to the cloth is in
//! `cloth_liquid.rs`.
//!
//! Own design. Triangles in cloth order, faces in triangle order: the
//! same input gives the same bits.

use std::collections::HashMap;

use parry3d::math::Vector;

use crate::cloth::{ClothDesc, ClothFrame, ClothId};
use crate::flip_level::SolidFaces;
use crate::smoke_advect::Dims;

/// Closer to a triangle's plane than this share of a voxel, a particle is
/// put back on its side.
const MARGIN: f32 = 0.05;
/// A link that passes this close outside a triangle's edge (in its
/// barycentric weights) still counts as through it, so that no gap opens
/// between two triangles that share the edge.
const EDGE_SLACK: f32 = 1.0e-4;
/// Shorter than this a length counts as none.
const TINY: f32 = 1.0e-12;
/// At most this many (bucket, triangle) entries in one [`ClothWalls`]:
/// past it the buckets grow. A cloth blown up to metres across filled
/// every voxel its triangles' boxes reached and asked for gigabytes.
const MOST_ENTRIES: usize = 1 << 21;

/// A cloth the liquid meets: which one and its triangles.
#[derive(Clone, Debug)]
pub(crate) struct ClothSheet {
    pub cloth: ClothId,
    pub triangles: Vec<[u32; 3]>,
}

impl ClothSheet {
    /// The cloths of `descs` that liquid that pushes bodies meets.
    pub fn of(descs: &[ClothDesc]) -> Vec<ClothSheet> {
        Self::kept(descs, |d| d.push_bodies && d.collide)
    }

    /// The cloths of `descs` that meet other cloths (`cloth_cloth.rs`).
    pub fn meeting(descs: &[ClothDesc]) -> Vec<ClothSheet> {
        Self::kept(descs, ClothDesc::meets_cloths)
    }

    fn kept(descs: &[ClothDesc], keep: impl Fn(&ClothDesc) -> bool) -> Vec<ClothSheet> {
        (descs.iter())
            .filter(|d| keep(d) && !d.triangles.is_empty())
            .map(|d| ClothSheet {
                cloth: d.id,
                triangles: d.triangles.clone(),
            })
            .collect()
    }
}

/// The bucket size for `walls`: `dx`, doubled until the buckets their
/// boxes reach hold at most [`MOST_ENTRIES`] entries.
fn bucket_for(walls: &[Wall], dx: f32) -> f32 {
    let mut bucket = dx;
    loop {
        let entries = walls.iter().try_fold(0usize, |sum, w| {
            let cells = ((w.hi - w.lo) / bucket).floor() + Vector::ONE;
            let count = (cells.x as f64) * (cells.y as f64) * (cells.z as f64);
            let total = sum as f64 + count;
            (total <= MOST_ENTRIES as f64).then_some(total as usize)
        });
        if entries.is_some() || !bucket.is_finite() {
            return bucket;
        }
        bucket *= 2.0;
    }
}

/// A voxel face a cloth triangle shut: across which axis, the voxel above
/// it, the triangle and where on it.
pub(crate) struct ShutFace {
    axis: usize,
    ijk: [usize; 3],
    wall: u32,
    weights: [f32; 3],
}

/// A hop a cloth triangle stopped: the sheet (in [`ClothWalls::new`]'s
/// order), the triangle's points, where on it (barycentric weights) and
/// the velocity change the stop gave.
pub(crate) struct Hit {
    pub sheet: u32,
    pub points: [u32; 3],
    pub weights: [f32; 3],
    pub change: Vector,
}

/// One cloth triangle where it is at the start of a step, and how its
/// corners move.
#[derive(Clone, Copy)]
struct Wall {
    /// Which sheet (in [`ClothWalls::new`]'s order) and which points.
    sheet: u32,
    points: [u32; 3],
    at: [Vector; 3],
    velocity: [Vector; 3],
    lo: Vector,
    hi: Vector,
}

/// The cloth triangles for one liquid step, bucketed by voxel.
#[derive(Default)]
pub(crate) struct ClothWalls {
    walls: Vec<Wall>,
    /// Voxel (in cells of `dx`) to the walls whose box reaches it.
    near: HashMap<[i32; 3], Vec<u32>>,
    dx: f32,
    /// The size of the buckets in `near`: `dx`, or larger when that would
    /// make more than [`MOST_ENTRIES`].
    bucket: f32,
    lo: Vector,
    hi: Vector,
}

impl ClothWalls {
    /// The triangles of `sheets` from `cloths` (but those on a torn
    /// spring, a burnt point or rubber peeling off the liquid it held,
    /// `cloth_hold::peeling`), moved on by `since` seconds along their
    /// points' velocities, bucketed in voxels of `dx`.
    pub fn new(sheets: &[ClothSheet], cloths: &[ClothFrame], since: f32, dx: f32) -> ClothWalls {
        ClothWalls::build(sheets, cloths, Some(since), dx)
    }

    /// The triangles of `sheets` where `cloths` has them, standing still.
    pub fn still(sheets: &[ClothSheet], cloths: &[ClothFrame], dx: f32) -> ClothWalls {
        ClothWalls::build(sheets, cloths, None, dx)
    }

    /// `since`: how far on to move them, `None` to hold them still.
    fn build(
        sheets: &[ClothSheet],
        cloths: &[ClothFrame],
        since: Option<f32>,
        dx: f32,
    ) -> ClothWalls {
        let mut walls = Vec::new();
        for (s, sheet) in sheets.iter().enumerate() {
            let Some(frame) = cloths.iter().find(|c| c.cloth == sheet.cloth) else {
                continue;
            };
            let n = frame.positions.len().min(frame.velocities.len());
            let removed = frame.removed();
            let gone = |i: u32| removed.get(i as usize).copied().unwrap_or(false);
            let peeling = crate::cloth_hold::peeling(frame, &removed);
            for t in &sheet.triangles {
                // A torn spring or a burnt point opened the cloth there:
                // the liquid goes through the gap. Rubber peeling off the
                // water it held is no wall either.
                if t.iter().any(|&i| i as usize >= n || gone(i) || peeling(i))
                    || crate::cloth_tear::on_torn(t, &frame.torn)
                {
                    continue;
                }
                let velocity = match since {
                    Some(_) => t.map(|i| Vector::from_array(frame.velocities[i as usize])),
                    None => [Vector::ZERO; 3],
                };
                let ahead = since.unwrap_or(0.0);
                let at = [0, 1, 2].map(|c| {
                    Vector::from_array(frame.positions[t[c] as usize]) + velocity[c] * ahead
                });
                if !at.iter().chain(&velocity).all(|v| v.is_finite()) {
                    continue;
                }
                let lo = at[0].min(at[1]).min(at[2]);
                let hi = at[0].max(at[1]).max(at[2]);
                walls.push(Wall {
                    sheet: s as u32,
                    points: *t,
                    at,
                    velocity,
                    lo,
                    hi,
                });
            }
        }
        let dx = dx.max(TINY);
        let mut all = ClothWalls {
            bucket: bucket_for(&walls, dx),
            walls,
            dx,
            lo: Vector::INFINITY,
            hi: Vector::NEG_INFINITY,
            ..ClothWalls::default()
        };
        for (n, w) in all.walls.iter().enumerate() {
            all.lo = all.lo.min(w.lo);
            all.hi = all.hi.max(w.hi);
            let (a, b) = (all.voxel(w.lo), all.voxel(w.hi));
            for k in a[2]..=b[2] {
                for j in a[1]..=b[1] {
                    for i in a[0]..=b[0] {
                        all.near.entry([i, j, k]).or_default().push(n as u32);
                    }
                }
            }
        }
        all
    }

    /// The voxel size the triangles are bucketed in.
    pub fn dx(&self) -> f32 {
        self.dx
    }

    pub fn is_empty(&self) -> bool {
        self.walls.is_empty()
    }

    /// The first and last buckets of the box `lo` to `hi`, inside the
    /// walls' own box: a point flung far away doesn't walk through
    /// millions of empty buckets.
    fn buckets(&self, lo: Vector, hi: Vector) -> ([i32; 3], [i32; 3]) {
        let (a, b) = (self.voxel(lo), self.voxel(hi));
        let (first, last) = (self.voxel(self.lo), self.voxel(self.hi));
        (
            [0, 1, 2].map(|c| a[c].max(first[c])),
            [0, 1, 2].map(|c| b[c].min(last[c])),
        )
    }

    /// The bucket of `near` that holds `p`.
    fn voxel(&self, p: Vector) -> [i32; 3] {
        (p / self.bucket).floor().as_ivec3().to_array()
    }

    /// Shuts every face of `d` whose link between voxel centres goes
    /// through a triangle, with the triangle's velocity across it there;
    /// the faces it shut.
    pub fn shut(&self, d: &Dims, faces: &mut SolidFaces) -> Vec<ShutFace> {
        let mut shut = Vec::new();
        for (n, w) in self.walls.iter().enumerate() {
            for axis in 0..3 {
                shut_across(d, (n as u32, w), axis, faces, &mut shut);
            }
        }
        shut
    }

    /// What the pressure (folded, per voxel of `d`, zero in the air) did
    /// to the cloth across the `shut` faces over the step: per sheet and
    /// point, the impulse (`area` per unit of pressure on a face).
    pub fn pressed(
        &self,
        d: &Dims,
        shut: &[ShutFace],
        pressure: &[f64],
        area: f64,
    ) -> Vec<(u32, u32, Vector)> {
        let mut out = Vec::new();
        if pressure.len() != d.cells() {
            return out;
        }
        for f in shut {
            let mut below = f.ijk;
            below[f.axis] -= 1;
            let (lo, hi) = (
                pressure[d.cell(below[0], below[1], below[2])],
                pressure[d.cell(f.ijk[0], f.ijk[1], f.ijk[2])],
            );
            let push = ((lo - hi) * area) as f32;
            if push == 0.0 || !push.is_finite() {
                continue;
            }
            let w = &self.walls[f.wall as usize];
            let mut along = Vector::ZERO;
            along[f.axis] = push;
            for c in 0..3 {
                out.push((w.sheet, w.points[c], along * f.weights[c]));
            }
        }
        out
    }

    /// A particle hopped from `from` to `p` over `hop` seconds: when that
    /// took it through a triangle (as the triangle moved), it goes back to
    /// its own side, `MARGIN` of a voxel off, and its velocity across the
    /// triangle becomes the triangle's. Whether it was stopped.
    pub fn stop(&self, from: [f32; 3], p: &mut [f32; 3], v: &mut [f32; 3], hop: f32) -> bool {
        let (mut x, mut vel) = (Vector::from_array(*p), Vector::from_array(*v));
        let hit = self.stop_with(Vector::from_array(from), (&mut x, &mut vel), hop, 0.0);
        *p = x.to_array();
        *v = vel.to_array();
        hit.is_some()
    }

    /// [`Self::stop`] with Coulomb `friction` against the cloth along it;
    /// says which triangle stopped the hop, where on it and the velocity
    /// change it gave (`mpm_cloth.rs` hands that to the cloth).
    pub fn stop_with(
        &self,
        a: Vector,
        (p, v): (&mut Vector, &mut Vector),
        hop: f32,
        friction: f32,
    ) -> Option<Hit> {
        if self.walls.is_empty() {
            return None;
        }
        let b = *p;
        let margin = MARGIN * self.dx;
        let (lo, hi) = (
            a.min(b) - Vector::splat(margin),
            a.max(b) + Vector::splat(margin),
        );
        if hi.cmplt(self.lo).any() || lo.cmpgt(self.hi).any() {
            return None;
        }
        let (n, _, weights) = self.first_hit(a, b, hop, lo, hi)?;
        let w = &self.walls[n as usize];
        let at = |t: f32| {
            (0..3)
                .map(|c| (w.at[c] + w.velocity[c] * t) * weights[c])
                .sum::<Vector>()
        };
        let surface: Vector = (0..3).map(|c| w.velocity[c] * weights[c]).sum();
        let normal = (w.at[1] - w.at[0])
            .cross(w.at[2] - w.at[0])
            .normalize_or_zero();
        // The side it came from.
        let side = if (a - w.at[0]).dot(normal) >= 0.0 {
            normal
        } else {
            -normal
        };
        // Where the triangle gets to by the hop's end: the particle rides
        // along on its side for the rest of the hop.
        let place = at(hop) + side * margin;
        let was = *v;
        let into = (surface - was).dot(side);
        let mut vel = was + side * into;
        if friction > 0.0 {
            // Coulomb: the slip along the cloth loses at most `friction`
            // times what the stop took across it.
            let slip = (vel - surface) - side * (vel - surface).dot(side);
            let size = slip.length();
            if size > TINY {
                vel -= slip * ((friction * into.abs()).min(size) / size);
            }
        }
        *p = place;
        *v = vel;
        Some(Hit {
            sheet: w.sheet,
            points: w.points,
            weights,
            change: vel - was,
        })
    }

    /// The first triangle the hop from `a` to `b` goes through, seen from
    /// the triangles as they move over the `hop`: its index, how far
    /// through the hop (0 to 1) and the barycentric weights there.
    fn first_hit(
        &self,
        a: Vector,
        b: Vector,
        hop: f32,
        lo: Vector,
        hi: Vector,
    ) -> Option<(u32, f32, [f32; 3])> {
        let (va, vb) = self.buckets(lo, hi);
        let mut best: Option<(u32, f32, [f32; 3])> = None;
        let mut seen: Vec<u32> = Vec::new();
        for k in va[2]..=vb[2] {
            for j in va[1]..=vb[1] {
                for i in va[0]..=vb[0] {
                    let Some(list) = self.near.get(&[i, j, k]) else {
                        continue;
                    };
                    for &n in list {
                        if seen.contains(&n) {
                            continue;
                        }
                        seen.push(n);
                        let w = &self.walls[n as usize];
                        // In the triangle's frame (its mean motion over
                        // the hop taken off): the hop's end goes back by
                        // how far the triangle went.
                        let moved = (w.velocity[0] + w.velocity[1] + w.velocity[2]) * (hop / 3.0);
                        let Some((s, weights)) = through(&w.at, a, b - moved) else {
                            continue;
                        };
                        if best.is_none_or(|(_, t, _)| s < t) {
                            best = Some((n, s, weights));
                        }
                    }
                }
            }
        }
        best
    }

    /// A point that came from `from` and is now within `gap` of a cloth
    /// triangle on that side goes out to `gap` from it, straight across:
    /// two cloths kept apart by their thickness (`cloth_cloth.rs`). The
    /// hit's change is how far it moved.
    pub fn keep_apart(&self, from: Vector, p: &mut Vector, gap: f32) -> Option<Hit> {
        if self.walls.is_empty() {
            return None;
        }
        let pad = Vector::splat(gap);
        if (*p + pad).cmplt(self.lo).any() || (*p - pad).cmpgt(self.hi).any() {
            return None;
        }
        let near = self.nearest(*p, gap)?;
        let w = &self.walls[near.wall as usize];
        let side = if near.side { near.normal } else { -near.normal };
        // Only from the side it was on: one that got through is the
        // crossing check's.
        if (from - w.at[0]).dot(side) < 0.0 {
            return None;
        }
        let off = (*p - near.point).dot(side);
        if off >= gap {
            return None;
        }
        let change = side * (gap - off);
        *p += change;
        Some(Hit {
            sheet: w.sheet,
            points: w.points,
            weights: near.weights,
            change,
        })
    }

    /// A point resting on a cloth triangle, within `band` of it on the
    /// side it came from (`from`), and moving into it, loses that motion
    /// (with Coulomb `friction` along it). A heap at rest on cloth then
    /// leans on it every substep, not only on the substeps a point gets
    /// through the margin, which shook the sheet.
    pub fn touch(
        &self,
        from: Vector,
        (p, v): (&mut Vector, &mut Vector),
        (hop, band, friction): (f32, f32, f32),
    ) -> Option<Hit> {
        if self.walls.is_empty() {
            return None;
        }
        let pad = Vector::splat(band);
        if (*p + pad).cmplt(self.lo).any() || (*p - pad).cmpgt(self.hi).any() {
            return None;
        }
        let near = self.nearest(*p, band)?;
        let w = &self.walls[near.wall as usize];
        // Where the triangle has got to by the hop's end.
        let surface: Vector = (0..3).map(|c| w.velocity[c] * near.weights[c]).sum();
        let side = if near.side { near.normal } else { -near.normal };
        if (from - (near.point - surface * hop)).dot(side) < 0.0 && (from - w.at[0]).dot(side) < 0.0
        {
            return None;
        }
        let was = *v;
        let into = (surface - was).dot(side);
        if into <= 0.0 {
            return None;
        }
        let mut vel = was + side * into;
        if friction > 0.0 {
            let slip = (vel - surface) - side * (vel - surface).dot(side);
            let size = slip.length();
            if size > TINY {
                vel -= slip * ((friction * into).min(size) / size);
            }
        }
        *v = vel;
        Some(Hit {
            sheet: w.sheet,
            points: w.points,
            weights: near.weights,
            change: vel - was,
        })
    }
}

impl ClothWalls {
    /// The nearest place on the cloth to `x` within `band` of a
    /// triangle's plane, inside the triangle: where it is, the way from
    /// the cloth towards `x` there, and the triangle's points and weights
    /// (with no change), for particles that stick to cloth
    /// (`particle_cloth.rs`).
    pub fn nearest_hit(&self, x: Vector, band: f32) -> Option<(Vector, Vector, Hit)> {
        if self.walls.is_empty() {
            return None;
        }
        let pad = Vector::splat(band);
        if (x + pad).cmplt(self.lo).any() || (x - pad).cmpgt(self.hi).any() {
            return None;
        }
        let near = self.nearest(x, band)?;
        let w = &self.walls[near.wall as usize];
        let side = if near.side { near.normal } else { -near.normal };
        let hit = Hit {
            sheet: w.sheet,
            points: w.points,
            weights: near.weights,
            change: Vector::ZERO,
        };
        Some((near.point, side, hit))
    }

    /// The cloth went from `self` to `after` (the same triangles) over the
    /// frame while each particle went from where `from` has it (by id) to
    /// where it is: one that is now on the other side of the cloth than
    /// it was at the start (the cloth lifted under water resting on it, or
    /// a hop the liquid's own check missed) goes back to its side of the
    /// cloth as it is, with the cloth's velocity across it. The side is
    /// that of the nearest triangle, for particles within a voxel of the
    /// cloth whose nearest place on it is inside a triangle.
    pub fn resettle(
        &self,
        after: &ClothWalls,
        start: impl Fn(usize) -> Option<[f32; 3]>,
        (positions, velocities): (&mut [[f32; 3]], &mut [[f32; 3]]),
    ) {
        if self.walls.len() != after.walls.len() || self.walls.is_empty() {
            return;
        }
        let margin = MARGIN * self.dx;
        let band = self.dx;
        let pad = Vector::splat(band);
        let (lo, hi) = (self.lo.min(after.lo) - pad, self.hi.max(after.hi) + pad);
        for (i, (p, v)) in positions.iter_mut().zip(velocities.iter_mut()).enumerate() {
            let b = Vector::from_array(*p);
            if b.cmplt(lo).any() || b.cmpgt(hi).any() {
                continue;
            }
            let Some(first) = start(i) else {
                continue;
            };
            let a = Vector::from_array(first);
            let Some(now) = self.moved_through(after, a, b, band) else {
                continue;
            };
            let w = &after.walls[now.wall as usize];
            let side = if now.side { now.normal } else { -now.normal };
            let surface: Vector = (0..3).map(|c| w.velocity[c] * now.weights[c]).sum();
            let mut vel = Vector::from_array(*v);
            vel += side * (surface - vel).dot(side);
            *p = (now.point + side * margin).to_array();
            *v = vel.to_array();
        }
    }

    /// Where on the cloth as it is (`after`) a particle that went from `a`
    /// to `b` belongs when it went through the cloth on the way, with
    /// `side` the side it belongs on: through a triangle as seen from the
    /// triangle on its way from `self` to `after`, or else on the other
    /// side of its nearest triangle at the end than at the start.
    fn moved_through(&self, after: &ClothWalls, a: Vector, b: Vector, band: f32) -> Option<Near> {
        let pad = Vector::splat(band);
        if let Some((n, weights)) = self.crossed(after, a, b, (a.min(b) - pad, a.max(b) + pad)) {
            let (was, now) = (&self.walls[n as usize], &after.walls[n as usize]);
            let normal = |t: &[Vector; 3]| (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
            let side = (a - was.at[0]).dot(normal(&was.at)) >= 0.0;
            return Some(Near {
                wall: n,
                point: (0..3).map(|c| now.at[c] * weights[c]).sum(),
                normal: normal(&now.at),
                weights,
                side,
            });
        }
        let (was, now) = (self.nearest(a, band)?, after.nearest(b, band)?);
        (was.side != now.side).then_some(Near {
            side: was.side,
            ..now
        })
    }

    /// The first triangle the particle's way from `a` to `b` went through
    /// as seen from the triangle on its way from `self` to `after`, and the
    /// barycentric weights there.
    fn crossed(
        &self,
        after: &ClothWalls,
        a: Vector,
        b: Vector,
        (lo, hi): (Vector, Vector),
    ) -> Option<(u32, [f32; 3])> {
        let mut best: Option<(u32, f32, [f32; 3])> = None;
        let mut seen: Vec<u32> = Vec::new();
        for walls in [self, after] {
            let (va, vb) = walls.buckets(lo, hi);
            for k in va[2]..=vb[2] {
                for j in va[1]..=vb[1] {
                    for i in va[0]..=vb[0] {
                        for &n in walls.near.get(&[i, j, k]).into_iter().flatten() {
                            if seen.contains(&n) {
                                continue;
                            }
                            seen.push(n);
                            let (was, now) = (&self.walls[n as usize], &after.walls[n as usize]);
                            let moved = (0..3).map(|c| now.at[c] - was.at[c]).sum::<Vector>() / 3.0;
                            let Some((s, weights)) = through(&was.at, a, b - moved) else {
                                continue;
                            };
                            if best.is_none_or(|(_, t, _)| s < t) {
                                best = Some((n, s, weights));
                            }
                        }
                    }
                }
            }
        }
        best.map(|(n, _, w)| (n, w))
    }

    /// The nearest triangle within `band` of `x` whose plane `x` lies over
    /// (its foot inside the triangle).
    fn nearest(&self, x: Vector, band: f32) -> Option<Near> {
        let pad = Vector::splat(band);
        let (va, vb) = self.buckets(x - pad, x + pad);
        let mut best: Option<(f32, Near)> = None;
        let mut seen: Vec<u32> = Vec::new();
        for k in va[2]..=vb[2] {
            for j in va[1]..=vb[1] {
                for i in va[0]..=vb[0] {
                    for &n in self.near.get(&[i, j, k]).into_iter().flatten() {
                        if seen.contains(&n) {
                            continue;
                        }
                        seen.push(n);
                        let t = &self.walls[n as usize].at;
                        let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
                        if normal == Vector::ZERO {
                            continue;
                        }
                        let off = (x - t[0]).dot(normal);
                        if off.abs() > band || best.as_ref().is_some_and(|(d, _)| off.abs() >= *d) {
                            continue;
                        }
                        let Some((_, weights)) = through(t, x + normal * band, x - normal * band)
                        else {
                            continue;
                        };
                        let point: Vector = (0..3).map(|c| t[c] * weights[c]).sum();
                        let near = Near {
                            wall: n,
                            point,
                            normal,
                            weights,
                            side: off >= 0.0,
                        };
                        best = Some((off.abs(), near));
                    }
                }
            }
        }
        best.map(|(_, n)| n)
    }
}

/// The nearest place on the cloth to a particle.
struct Near {
    wall: u32,
    point: Vector,
    normal: Vector,
    weights: [f32; 3],
    /// Whether the particle is on the side the normal points to.
    side: bool,
}

/// Where the segment from `a` to `b` goes through triangle `t`: how far
/// along (0 to 1) and the barycentric weights there (Möller–Trumbore).
fn through(t: &[Vector; 3], a: Vector, b: Vector) -> Option<(f32, [f32; 3])> {
    let dir = b - a;
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() <= TINY {
        return None;
    }
    let inv = 1.0 / det;
    let s = a - t[0];
    let u = s.dot(p) * inv;
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    let slack = -EDGE_SLACK;
    if u < slack || v < slack || u + v > 1.0 + EDGE_SLACK {
        return None;
    }
    let along = e2.dot(q) * inv;
    (0.0..=1.0)
        .contains(&along)
        .then_some((along, [1.0 - u - v, u, v]))
}

/// Shuts the faces across `axis` whose link along `axis` (between the
/// voxel centres either side) goes through `w`.
fn shut_across(
    d: &Dims,
    (n, w): (u32, &Wall),
    axis: usize,
    faces: &mut SolidFaces,
    shut: &mut Vec<ShutFace>,
) {
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    let size = d.face_size(axis);
    // The links run along `axis` at the voxel centres across u and v.
    let centre_range = |a: usize| {
        let first = ((w.lo[a] - d.origin[a]) / d.dx - 0.5).ceil().max(0.0) as usize;
        let last = ((w.hi[a] - d.origin[a]) / d.dx - 0.5).floor();
        (
            first,
            (last >= 0.0).then(|| (last as usize).min(d.n[a].saturating_sub(1))),
        )
    };
    let ((u0, Some(u1)), (v0, Some(v1))) = (centre_range(u), centre_range(v)) else {
        return;
    };
    let normal = (w.at[1] - w.at[0]).cross(w.at[2] - w.at[0]);
    if normal[axis].abs() <= TINY {
        return;
    }
    let across = normal.normalize();
    for jv in v0..=v1 {
        for ju in u0..=u1 {
            let mut start = Vector::ZERO;
            start[u] = d.origin[u] + (ju as f32 + 0.5) * d.dx;
            start[v] = d.origin[v] + (jv as f32 + 0.5) * d.dx;
            start[axis] = w.lo[axis] - d.dx;
            let mut end = start;
            end[axis] = w.hi[axis] + d.dx;
            let Some((along, weights)) = through(&w.at, start, end) else {
                continue;
            };
            let s = start[axis] + along * (end[axis] - start[axis]);
            // The face nearest the crossing: its link spans s.
            let i = ((s - d.origin[axis]) / d.dx).round();
            if i < 1.0 || i >= d.n[axis] as f32 {
                continue;
            }
            let mut ijk = [0usize; 3];
            ijk[axis] = i as usize;
            ijk[u] = ju;
            ijk[v] = jv;
            let face = ijk[0] + size[0] * (ijk[1] + size[1] * ijk[2]);
            // Only the cloth's motion across itself pushes the liquid: a
            // sheet sliding along its plane (a popped balloon's rubber
            // peeling back) leaves the liquid be.
            let moving: Vector = (0..3).map(|c| w.velocity[c] * weights[c]).sum();
            let speed = moving.dot(across) * across[axis];
            faces.open[axis][face] = 0.0;
            faces.velocity[axis][face] = speed;
            shut.push(ShutFace {
                axis,
                ijk,
                wall: n,
                weights,
            });
        }
    }
}
