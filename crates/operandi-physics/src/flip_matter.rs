//! Sand, snow and the other materials are moving walls for the liquid
//! (`MpmDesc::push_bodies` and `FlipDesc::push_bodies` both on): water
//! poured against a sand bank is held back, a block of sand dropped into
//! a tank pushes the water aside and up.
//!
//! The material steps first, so the liquid meets it as it is at the end
//! of the frame, taken back along its points' velocities to the step in
//! hand. Every voxel near a material point (in a cube of
//! [`REACH`] point spacings around it, so that a heap leaves no gaps
//! between its points) is solid, moving at the mean velocity of the
//! points that cover it, the way a body's voxels are. What the liquid
//! does to the material is in `mpm_water.rs`.
//!
//! Own design, provisional: the liquid doesn't soak into the material.
//! Points in order, voxels in order: the same input gives the same bits.

use rayon::prelude::*;

use crate::flip::FlipFrame;
use crate::mpm::{MpmDesc, MpmFrame, MpmId};
use crate::smoke_advect::Dims;
use crate::smoke_world::Solids;

/// How many voxels away a particle in the material looks for room.
const OUT_VOXELS: usize = 2;
/// How far inside the free voxel it is put, in voxels.
const OUT_INSET: f32 = 0.05;
/// Half the side of the cube of voxels a material point fills, in point
/// spacings: a little more than half, so the cubes of neighbours overlap.
pub(crate) const REACH: f32 = 0.75;

/// A material the liquid meets: which one and how far apart its points
/// started.
#[derive(Clone, Copy, Debug)]
struct MatterOf {
    mpm: MpmId,
    spacing: f32,
}

/// The materials the liquid meets, where they are at the end of the
/// frame being stepped.
#[derive(Default)]
pub(crate) struct Matter {
    of: Vec<MatterOf>,
    frames: Vec<MpmFrame>,
}

impl Matter {
    /// The materials of `descs` that push bodies.
    pub fn of(descs: &[MpmDesc]) -> Matter {
        Matter {
            of: (descs.iter())
                .filter(|d| d.push_bodies && d.collide && d.spacing > 0.0)
                .map(|d| MatterOf {
                    mpm: d.id,
                    spacing: d.spacing,
                })
                .collect(),
            frames: Vec::new(),
        }
    }

    /// Whether any material may meet the liquid.
    pub fn any(&self) -> bool {
        !self.of.is_empty()
    }

    /// Keeps the materials as they are after their step this frame.
    pub fn see(&mut self, frames: &[MpmFrame]) {
        if self.any() {
            self.frames = (frames.iter())
                .filter(|f| self.of.iter().any(|o| o.mpm == f.mpm))
                .cloned()
                .collect();
        }
    }

    /// Marks the voxels of `d` the materials fill `back` seconds before
    /// the frame's end as solid, with their velocity; voxels a body fills
    /// keep the body's.
    pub fn mark(&self, d: &Dims, back: f32, solids: &mut Solids) {
        let mut sums: Vec<(f32, [f32; 3])> = Vec::new();
        for frame in &self.frames {
            let Some(of) = self.of.iter().find(|o| o.mpm == frame.mpm) else {
                continue;
            };
            let half = REACH * of.spacing;
            for (p, v) in frame.positions.iter().zip(&frame.velocities) {
                let at: [f32; 3] = std::array::from_fn(|a| p[a] - v[a] * back);
                let Some((lo, hi)) = voxels_around(d, at, half) else {
                    continue;
                };
                if sums.is_empty() {
                    sums = vec![(0.0, [0.0; 3]); d.cells()];
                }
                for k in lo[2]..=hi[2] {
                    for j in lo[1]..=hi[1] {
                        for i in lo[0]..=hi[0] {
                            let c = d.cell(i, j, k);
                            if solids.solid[c] && sums[c].0 == 0.0 {
                                // A body's.
                                continue;
                            }
                            sums[c].0 += 1.0;
                            for (sum, v) in sums[c].1.iter_mut().zip(v) {
                                *sum += v;
                            }
                        }
                    }
                }
            }
        }
        if sums.is_empty() {
            return;
        }
        solids.matter = vec![false; d.cells()];
        for (c, (n, sum)) in sums.into_iter().enumerate() {
            if n > 0.0 {
                solids.solid[c] = true;
                solids.matter[c] = true;
                solids.velocity[c] = sum.map(|s| s / n);
            }
        }
    }
}

/// Puts each particle that ended a step in a voxel the material fills
/// into the nearest voxel it leaves free (within [`OUT_VOXELS`]), just
/// inside it, moving with the material across the face: water kept out
/// of a heap that moved into it. Without this the water swept into a
/// heap stayed there, outside the pressure solve, and a lump dropped in
/// swallowed the water around it.
pub(crate) fn keep_out(d: &Dims, solids: &Solids, particles: &mut FlipFrame) {
    let reach = OUT_VOXELS as i64;
    let moved: Vec<Option<([f32; 3], [f32; 3])>> = (particles.positions.par_iter())
        .map(|p| {
            let at = voxel_of(d, *p)?;
            let c = d.cell(at[0], at[1], at[2]);
            if !solids.matter[c] {
                return None;
            }
            let mut best: Option<(f32, [f32; 3])> = None;
            for dk in -reach..=reach {
                for dj in -reach..=reach {
                    for di in -reach..=reach {
                        let ijk = [at[0] as i64 + di, at[1] as i64 + dj, at[2] as i64 + dk];
                        if (0..3).any(|a| ijk[a] < 0 || ijk[a] >= d.n[a] as i64) {
                            continue;
                        }
                        let n = ijk.map(|v| v as usize);
                        if solids.solid[d.cell(n[0], n[1], n[2])] {
                            continue;
                        }
                        // The nearest place in that voxel, a little in.
                        let inset = OUT_INSET * d.dx;
                        let q: [f32; 3] = std::array::from_fn(|a| {
                            let lo = d.origin[a] + n[a] as f32 * d.dx + inset;
                            p[a].clamp(lo, lo + d.dx - 2.0 * inset)
                        });
                        let far: f32 = (0..3).map(|a| (q[a] - p[a]).powi(2)).sum();
                        if best.is_none_or(|(b, _)| far < b) {
                            best = Some((far, q));
                        }
                    }
                }
            }
            best.map(|(_, q)| (q, solids.velocity[c]))
        })
        .collect();
    for (i, m) in moved.into_iter().enumerate() {
        if let Some((q, v)) = m {
            particles.positions[i] = q;
            particles.velocities[i] = v;
        }
    }
}

/// The voxel of `d` that `p` is in, if any.
fn voxel_of(d: &Dims, p: [f32; 3]) -> Option<[usize; 3]> {
    let mut at = [0usize; 3];
    for a in 0..3 {
        let g = ((p[a] - d.origin[a]) / d.dx).floor();
        if !g.is_finite() || g < 0.0 || g >= d.n[a] as f32 {
            return None;
        }
        at[a] = g as usize;
    }
    Some(at)
}

/// The voxels of `d` whose centres are within `half` of `at` along each
/// axis, and at least the one `at` is in; `None` outside the grid.
fn voxels_around(d: &Dims, at: [f32; 3], half: f32) -> Option<([usize; 3], [usize; 3])> {
    let mut lo = [0usize; 3];
    let mut hi = [0usize; 3];
    for a in 0..3 {
        let g = (at[a] - d.origin[a]) / d.dx;
        if !g.is_finite() || g < 0.0 || g >= d.n[a] as f32 {
            return None;
        }
        let own = g.floor() as usize;
        let reach = half / d.dx;
        let first = (g - reach - 0.5).ceil().max(0.0) as usize;
        let last = ((g + reach - 0.5).floor().max(0.0) as usize).min(d.n[a] - 1);
        lo[a] = first.min(own);
        hi[a] = last.max(own);
    }
    Some((lo, hi))
}
