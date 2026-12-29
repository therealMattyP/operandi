//! The viscosity solve's operator over the liquid alone
//! (`flip_viscosity.rs`).
//!
//! The solve's unknowns are the faces in and beside the liquid, and its
//! stress samples are the liquid's voxel centres and edges: a thin rope of
//! honey in a tall window is a few thousand of each among a hundred
//! thousand faces. Each conjugate-gradient step only needs `m p + k L p`
//! on those faces, so this keeps them in short lists: the unknown faces,
//! the samples with their weights and the faces each reads, and for each
//! face the samples it gathers from, in the order the whole-grid operator
//! adds them, so both give the same numbers. A step then costs what the
//! liquid costs, not what its window does.

use super::{Layout, edge_size, face_index, flatten, others, unflatten};
use crate::smoke_advect::{Dims, par_map};

/// Marks a face that isn't an unknown, or a sample with no weight.
const NONE: u32 = u32::MAX;

/// One stress sample: its weight and the unknown faces it reads, as
/// `(upper − lower)` for a stretch and `(a0 − a1) + (b0 − b1)` for a shear;
/// a face that isn't an unknown reads as zero.
struct Sample {
    weight: f64,
    faces: [u32; 4],
    shear: bool,
}

/// The unknown faces and the liquid's samples, in short lists.
pub(super) struct Compact {
    /// Each unknown face's axis and index on the grid.
    pub faces: Vec<(usize, usize)>,
    /// Each unknown face's mass.
    mass: Vec<f64>,
    samples: Vec<Sample>,
    /// For unknown face `i`, `gather[starts[i]..starts[i + 1]]`: the
    /// samples it adds, each times 2 or 1 (stretch or shear) and a sign.
    starts: Vec<usize>,
    gather: Vec<(u32, f64)>,
}

impl Compact {
    pub fn new(d: &Dims, layout: &Layout) -> Self {
        let mut faces = Vec::new();
        let mut index: [Vec<u32>; 3] = [0, 1, 2].map(|a| vec![NONE; layout.unknown[a].len()]);
        for (a, (slots, unknown)) in index.iter_mut().zip(&layout.unknown).enumerate() {
            for (f, &u) in unknown.iter().enumerate() {
                if u {
                    slots[f] = faces.len() as u32;
                    faces.push((a, f));
                }
            }
        }
        let mass = faces.iter().map(|&(a, f)| layout.mass[a][f]).collect();
        let unknown = |axis: usize, ijk: [usize; 3]| index[axis][face_index(d, axis, ijk)];
        let mut samples = Vec::new();
        // Stretch samples, per axis and voxel centre with liquid.
        let mut centre_sample: [Vec<u32>; 3] = [0, 1, 2].map(|_| vec![NONE; d.cells()]);
        for (a, slots) in centre_sample.iter_mut().enumerate() {
            for (c, &w) in layout.centre.iter().enumerate() {
                if w == 0.0 {
                    continue;
                }
                let ijk = d.ijk(c);
                let mut upper = ijk;
                upper[a] += 1;
                slots[c] = samples.len() as u32;
                samples.push(Sample {
                    weight: w,
                    faces: [unknown(a, upper), unknown(a, ijk), NONE, NONE],
                    shear: false,
                });
            }
        }
        // Shear samples, per edge with liquid.
        let mut edge_sample: [Vec<u32>; 3] = [0, 1, 2].map(|c| vec![NONE; layout.edge[c].len()]);
        for (c, slots) in edge_sample.iter_mut().enumerate() {
            let (a, b) = others(c);
            let size = edge_size(d, c);
            for (e, &w) in layout.edge[c].iter().enumerate() {
                if w == 0.0 {
                    continue;
                }
                let ijk = unflatten(size, e);
                let read = |axis: usize, across: usize, side: usize| {
                    super::face_beside(d, axis, ijk, across, side)
                        .map_or(NONE, |f| unknown(f.axis, f.ijk))
                };
                slots[e] = samples.len() as u32;
                samples.push(Sample {
                    weight: w,
                    faces: [read(a, b, 0), read(a, b, 1), read(b, a, 0), read(b, a, 1)],
                    shear: true,
                });
            }
        }
        let (starts, gather) = gather_lists(d, &faces, &centre_sample, &edge_sample);
        Self {
            faces,
            mass,
            samples,
            starts,
            gather,
        }
    }

    /// `m p + k L p` on the unknown faces (`p` over them, in order).
    pub fn apply(&self, p: &[f64], k: f64) -> Vec<f64> {
        let value = |f: u32| if f == NONE { 0.0 } else { p[f as usize] };
        let sigma = par_map(self.samples.len(), |s| {
            let s = &self.samples[s];
            let [u0, u1, v0, v1] = s.faces;
            if s.shear {
                s.weight * ((value(u0) - value(u1)) + (value(v0) - value(v1)))
            } else {
                s.weight * (value(u0) - value(u1))
            }
        });
        par_map(self.faces.len(), |i| {
            let mut sum = 0.0;
            for &(s, factor) in &self.gather[self.starts[i]..self.starts[i + 1]] {
                sum += factor * sigma[s as usize];
            }
            self.mass[i] * p[i] + k * sum
        })
    }

    /// The unknown faces' values out of a whole-grid field.
    pub fn take(&self, full: &[Vec<f64>; 3]) -> Vec<f64> {
        self.faces.iter().map(|&(a, f)| full[a][f]).collect()
    }
}

/// For each unknown face, the samples it adds, in the whole-grid
/// operator's order: the stretch of the voxel below it (+2) and above it
/// (−2), then across each other axis the shear of the edge at its lower
/// corner (+1) and at its upper one (−1).
fn gather_lists(
    d: &Dims,
    faces: &[(usize, usize)],
    centre: &[Vec<u32>; 3],
    edge: &[Vec<u32>; 3],
) -> (Vec<usize>, Vec<(u32, f64)>) {
    let mut starts = Vec::with_capacity(faces.len() + 1);
    let mut gather = Vec::new();
    for &(a, f) in faces {
        starts.push(gather.len());
        let ijk = unflatten(d.face_size(a), f);
        let mut add = |sample: u32, factor: f64| {
            if sample != NONE {
                gather.push((sample, factor));
            }
        };
        if ijk[a] > 0 {
            let mut below = ijk;
            below[a] -= 1;
            add(centre[a][d.cell(below[0], below[1], below[2])], 2.0);
        }
        if ijk[a] < d.n[a] {
            add(centre[a][d.cell(ijk[0], ijk[1], ijk[2])], -2.0);
        }
        for b in [0, 1, 2] {
            if b == a {
                continue;
            }
            let c = 3 - a - b;
            let size = edge_size(d, c);
            let mut lower = ijk;
            add(edge[c][flatten(size, lower)], 1.0);
            lower[b] += 1;
            add(edge[c][flatten(size, lower)], -1.0);
        }
    }
    starts.push(gather.len());
    (starts, gather)
}
