//! Particle Surface blobs (physics stage 11, step 0 of
//! physics_surface_mesh.rs): where each particle's blob sits and what
//! shape it has before the field is built.
//!
//! After Yu and Turk, "Reconstructing Surfaces of Particle-Based Fluids
//! Using Anisotropic Kernels" (2013), written for Operandi:
//!
//! - **Point Smoothing** (0 to 1) moves each particle's blob that share of
//!   the way to the weighted mean of the particles within its reach
//!   (weight 1 − (d/R)³). The grain of single particles fades; a lone
//!   drop has no neighbours and stays where it is.
//! - **Stretched** blobs take the shape of how their neighbours spread
//!   (their weighted covariance): long along a sheet or a thread, thin
//!   across it, at most Stretch times longer than wide, with the volume of
//!   the round blob, so thin sheets stay thin and smooth instead of
//!   breaking into beads. A particle with fewer than [`MIN_NEIGHBOURS`]
//!   neighbours keeps a round blob.
use glam::{DMat3, DVec3};
use rayon::prelude::*;

use crate::fxhash::FxHashMap;

/// Fewest neighbours whose spread shapes a blob; fewer can't tell a sheet
/// from a line and stay round.
pub const MIN_NEIGHBOURS: usize = 6;
/// Jacobi sweeps for a blob's 3×3 spread; three converge to doubles.
const JACOBI_SWEEPS: usize = 8;

/// The blobs, by particle index (entries of particles not kept are unused).
pub(crate) struct Blobs {
    /// Each blob's centre.
    pub centres: Vec<DVec3>,
    /// Stretched: the matrix taking an offset from a blob's centre to its
    /// unit ball (`|G·d| < 1` inside its reach). `None`: round blobs of
    /// radius × reach.
    pub shapes: Option<Vec<DMat3>>,
    /// Half the size of the box around each blob, per world axis.
    pub extents: Vec<DVec3>,
}

impl Blobs {
    /// The farthest any blob reaches from its centre along an axis.
    pub fn max_extent(&self, keep: &[usize]) -> f64 {
        (keep.iter())
            .map(|&i| self.extents[i].max_element())
            .fold(0.0, f64::max)
    }
}

/// How the blobs are made.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BlobSettings {
    /// Reach, × each particle's radius.
    pub reach: f64,
    /// 0 to 1: how far a blob moves to its neighbours' mean.
    pub point_smoothing: f64,
    /// Longest over shortest axis allowed; `None` keeps blobs round.
    pub stretch: Option<f64>,
}

/// The blobs of the kept particles.
pub(crate) fn blobs(points: &[DVec3], radii: &[f64], keep: &[usize], s: BlobSettings) -> Blobs {
    let round = |i: usize| DVec3::splat(radii[i] * s.reach);
    if s.point_smoothing <= 0.0 && s.stretch.is_none() {
        return Blobs {
            centres: points.to_vec(),
            shapes: None,
            extents: (0..points.len()).map(round).collect(),
        };
    }
    let grid = NeighbourGrid::new(points, radii, keep, s.reach);
    let made: Vec<(usize, Blob)> = keep
        .par_iter()
        .map(|&i| (i, blob(points, radii, &grid, i, s)))
        .collect();
    let mut centres = points.to_vec();
    let mut extents: Vec<DVec3> = (0..points.len()).map(round).collect();
    let mut shapes = s.stretch.map(|_| vec![DMat3::IDENTITY; points.len()]);
    for (i, b) in made {
        centres[i] = b.centre;
        extents[i] = b.extent;
        if let Some(list) = &mut shapes {
            list[i] = b.shape;
        }
    }
    Blobs {
        centres,
        shapes,
        extents,
    }
}

struct Blob {
    centre: DVec3,
    shape: DMat3,
    extent: DVec3,
}

/// Particle `i`'s blob from the particles within its reach.
fn blob(points: &[DVec3], radii: &[f64], grid: &NeighbourGrid, i: usize, s: BlobSettings) -> Blob {
    let reach = radii[i] * s.reach;
    let spread = Spread::around(points, grid, i, reach);
    let centre = points[i] + spread.mean * s.point_smoothing;
    let round = Blob {
        centre,
        shape: DMat3::IDENTITY / reach,
        extent: DVec3::splat(reach),
    };
    let Some(stretch) = s.stretch else {
        return round;
    };
    if spread.count < MIN_NEIGHBOURS {
        return round;
    }
    let (values, axes) = eigen(spread.covariance);
    let largest = values[0];
    if !(largest > 0.0 && largest.is_finite()) {
        return round;
    }
    let held = values.map(|v| v.max(largest / stretch));
    let scale = reach / (held[0] * held[1] * held[2]).cbrt();
    let lengths = DVec3::from(held) * scale;
    let shape = axes * DMat3::from_diagonal(lengths.recip()) * axes.transpose();
    let stretched = axes * DMat3::from_diagonal(lengths);
    let extent = DVec3::new(
        stretched.row(0).length(),
        stretched.row(1).length(),
        stretched.row(2).length(),
    );
    Blob {
        centre,
        shape,
        extent,
    }
}

/// The weighted spread of a particle's neighbours around it.
struct Spread {
    /// Neighbours within reach, not counting the particle itself.
    count: usize,
    /// Weighted mean offset from the particle.
    mean: DVec3,
    /// Weighted covariance of the offsets.
    covariance: DMat3,
}

impl Spread {
    fn around(points: &[DVec3], grid: &NeighbourGrid, i: usize, reach: f64) -> Spread {
        let at = points[i];
        let (mut sw, mut sd, mut sdd) = (1.0, DVec3::ZERO, DMat3::ZERO);
        let mut count = 0;
        grid.each_near(at, |j| {
            if j == i {
                return;
            }
            let d = points[j] - at;
            let r = d.length() / reach;
            if r >= 1.0 {
                return;
            }
            let w = 1.0 - r * r * r;
            count += 1;
            sw += w;
            sd += d * w;
            sdd += outer(d, d) * w;
        });
        let mean = sd / sw;
        Spread {
            count,
            mean,
            covariance: sdd / sw - outer(mean, mean),
        }
    }
}

fn outer(a: DVec3, b: DVec3) -> DMat3 {
    DMat3::from_cols(a * b.x, a * b.y, a * b.z)
}

/// A symmetric 3×3 matrix's eigenvalues, largest first, and their unit
/// eigenvectors as the columns of the matrix (cyclic Jacobi rotations).
pub(crate) fn eigen(m: DMat3) -> ([f64; 3], DMat3) {
    let mut a = m.to_cols_array_2d();
    let mut v = DMat3::IDENTITY.to_cols_array_2d();
    for _ in 0..JACOBI_SWEEPS {
        let off = a[0][1].powi(2) + a[0][2].powi(2) + a[1][2].powi(2);
        if off
            <= f64::EPSILON * f64::EPSILON * (a[0][0].powi(2) + a[1][1].powi(2) + a[2][2].powi(2))
        {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            rotate(&mut a, &mut v, p, q);
        }
    }
    let mut order = [0usize, 1, 2];
    order.sort_by(|&x, &y| a[y][y].total_cmp(&a[x][x]));
    let values = order.map(|k| a[k][k]);
    let cols = order.map(|k| DVec3::from(v[k]));
    (values, DMat3::from_cols(cols[0], cols[1], cols[2]))
}

/// One Jacobi rotation zeroing `a[p][q]` (column-major, symmetric), with
/// the eigenvectors in `v`'s columns.
fn rotate(a: &mut [[f64; 3]; 3], v: &mut [[f64; 3]; 3], p: usize, q: usize) {
    let apq = a[q][p];
    if apq == 0.0 {
        return;
    }
    let theta = (a[q][q] - a[p][p]) / (2.0 * apq);
    let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
    let t = if theta == 0.0 { 1.0 } else { t };
    let c = 1.0 / (t * t + 1.0).sqrt();
    let s = t * c;
    turn_rows(a, p, q, c, s);
    for row in a.iter_mut() {
        let (at_p, at_q) = (row[p], row[q]);
        row[p] = c * at_p - s * at_q;
        row[q] = s * at_p + c * at_q;
    }
    turn_rows(v, p, q, c, s);
}

/// Rows `p` and `q` of `m` turned by the rotation with cosine `c` and sine `s`.
fn turn_rows(m: &mut [[f64; 3]; 3], p: usize, q: usize, c: f64, s: f64) {
    let (rp, rq) = (m[p], m[q]);
    m[p] = std::array::from_fn(|k| c * rp[k] - s * rq[k]);
    m[q] = std::array::from_fn(|k| s * rp[k] + c * rq[k]);
}

/// The kept particles binned by cells as big as the farthest reach, so a
/// particle's neighbours are in the 27 cells around its own.
struct NeighbourGrid {
    cell: f64,
    cells: FxHashMap<[i64; 3], Vec<u32>>,
}

impl NeighbourGrid {
    fn new(points: &[DVec3], radii: &[f64], keep: &[usize], reach: f64) -> NeighbourGrid {
        let cell = keep.iter().map(|&i| radii[i]).fold(0.0, f64::max) * reach;
        let mut cells: FxHashMap<[i64; 3], Vec<u32>> = FxHashMap::default();
        for &i in keep {
            cells
                .entry(Self::key(points[i], cell))
                .or_default()
                .push(i as u32);
        }
        NeighbourGrid { cell, cells }
    }

    fn key(p: DVec3, cell: f64) -> [i64; 3] {
        let q = p / cell;
        [q.x.floor() as i64, q.y.floor() as i64, q.z.floor() as i64]
    }

    /// Calls `f` with every kept particle in the cells around `at`.
    fn each_near(&self, at: DVec3, mut f: impl FnMut(usize)) {
        let k = Self::key(at, self.cell);
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if let Some(list) = self.cells.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) {
                        list.iter().for_each(|&j| f(j as usize));
                    }
                }
            }
        }
    }
}
