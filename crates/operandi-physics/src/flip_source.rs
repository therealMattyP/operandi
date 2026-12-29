//! Shapes kept full of liquid (PHYS-Q61, our own design): a tap, a nozzle,
//! a spring.
//!
//! Each step, before the liquid moves, a source tops up its voxels to a
//! starting fill's particles and gives the liquid in it its velocity. A
//! moving source works on its shape swept back against its velocity by
//! the step: what is there is what moves into or through the shape during
//! the step, so after the move the liquid leaves the shape as one stream,
//! as much as moves through it (its cross-section times its speed), with
//! no gap even when a step moves further than the shape is deep. A still
//! source keeps a pool topped up to its shape.
//!
//! Topping up counts, per voxel, the particles inside the swept shape
//! against the starting fill's share of that voxel inside it, and adds a
//! random choice of the missing ones from the fill's own jittered samples.
//! A voxel with deep liquid of a narrow band is full. Nothing is carried
//! between steps: the counts come from the particles, the jitter and the
//! choice from the setup's seed, the source and the step.

use std::cell::RefCell;

use crate::flip::{FlipDesc, FlipFrame};
use crate::flip_grid::{Faces, grid_point};
use crate::flip_seed::{FillShape, Inside, PlacedCollider, StepTime, inside_of, seed_shapes, unit};
use crate::smoke_advect::Dims;

/// Mixed into the seed so a source's jitter isn't a fill's.
const SOURCE_KEY: u64 = 0x5ec0_50ce;
/// A swept shape is tested every this many voxels along its sweep.
const SWEEP_SPACING: f32 = 0.5;
/// Sub-voxel points per axis that measure a voxel's share of a shape
/// when the particles per voxel aren't a cube.
const SHARE_SIDE: usize = 3;

/// The voxels of a box of the domain.
struct Block {
    lo: [usize; 3],
    n: [usize; 3],
}

impl Block {
    /// The domain's voxels that `lo..=hi` (world space) touches; `None`
    /// when that misses the domain.
    fn around(d: &Dims, lo: [f32; 3], hi: [f32; 3]) -> Option<Block> {
        let (glo, ghi) = (grid_point(d, lo), grid_point(d, hi));
        let mut first = [0; 3];
        let mut n = [0; 3];
        for a in 0..3 {
            let top = d.n[a] as f32 - 1.0;
            if ghi[a] < 0.0 || glo[a] >= top + 1.0 {
                return None;
            }
            let (a0, a1) = (
                glo[a].floor().clamp(0.0, top),
                ghi[a].floor().clamp(0.0, top),
            );
            first[a] = a0 as usize;
            n[a] = (a1 - a0) as usize + 1;
        }
        Some(Block { lo: first, n })
    }

    fn len(&self) -> usize {
        self.n.iter().product()
    }

    /// The index of the voxel `ijk`, when it is in the block.
    fn index_ijk(&self, ijk: [usize; 3]) -> Option<usize> {
        let mut at = [0; 3];
        for a in 0..3 {
            if ijk[a] < self.lo[a] || ijk[a] >= self.lo[a] + self.n[a] {
                return None;
            }
            at[a] = ijk[a] - self.lo[a];
        }
        Some(at[0] + self.n[0] * (at[1] + self.n[1] * at[2]))
    }

    /// The index of the voxel holding `p`, when it is in the block.
    fn index(&self, d: &Dims, p: [f32; 3]) -> Option<usize> {
        let g = grid_point(d, p);
        if (0..3).any(|a| g[a] < 0.0) {
            return None;
        }
        self.index_ijk(g.map(|v| v.floor() as usize))
    }

    /// The domain voxel of block index `k`.
    fn ijk(&self, k: usize) -> [usize; 3] {
        let (i, j, l) = (
            k % self.n[0],
            (k / self.n[0]) % self.n[1],
            k / (self.n[0] * self.n[1]),
        );
        [self.lo[0] + i, self.lo[1] + j, self.lo[2] + l]
    }
}

/// Per voxel of a source's block: particles still to add, and samples
/// inside the shape still to come (for an even choice among them).
struct TopUp {
    missing: Vec<u32>,
    left: Vec<u32>,
}

/// Keeps each source that runs in this step of `h` seconds full and
/// moving: tops up its voxels (outside `bodies`) and gives the liquid in
/// it its velocity. Returns how many particles it added.
pub(crate) fn keep_full(
    desc: &FlipDesc,
    d: &Dims,
    seed: u64,
    (time, h): (&StepTime, f32),
    bodies: &[PlacedCollider],
    out: &mut FlipFrame,
) -> usize {
    let had = out.len();
    for (n, source) in desc.sources.iter().enumerate() {
        if !source.runs_into(time.frame) {
            continue;
        }
        let Some((inner, lo, hi)) = inside_of(&source.shape, source.frame, d) else {
            continue;
        };
        // Back against the velocity: what moves into the shape this step.
        let by = source.velocity.map(|v| v * h);
        let reach = (0..3).map(|a| by[a] * by[a]).sum::<f32>().sqrt() / d.dx;
        let samples = (reach / SWEEP_SPACING).ceil().max(1.0) as u32;
        let lo = [0, 1, 2].map(|a| lo[a].min(lo[a] - by[a]));
        let hi = [0, 1, 2].map(|a| hi[a].max(hi[a] - by[a]));
        let inside = Inside::Swept {
            inner: Box::new(inner),
            by,
            samples,
        };
        let Some(block) = Block::around(d, lo, hi) else {
            continue;
        };
        let top_up = RefCell::new(measure(desc, d, &block, &inside, source.velocity, out));
        let keys = [
            seed ^ SOURCE_KEY ^ n as u64,
            (time.frame as i64 as u64).rotate_left(32) ^ u64::from(time.t1.to_bits()),
        ];
        let skip = |p: [f32; 3]| {
            let Some(k) = block.index(d, p) else {
                return true;
            };
            if bodies.iter().any(|b| b.contains(p)) {
                return true;
            }
            let mut t = top_up.borrow_mut();
            let (missing, left) = (t.missing[k], t.left[k].max(1));
            t.left[k] = t.left[k].saturating_sub(1);
            // Each of the samples to come is as likely to be taken.
            let pick = unit(&[
                keys[0],
                keys[1],
                p[0].to_bits().into(),
                p[1].to_bits().into(),
                p[2].to_bits().into(),
            ]);
            if missing > 0 && pick * (left as f32) < missing as f32 {
                t.missing[k] -= 1;
                false
            } else {
                true
            }
        };
        let shapes: [FillShape; 1] = [(inside, lo, hi, source.velocity)];
        seed_shapes(desc, d, keys, &shapes, &skip, out);
    }
    out.len() - had
}

/// Gives the liquid inside the swept shape the source's `velocity`, and
/// counts what each voxel of `block` is missing.
fn measure(
    desc: &FlipDesc,
    d: &Dims,
    block: &Block,
    inside: &Inside,
    velocity: [f32; 3],
    out: &mut FlipFrame,
) -> TopUp {
    let mut have = vec![0u32; block.len()];
    for i in 0..out.len() {
        let p = out.positions[i];
        let Some(k) = block.index(d, p) else {
            continue;
        };
        if inside.contains(p) {
            have[k] += 1;
            out.velocities[i] = velocity;
            if let Some(a) = out.affine.get_mut(i) {
                *a = [0.0; 9];
            }
        }
    }
    let mut full = vec![false; block.len()];
    for cell in &mut out.interior {
        let ijk = d.ijk(cell.cell as usize);
        let Some(k) = block.index_ijk(ijk) else {
            continue;
        };
        full[k] = true;
        if inside.contains(d.cell_centre(ijk[0], ijk[1], ijk[2])) {
            cell.velocity = velocity;
        }
    }
    let ppc = desc.particles_per_cell as usize;
    let side = (ppc as f32).cbrt().round() as usize;
    let (side, scale) = if side * side * side == ppc {
        (side, 1.0)
    } else {
        (
            SHARE_SIDE,
            ppc as f32 / (SHARE_SIDE * SHARE_SIDE * SHARE_SIDE) as f32,
        )
    };
    let mut top_up = TopUp {
        missing: vec![0; block.len()],
        left: vec![0; block.len()],
    };
    for k in 0..block.len() {
        if full[k] {
            continue;
        }
        let ijk = block.ijk(k);
        let mut points = 0usize;
        for s in 0..side * side * side {
            let sub = [s % side, (s / side) % side, s / (side * side)];
            let p = [0, 1, 2].map(|a| {
                d.origin[a] + (ijk[a] as f32 + (sub[a] as f32 + 0.5) / side as f32) * d.dx
            });
            points += usize::from(inside.contains(p));
        }
        let share = (points as f32 * scale).round() as u32;
        top_up.left[k] = share;
        top_up.missing[k] = share.saturating_sub(have[k]);
    }
    top_up
}

/// After the projection: holds the faces of the voxels inside each moving
/// source that runs into `frame` at its velocity, so it pours its own
/// speed through its cross-section whatever pulls on the stream below it
/// (in a grid too coarse for a falling stream to thin, gravity would
/// otherwise drag the whole column, and the source with it, faster). A
/// still source holds nothing: liquid flows out of it, and into it, as it
/// would anywhere, and it only tops its shape up.
pub(crate) fn hold_sources(desc: &FlipDesc, d: &Dims, frame: i32, vel: &mut Faces) {
    let moving = |s: &&crate::flip::FlipSource| s.runs_into(frame) && s.velocity != [0.0; 3];
    for source in desc.sources.iter().filter(moving) {
        let Some((inner, lo, hi)) = inside_of(&source.shape, source.frame, d) else {
            continue;
        };
        let Some(block) = Block::around(d, lo, hi) else {
            continue;
        };
        for k in 0..block.len() {
            let ijk = block.ijk(k);
            if !inner.contains(d.cell_centre(ijk[0], ijk[1], ijk[2])) {
                continue;
            }
            for (axis, field) in vel.iter_mut().enumerate() {
                let mut upper = ijk;
                upper[axis] += 1;
                for at in [ijk, upper] {
                    field[face_index(d, axis, at)] = source.velocity[axis];
                }
            }
        }
    }
}

/// A face's index in its axis's face grid, from the voxel above it.
fn face_index(d: &Dims, axis: usize, ijk: [usize; 3]) -> usize {
    let s = d.face_size(axis);
    ijk[0] + s[0] * (ijk[1] + s[1] * ijk[2])
}
