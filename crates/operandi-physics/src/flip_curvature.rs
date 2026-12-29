//! The FLIP liquid's surface curvature, for surface tension: the
//! divergence of the level set's unit normal (the sum of the two
//! principal curvatures), at each voxel centre near the surface.
//!
//! A liquid sheet a voxel or two thick (a splash crown, a jet fanning
//! out) has its two faces closer than the differences reach. Taken
//! straight, the normals of the two faces meet head on in the sheet's
//! middle and read as a bend as tight as the grid can show, so a flat
//! sheet would carry the surface pressure of a thread one voxel across:
//! that pressure presses liquid out of every sheet into the thicker
//! liquid it grows from, and matches the pressure at the sheet's edge, so
//! the edge never pulls back into a rim the way a real one does
//! (Taylor and Culick).
//!
//! So the differences here stay on one side of the liquid:
//!
//! * a voxel whose level set has (almost) no slope, a sheet's or a gap's
//!   middle where the two faces' distances cancel, has no normal;
//! * a voxel's divergence uses only neighbours whose normal points the
//!   same way as its own (one-sided where only one does);
//! * a voxel without a normal takes the mean curvature of its neighbours
//!   that have one: the faces on either side of a flat sheet, which are
//!   flat.

use crate::flip_level::FAR;
use crate::smoke_advect::{Dims, par_map};

/// Curvature is clamped to this many times the voxel's inverse: a sharper
/// bend than the grid can show is noise.
const MAX_CURVATURE: f32 = 1.0;
/// A slope of the level set below this (a distance has slope 1) is a
/// sheet's or a gap's middle: no normal there.
const MIN_SLOPE: f32 = 0.3;

fn ijk_of(d: &Dims, c: usize) -> [usize; 3] {
    [c % d.n[0], (c / d.n[0]) % d.n[1], c / (d.n[0] * d.n[1])]
}

/// The voxels before and after `c` along axis `a`, where there are any.
fn along(d: &Dims, c: usize, a: usize) -> [Option<usize>; 2] {
    let ijk = ijk_of(d, c);
    let stride = [1, d.n[0], d.n[0] * d.n[1]][a];
    [
        (ijk[a] > 0).then(|| c - stride),
        (ijk[a] + 1 < d.n[a]).then(|| c + stride),
    ]
}

/// The level set's unit normal at each voxel, `None` where it has
/// (almost) no slope.
fn normals(d: &Dims, phi: &[f32]) -> Vec<Option<[f32; 3]>> {
    par_map(d.cells(), |c| {
        let mut g = [0f32; 3];
        for (a, slope) in g.iter_mut().enumerate() {
            let [lo, hi] = along(d, c, a);
            let (lo, hi) = (lo.unwrap_or(c), hi.unwrap_or(c));
            let span = usize::from(lo != c) + usize::from(hi != c);
            if span > 0 {
                *slope = (phi[hi] - phi[lo]) / (span as f32 * d.dx);
            }
        }
        let len = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
        (len >= MIN_SLOPE).then(|| g.map(|v| v / len))
    })
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The divergence of the normal at `c`, from the neighbours on the same
/// side of the liquid as `c`.
fn own_divergence(d: &Dims, normal: &[Option<[f32; 3]>], c: usize, n: [f32; 3]) -> f32 {
    let same = |m: Option<usize>| {
        m.and_then(|m| normal[m])
            .filter(|&other| dot(other, n) > 0.0)
    };
    (0..3)
        .map(|a| {
            let [lo, hi] = along(d, c, a).map(same);
            match (lo, hi) {
                (Some(lo), Some(hi)) => (hi[a] - lo[a]) / (2.0 * d.dx),
                (Some(lo), None) => (n[a] - lo[a]) / d.dx,
                (None, Some(hi)) => (hi[a] - n[a]) / d.dx,
                (None, None) => 0.0,
            }
        })
        .sum()
}

/// The surface's mean curvature (the sum of the two principal ones, 1/m,
/// positive where the liquid bulges out) at each voxel centre, from the
/// level set; zero where the level set is cut off.
pub(crate) fn curvature(d: &Dims, phi: &[f32]) -> Vec<f32> {
    let far = FAR * d.dx;
    let normal = normals(d, phi);
    let limit = MAX_CURVATURE / d.dx;
    let near = |c: usize| phi[c].abs() < far;
    let own: Vec<Option<f32>> = par_map(d.cells(), |c| {
        let n = normal[c].filter(|_| near(c))?;
        Some(own_divergence(d, &normal, c, n).clamp(-limit, limit))
    });
    par_map(d.cells(), |c| {
        if let Some(k) = own[c] {
            return k;
        }
        if !near(c) {
            return 0.0;
        }
        let (sum, count) = (0..3)
            .flat_map(|a| along(d, c, a))
            .flatten()
            .filter_map(|m| own[m])
            .fold((0.0, 0u32), |(s, n), k| (s + k, n + 1));
        if count > 0 { sum / count as f32 } else { 0.0 }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flip_level::liquid_level;

    /// Particles 2×2×2 per voxel, slightly jittered, in every voxel
    /// whose centre `inside` takes.
    fn seeded(d: &Dims, inside: impl Fn([f32; 3]) -> bool) -> (Vec<[f32; 3]>, Vec<bool>) {
        let mut positions = Vec::new();
        let mut occupied = vec![false; d.cells()];
        for (c, full) in occupied.iter_mut().enumerate() {
            let [i, j, k] = ijk_of(d, c);
            for s in 0..8usize {
                let o = [s & 1, (s >> 1) & 1, (s >> 2) & 1].map(|b| 0.25 + 0.5 * b as f32);
                let wobble = ((c * 8 + s) as f32 * 0.618_034).fract() * 0.1 - 0.05;
                let p = [
                    d.origin[0] + (i as f32 + o[0] + wobble) * d.dx,
                    d.origin[1] + (j as f32 + o[1] - wobble) * d.dx,
                    d.origin[2] + (k as f32 + o[2] + wobble) * d.dx,
                ];
                if inside(p) {
                    positions.push(p);
                    *full = true;
                }
            }
        }
        (positions, occupied)
    }

    fn level(d: &Dims, inside: impl Fn([f32; 3]) -> bool) -> (Vec<f32>, Vec<bool>) {
        let (positions, occupied) = seeded(d, inside);
        let l = liquid_level(d, &positions, None, &occupied, [false; 6]);
        (l.phi, l.liquid)
    }

    /// Curvature at the voxels where the surface is: liquid voxels with
    /// an air neighbour, and those air neighbours.
    fn at_surface(d: &Dims, liquid: &[bool], k: &[f32]) -> Vec<(usize, f32)> {
        (0..d.cells())
            .filter(|&c| {
                (0..3)
                    .flat_map(|a| along(d, c, a))
                    .flatten()
                    .any(|m| liquid[m] != liquid[c])
            })
            .map(|c| (c, k[c]))
            .collect()
    }

    fn dims(n: usize) -> Dims {
        Dims {
            n: [n; 3],
            dx: 1.0,
            origin: [0.0; 3],
        }
    }

    #[test]
    fn a_ball_bends_by_two_over_its_radius() {
        let d = dims(24);
        let radius = 6.3;
        let (phi, liquid) = level(&d, |p| {
            p.iter().map(|v| (v - 12.0).powi(2)).sum::<f32>() < radius * radius
        });
        let k = curvature(&d, &phi);
        let at = at_surface(&d, &liquid, &k);
        let mean = at.iter().map(|&(_, k)| k).sum::<f32>() / at.len() as f32;
        let want = 2.0 / radius;
        assert!((mean - want).abs() < 0.35 * want, "{mean} against {want}");
        let bulging = at.iter().filter(|&&(_, k)| k > 0.0).count();
        assert!(
            bulging * 10 > at.len() * 9,
            "bulges nearly everywhere: {bulging} of {}",
            at.len()
        );
    }

    #[test]
    fn a_flat_sheet_a_voxel_thick_has_no_curvature() {
        // A sheet across the whole grid, one voxel thick, off the voxel
        // centres as a sheet usually is.
        let d = dims(16);
        let (phi, liquid) = level(&d, |p| (p[1] - 8.3).abs() < 0.5);
        let k = curvature(&d, &phi);
        // Away from the grid's sides, where the level set is cut short.
        let middle = |c: usize| {
            let [i, _, k] = ijk_of(&d, c);
            (3..13).contains(&i) && (3..13).contains(&k)
        };
        let worst = at_surface(&d, &liquid, &k)
            .into_iter()
            .filter(|&(c, _)| middle(c))
            .map(|(_, k)| k.abs())
            .fold(0.0, f32::max);
        assert!(worst < 0.05, "a flat sheet bends by {worst}");
    }

    #[test]
    fn a_sheet_s_edge_bends_and_its_middle_does_not() {
        // Half a sheet: x below 8 only. Its edge is a tight bend, its
        // middle none, so surface tension pulls the edge back.
        let d = dims(16);
        let (phi, _) = level(&d, |p| (p[1] - 8.3).abs() < 0.5 && p[0] < 8.0);
        let k = curvature(&d, &phi);
        let at = |i: usize| k[d.cell(i, 8, 8)];
        assert!(at(7) > 0.5, "the edge {}", at(7));
        assert!(at(3).abs() < 0.05, "the middle {}", at(3));
    }
}
