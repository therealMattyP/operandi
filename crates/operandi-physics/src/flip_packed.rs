//! The liquid's pressure system packed down to its unknowns.
//!
//! The conjugate gradient solve (`flip_pressure.rs`) runs hundreds of
//! iterations a step. Over the whole box, each one walks every voxel even
//! where there is only air, so a splash in a big box costs what the box
//! costs. Packed, the solver's vectors hold one entry per liquid voxel and
//! each link names the neighbour's entry, so an iteration costs what the
//! liquid costs.
//!
//! Packing changes no number: the unknowns keep voxel order, the
//! preconditioner keeps its slabs of Z layers, and every sum keeps its
//! blocks of voxels (a block of air adds nothing either way), so the
//! pressure comes out bit for bit as the box-wide solve gave it.

use rayon::prelude::*;

use crate::flip_pressure::Floater;

/// MIC(0)'s tuning and safety, as for the smoke.
const MIC_TUNING: f64 = 0.97;
const MIC_SAFETY: f64 = 0.25;
/// Unknowns per parallel task in the matrix product.
const APPLY_BLOCK: usize = 1024;

/// A link to another unknown: its weight and that unknown's index; a zero
/// weight is no link.
pub(crate) type Link = (f64, u32);

/// No link.
pub(crate) const NO_LINK: Link = (0.0, 0);

/// A floater's rows with the voxel replaced by the unknown.
pub(crate) type Rows = Vec<(u32, [f64; 6])>;

/// The pressure system over its unknowns only.
pub(crate) struct Packed<'a> {
    pub diag: Vec<f64>,
    /// Per unknown and axis, the link to the unknown before it.
    pub before: Vec<[Link; 3]>,
    /// Per unknown and axis, the link to the unknown after it.
    pub after: Vec<[Link; 3]>,
    /// Where each slab of the preconditioner starts, then the end.
    pub slabs: Vec<usize>,
    /// Where each block of a sum starts, then the end.
    pub blocks: Vec<usize>,
    /// Each floater with its rows.
    pub floaters: Vec<(&'a Floater, Rows)>,
    pub voxel_mass: f64,
}

/// Where each run of `size` voxels starts among the unknowns (`cells`, in
/// voxel order) for a box of `voxels`, then the end.
pub(crate) fn starts(cells: &[u32], voxels: usize, size: usize) -> Vec<usize> {
    let runs = voxels.div_ceil(size.max(1));
    (0..=runs)
        .map(|k| cells.partition_point(|&c| (c as usize) < k * size))
        .collect()
}

/// `v` cut where `at` says (starts, then the end).
fn cut<'v>(mut v: &'v mut [f64], at: &[usize]) -> Vec<&'v mut [f64]> {
    let mut parts = Vec::with_capacity(at.len().saturating_sub(1));
    for w in at.windows(2) {
        let (part, rest) = v.split_at_mut(w[1] - w[0]);
        parts.push(part);
        v = rest;
    }
    parts
}

impl Packed<'_> {
    pub fn len(&self) -> usize {
        self.diag.len()
    }

    /// The pressure's pull on a floater over its rows.
    fn pull(rows: &[(u32, [f64; 6])], p: &[f64]) -> [f64; 6] {
        let mut sum = [0.0f64; 6];
        for (k, row) in rows {
            for (s, r) in sum.iter_mut().zip(row) {
                *s += r * p[*k as usize];
            }
        }
        sum
    }

    /// `out = A s`.
    fn apply(&self, s: &[f64], out: &mut [f64]) {
        out.par_iter_mut()
            .enumerate()
            .with_min_len(APPLY_BLOCK)
            .for_each(|(k, o)| {
                let mut sum = self.diag[k] * s[k];
                for a in 0..3 {
                    let (w, m) = self.before[k][a];
                    if w != 0.0 {
                        sum -= w * s[m as usize];
                    }
                    let (w, m) = self.after[k][a];
                    if w != 0.0 {
                        sum -= w * s[m as usize];
                    }
                }
                *o = sum;
            });
        // A floater gives way to the pressure on it, which lets liquid
        // out of (or into) every voxel it covers a face of. One thread, in
        // voxel order: the same bits anywhere.
        for (f, rows) in &self.floaters {
            let gives = f.gives(Self::pull(rows, s));
            for (k, row) in rows {
                let flow: f64 = row.iter().zip(&gives).map(|(r, g)| r * g).sum();
                out[*k as usize] += self.voxel_mass * flow;
            }
        }
    }

    /// The link after unknown `m` along `b`, if it stays before `end`.
    fn after_within(&self, m: usize, b: usize, end: usize) -> f64 {
        let (w, n) = self.after[m][b];
        if w != 0.0 && (n as usize) < end {
            w
        } else {
            0.0
        }
    }

    /// MIC(0)'s inverse square roots of the factor's diagonal, per slab;
    /// links that leave a slab are dropped (block Jacobi over slabs, still
    /// symmetric and positive).
    fn preconditioner(&self) -> Vec<f64> {
        let mut precon = vec![0.0f64; self.len()];
        cut(&mut precon, &self.slabs)
            .into_par_iter()
            .enumerate()
            .for_each(|(n, part)| {
                let (start, end) = (self.slabs[n], self.slabs[n + 1]);
                for k in start..end {
                    let mut e = self.diag[k];
                    for a in 0..3 {
                        let (w, m) = self.before[k][a];
                        let m = m as usize;
                        if w == 0.0 || m < start {
                            continue;
                        }
                        let pm = part[m - start];
                        let others: f64 = (0..3)
                            .filter(|&b| b != a)
                            .map(|b| self.after_within(m, b, end))
                            .sum();
                        e -= (w * pm).powi(2) + MIC_TUNING * w * others * pm * pm;
                    }
                    if e < MIC_SAFETY * self.diag[k] {
                        e = self.diag[k];
                    }
                    part[k - start] = 1.0 / e.sqrt();
                }
            });
        precon
    }

    /// `z = M⁻¹ r` by the two triangular sweeps, per slab.
    fn precondition(&self, precon: &[f64], r: &[f64], q: &mut [f64], z: &mut [f64]) {
        cut(q, &self.slabs)
            .into_par_iter()
            .zip(cut(z, &self.slabs))
            .enumerate()
            .for_each(|(n, (q, z))| {
                let (start, end) = (self.slabs[n], self.slabs[n + 1]);
                for k in start..end {
                    let mut t = r[k];
                    for a in 0..3 {
                        let (w, m) = self.before[k][a];
                        let m = m as usize;
                        if w != 0.0 && m >= start {
                            t += w * precon[m] * q[m - start];
                        }
                    }
                    q[k - start] = t * precon[k];
                }
                for k in (start..end).rev() {
                    let mut t = q[k - start];
                    for a in 0..3 {
                        let (w, m) = self.after[k][a];
                        let m = m as usize;
                        if w != 0.0 && m < end {
                            t += w * precon[k] * z[m - start];
                        }
                    }
                    z[k - start] = t * precon[k];
                }
            });
    }

    /// `a · b`, summed per block, then the blocks in order.
    fn dot(&self, a: &[f64], b: &[f64]) -> f64 {
        let sums: Vec<f64> = self
            .blocks
            .par_windows(2)
            .map(|w| (w[0]..w[1]).map(|k| a[k] * b[k]).sum())
            .collect();
        sums.iter().sum()
    }

    fn max_abs(&self, a: &[f64]) -> f64 {
        self.blocks
            .par_windows(2)
            .map(|w| a[w[0]..w[1]].iter().fold(0.0, |m: f64, v| m.max(v.abs())))
            .reduce(|| 0.0, f64::max)
    }

    /// Solves `A p = b` by preconditioned conjugate gradients from `p` =
    /// 0; returns the iterations taken.
    pub fn solve(&self, b: &[f64], p: &mut [f64], iterations: u32, tolerance: f64) -> u32 {
        let n = b.len();
        let start = self.max_abs(b);
        if start == 0.0 {
            return 0;
        }
        let precon = self.preconditioner();
        let mut r = b.to_vec();
        let mut q = vec![0.0; n];
        let mut z = vec![0.0; n];
        self.precondition(&precon, &r, &mut q, &mut z);
        let mut s = z.clone();
        let mut sigma = self.dot(&z, &r);
        for iteration in 1..=iterations {
            self.apply(&s, &mut z);
            let curvature = self.dot(&z, &s);
            if curvature <= 0.0 {
                return iteration;
            }
            let alpha = sigma / curvature;
            p.par_iter_mut()
                .zip(r.par_iter_mut())
                .zip(s.par_iter().zip(z.par_iter()))
                .for_each(|((p, r), (s, z))| {
                    *p += alpha * s;
                    *r -= alpha * z;
                });
            if self.max_abs(&r) <= tolerance * start {
                return iteration;
            }
            self.precondition(&precon, &r, &mut q, &mut z);
            let next = self.dot(&z, &r);
            let beta = next / sigma;
            sigma = next;
            s.par_iter_mut()
                .zip(z.par_iter())
                .for_each(|(s, z)| *s = z + beta * *s);
        }
        iterations
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_start_where_their_first_unknown_is() {
        // Unknowns at voxels 1, 2, 9 and 10 of a 12-voxel box in runs of 4.
        let cells = [1, 2, 9, 10];
        assert_eq!(starts(&cells, 12, 4), vec![0, 2, 2, 4]);
        // A box that doesn't fill its last run still ends with the end.
        assert_eq!(starts(&cells, 11, 4), vec![0, 2, 2, 4]);
        assert_eq!(starts(&[], 8, 4), vec![0, 0, 0]);
    }

    #[test]
    fn cut_parts_follow_the_starts() {
        let mut v = [1.0, 2.0, 3.0, 4.0];
        let parts = cut(&mut v, &[0, 1, 1, 4]);
        let lens: Vec<usize> = parts.iter().map(|p| p.len()).collect();
        assert_eq!(lens, vec![1, 0, 3]);
    }
}
