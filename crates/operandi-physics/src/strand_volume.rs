//! Strands meeting each other through a grid (`StrandVolume`), after
//! Petrovic, Henne and Anderson 2005 ("Volumetric Methods for Simulation
//! and Rendering of Hair") and McAdams et al. 2009 ("Detail Preserving
//! Continuum Simulation of Straight Hair"): instead of a contact for
//! every pair of strands, the strand points' mass and momentum go onto a
//! grid each substep, and
//!
//! - **friction** draws every point's velocity a share of the way to the
//!   grid's velocity where it is, so strands rubbing on each other move
//!   together, as a mass of hair does;
//! - **repulsion** pushes points down the slope of the density where it
//!   is above the rest density (the strands' own density at rest), so
//!   hair keeps its volume instead of packing flat.
//!
//! The grid is trilinear over cells of `StrandVolume::cell`, kept sparse
//! in a hash map: each cell's sums are made in point order, and the map is
//! only looked up, or walked in key order, so the same input gives the same bits.
//! Our own code, written from the papers' ideas.

use std::collections::HashMap;

use rapier3d::math::Vector;

use crate::strands::StrandVolume;

/// A cell's mass and momentum.
#[derive(Clone, Copy, Default)]
struct Node {
    mass: f32,
    momentum: Vector,
}

/// No point is pushed further than this share of a cell a substep.
const MOST_PUSH: f32 = 0.5;
/// Less mass than this in a cell counts as none.
const TINY: f32 = 1.0e-12;

/// A cloth's strand volume as the cloth step uses it.
#[derive(Clone, Debug)]
pub(crate) struct Volume {
    cell: f32,
    /// Shares per substep.
    friction: f32,
    repulsion: f32,
    /// The points on lines, in order.
    points: Vec<u32>,
    /// Mass per cell at rest, as the average point sees it.
    rest_mass: f32,
}

type Grid = HashMap<[i32; 3], Node>;

impl Volume {
    /// The volume of the strand points `points` at their rest places
    /// `p` with their masses, over `substeps` substeps a frame.
    pub(crate) fn new(
        v: &StrandVolume,
        p: &[Vector],
        points: &[u32],
        mass: &[f32],
        substeps: f32,
    ) -> Volume {
        let per_substep = |share: f32| 1.0 - (1.0 - share.clamp(0.0, 1.0)).powf(1.0 / substeps);
        let mut volume = Volume {
            cell: v.cell,
            friction: per_substep(v.friction),
            repulsion: per_substep(v.repulsion),
            points: points.to_vec(),
            rest_mass: 0.0,
        };
        let zero = vec![Vector::ZERO; p.len()];
        let grid = volume.splat(mass, (p, &zero));
        // The mass the average point sits in: Σ m² / Σ m over the cells.
        // In key order: a hash map walks in another order each run, which
        // would change the sums' last digits.
        let mut cells: Vec<([i32; 3], f32)> = grid.iter().map(|(k, n)| (*k, n.mass)).collect();
        cells.sort_unstable_by_key(|(k, _)| *k);
        let (sq, sum) = cells.iter().fold((0.0f64, 0.0f64), |(sq, sum), (_, m)| {
            let m = *m as f64;
            (sq + m * m, sum + m)
        });
        volume.rest_mass = if sum > 0.0 { (sq / sum) as f32 } else { 0.0 };
        volume
    }

    /// One substep: friction, then repulsion, as moves of `x` (where the
    /// points are now; `prev` where they started the substep of `h`
    /// seconds). Points without inverse mass (pinned, held) move the
    /// grid but aren't moved.
    pub(crate) fn step(
        &self,
        (mass, inv_mass): (&[f32], &[f32]),
        (prev, x): (&[Vector], &mut [Vector]),
        h: f32,
    ) {
        if h <= 0.0 || self.points.is_empty() {
            return;
        }
        let v: Vec<Vector> = (0..x.len()).map(|i| (x[i] - prev[i]) / h).collect();
        let grid = self.splat(mass, (x, &v));
        let mut moves = Vec::with_capacity(self.points.len());
        for &i in &self.points {
            let i = i as usize;
            if inv_mass[i] <= 0.0 {
                moves.push(Vector::ZERO);
                continue;
            }
            let (m, momentum, slope) = self.sample(&grid, x[i]);
            let mut dx = Vector::ZERO;
            if m > TINY && self.friction > 0.0 {
                dx += (momentum / m - v[i]) * (self.friction * h);
            }
            if self.repulsion > 0.0 && self.rest_mass > TINY {
                // Down the slope of the density over the rest density,
                // where it is above it.
                let push = -slope * (self.repulsion * self.cell * self.cell / self.rest_mass);
                let most = MOST_PUSH * self.cell;
                dx += if push.length() > most {
                    push * (most / push.length())
                } else {
                    push
                };
            }
            moves.push(dx);
        }
        for (&i, dx) in self.points.iter().zip(moves) {
            x[i as usize] += dx;
        }
    }

    /// The points' mass and momentum (`m v`, with `v` per point) on the
    /// grid, each point spread over the eight nodes around it.
    fn splat(&self, mass: &[f32], (x, v): (&[Vector], &[Vector])) -> Grid {
        let mut grid: Grid = HashMap::with_capacity(self.points.len() * 2);
        for &i in &self.points {
            let i = i as usize;
            let m = mass.get(i).copied().unwrap_or(0.0);
            if m <= 0.0 {
                continue;
            }
            for (key, w, _) in self.stencil(x[i]) {
                let node = grid.entry(key).or_default();
                node.mass += m * w;
                node.momentum += v[i] * (m * w);
            }
        }
        grid
    }

    /// At `x`: the grid's mass and momentum, and the slope of the mass
    /// above the rest mass (zero below it).
    fn sample(&self, grid: &Grid, x: Vector) -> (f32, Vector, Vector) {
        let (mut m, mut momentum, mut slope) = (0.0, Vector::ZERO, Vector::ZERO);
        for (key, w, dw) in self.stencil(x) {
            let Some(node) = grid.get(&key) else {
                continue;
            };
            m += node.mass * w;
            momentum += node.momentum * w;
            slope += dw * (node.mass - self.rest_mass).max(0.0);
        }
        (m, momentum, slope)
    }

    /// The eight nodes around `x`: each one's key, trilinear weight and
    /// the weight's gradient (per metre).
    fn stencil(&self, x: Vector) -> [([i32; 3], f32, Vector); 8] {
        let g = x / self.cell;
        let base = g.floor();
        let f = g - base;
        let b = [base.x as i32, base.y as i32, base.z as i32];
        let mut out = [([0; 3], 0.0, Vector::ZERO); 8];
        for (k, slot) in out.iter_mut().enumerate() {
            let o = [(k & 1) as i32, ((k >> 1) & 1) as i32, ((k >> 2) & 1) as i32];
            let wx = if o[0] == 1 { f.x } else { 1.0 - f.x };
            let wy = if o[1] == 1 { f.y } else { 1.0 - f.y };
            let wz = if o[2] == 1 { f.z } else { 1.0 - f.z };
            let sx = if o[0] == 1 { 1.0 } else { -1.0 };
            let sy = if o[1] == 1 { 1.0 } else { -1.0 };
            let sz = if o[2] == 1 { 1.0 } else { -1.0 };
            let dw = Vector::new(sx * wy * wz, wx * sy * wz, wx * wy * sz) / self.cell;
            *slot = ([b[0] + o[0], b[1] + o[1], b[2] + o[2]], wx * wy * wz, dw);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4 × 4 × 4 block of points `gap` apart.
    fn block(gap: f32) -> Vec<Vector> {
        (0..64)
            .map(|k| Vector::new((k % 4) as f32, ((k / 4) % 4) as f32, (k / 16) as f32) * gap)
            .collect()
    }

    fn spread(x: &[Vector]) -> f32 {
        let c = x.iter().copied().sum::<Vector>() / x.len() as f32;
        x.iter().map(|p| (*p - c).length()).sum::<f32>() / x.len() as f32
    }

    #[test]
    fn packed_points_push_apart() {
        // At rest 1 cm apart; squeezed to half that, they spread again.
        let settings = StrandVolume {
            cell: 0.01,
            friction: 0.0,
            repulsion: 1.0,
        };
        let points: Vec<u32> = (0..64).collect();
        let mass = vec![1.0e-4; 64];
        let volume = Volume::new(&settings, &block(0.01), &points, &mass, 1.0);
        let mut x = block(0.005);
        let before = spread(&x);
        let prev = x.clone();
        volume.step((&mass, &[1.0; 64]), (&prev, &mut x), 0.01);
        let after = spread(&x);
        assert!(after > before * 1.1, "spread {before} → {after}");
    }

    #[test]
    fn points_at_rest_density_stay_put() {
        let settings = StrandVolume {
            cell: 0.01,
            friction: 0.0,
            repulsion: 1.0,
        };
        let points: Vec<u32> = (0..64).collect();
        let mass = vec![1.0e-4; 64];
        let volume = Volume::new(&settings, &block(0.01), &points, &mass, 1.0);
        let mut x = block(0.01);
        let prev = x.clone();
        volume.step((&mass, &[1.0; 64]), (&prev, &mut x), 0.01);
        let moved = (x.iter().zip(block(0.01)))
            .map(|(a, b)| (*a - b).length())
            .fold(0.0, f32::max);
        // Corner cells hold less than the average; inside points may move
        // a little where the block's density peaks.
        assert!(moved < 0.003, "moved {moved}");
    }

    #[test]
    fn friction_draws_neighbours_together() {
        // Two points in one cell moving opposite ways slow each other.
        let settings = StrandVolume {
            cell: 0.01,
            friction: 1.0,
            repulsion: 0.0,
        };
        let p = [Vector::splat(0.005), Vector::splat(0.0051)];
        let mass = [1.0e-4; 2];
        let volume = Volume::new(&settings, &p, &[0, 1], &mass, 1.0);
        let h = 0.01;
        let prev = p.to_vec();
        let mut x = vec![p[0] + Vector::X * 0.001, p[1] - Vector::X * 0.001];
        volume.step((&mass, &[1.0; 2]), (&prev, &mut x), h);
        let (va, vb) = ((x[0] - prev[0]) / h, (x[1] - prev[1]) / h);
        assert!((va - vb).length() < 0.01, "still {va:?} against {vb:?}");
    }
}
