//! Viscosity for the FLIP liquid (thick liquids: syrup, honey, paint).
//!
//! One implicit step on the whole viscous stress, after the body forces and
//! before the pressure projection: the face velocities `u` that minimise
//!
//! ```text
//!   Σ_faces m/2 (u − u0)²  +  h ν Σ_samples w D(u):D(u)
//! ```
//!
//! where `D = (∇u + ∇uᵀ)/2` is the rate of strain, sampled at the voxel
//! centres (its diagonal) and on the voxel edges (the shears), `m` is how
//! much liquid a face carries and `w` how much liquid a sample sits in
//! (Batty and Bridson 2008, "Accurate viscous free surfaces for buckling,
//! coiling, and rotating liquids", with whole voxels for the volumes). In
//! the liquid this is the usual `ν∇²u`; at the free surface the air takes
//! no stress, so a falling rope of syrup can buckle and coil, and a
//! spinning blob keeps spinning, which the simpler per-component diffusion
//! gets wrong. Being implicit, any viscosity is stable at any step length.
//!
//! Faces in a body or a closed wall keep the body's (or the wall's zero)
//! velocity. With `no_slip` the shear between them and the liquid counts,
//! so the liquid sticks; without it, samples touching a body are left out
//! and the liquid slides.
//!
//! The system is symmetric positive definite and solved matrix-free by
//! conjugate gradients with a diagonal preconditioner, in `f64`, over the
//! unknown faces and the liquid's samples alone (`flip_viscosity_compact.rs`),
//! so a thin rope in a tall window costs what the rope does. Every pass
//! gathers per face or per sample through `par_map`, and the dot products
//! add fixed-size chunks in order, so the result doesn't depend on the
//! thread count.

use crate::flip_grid::Faces;
use crate::smoke_advect::{Dims, par_map};
use crate::smoke_world::Solids;

#[path = "flip_viscosity_compact.rs"]
mod compact;
use compact::Compact;

/// The solve stops once its residual is this far below where it started.
const TOLERANCE: f64 = 1.0e-5;
/// Or after this many iterations.
const MAX_ITERATIONS: usize = 600;
/// The weight of a face no liquid touches that a liquid sample reads, as
/// a share of a liquid face's or of the viscous coupling `k`, whichever is
/// less: enough to keep the system definite, too little to hold the face
/// to the zero it starts from, so the air takes whatever velocity the
/// liquid's stress leaves it.
const AIR_MASS: f64 = 1.0e-4;
/// Dot products add this many terms per chunk, then the chunks in order.
const DOT_CHUNK: usize = 4096;

/// The voxels and walls a viscosity step works with.
pub(crate) struct ViscousGrid<'a> {
    pub d: &'a Dims,
    /// Voxels with liquid in them.
    pub liquid: &'a [bool],
    pub solids: &'a Solids,
    /// −X, +X, −Y, +Y, −Z, +Z.
    pub closed: [bool; 6],
    /// Liquid sticks to bodies and closed walls.
    pub no_slip: bool,
    /// Per voxel, its density and viscosity over the step's, where the
    /// liquid's particles differ (`flip_density.rs`); `None` is 1.
    pub scale: Option<&'a crate::flip_density::ViscousScale>,
}

/// How a solve went.
#[derive(Clone, Debug, Default)]
pub(crate) struct ViscousReport {
    pub iterations: usize,
    /// The residual's norm over where it started.
    pub residual: f64,
    /// The faces it solved for, across x, y and z (empty when it didn't
    /// run): the liquid's, and those in the air beside it, which now hold
    /// the velocity the liquid's stress gives them. Past a rigidly spinning
    /// blob that is the spin carried on, which the step's extrapolation
    /// would flatten into a constant.
    pub solved: [Vec<bool>; 3],
}

/// One face of the grid: its axis and place.
#[derive(Clone, Copy)]
struct Face {
    axis: usize,
    ijk: [usize; 3],
}

/// What the solve keeps per face, across x, y and z.
struct Layout {
    /// Fixed faces (bodies, closed walls) and their velocity.
    fixed: [Vec<Option<f64>>; 3],
    /// Faces the solve moves.
    unknown: [Vec<bool>; 3],
    /// How much liquid each face carries.
    mass: [Vec<f64>; 3],
    /// Liquid at each voxel centre (0 or 1).
    centre: Vec<f64>,
    /// Liquid on each edge, per axis the edge runs along.
    edge: [Vec<f64>; 3],
}

/// Moves `vel` through one step of `h` seconds of viscosity `nu` (m²/s,
/// the dynamic viscosity over the density).
pub(crate) fn apply_viscosity(g: &ViscousGrid, vel: &mut Faces, nu: f32, h: f32) -> ViscousReport {
    let d = g.d;
    let k = f64::from(h) * f64::from(nu) / f64::from(d.dx * d.dx);
    if k <= 0.0 || !g.liquid.iter().any(|&l| l) {
        return ViscousReport::default();
    }
    let layout = layout(g, k);
    if !layout.unknown.iter().flatten().any(|&u| u) {
        return ViscousReport::default();
    }
    let u0: [Vec<f64>; 3] = [0, 1, 2].map(|a| vel[a].iter().map(|&v| f64::from(v)).collect());
    // The starting guess: the velocity as it is, bodies and walls at
    // theirs.
    let x: [Vec<f64>; 3] = [0, 1, 2].map(|a| {
        u0[a]
            .iter()
            .zip(&layout.fixed[a])
            .map(|(&u, f)| f.unwrap_or(u))
            .collect()
    });
    // r = m u0 − (m x + k L x) over the unknowns; with x = u0 there, that
    // is −k L x, the fixed faces' pull included.
    let lx = stress(d, &layout, &x);
    let r: [Vec<f64>; 3] = [0, 1, 2].map(|a| {
        (0..x[a].len())
            .map(|f| {
                if layout.unknown[a][f] {
                    -k * lx[a][f]
                } else {
                    0.0
                }
            })
            .collect()
    });
    let diag = diagonal(d, &layout, k);
    let compact = Compact::new(d, &layout);
    let mut xc = compact.take(&x);
    let mut r = compact.take(&r);
    let diag = compact.take(&diag);
    let precondition = |r: &[f64]| -> Vec<f64> {
        r.iter()
            .zip(&diag)
            .map(|(&r, &dg)| if dg > 0.0 { r / dg } else { 0.0 })
            .collect()
    };
    let start = dot(&r, &r).sqrt();
    let mut report = ViscousReport::default();
    if start > 0.0 {
        let mut z = precondition(&r);
        let mut p = z.clone();
        let mut rz = dot(&r, &z);
        for it in 1..=MAX_ITERATIONS {
            let ap = compact.apply(&p, k);
            let pap = dot(&p, &ap);
            if pap <= 0.0 {
                break;
            }
            let alpha = rz / pap;
            axpy(&mut xc, alpha, &p);
            axpy(&mut r, -alpha, &ap);
            report.iterations = it;
            report.residual = dot(&r, &r).sqrt() / start;
            if report.residual <= TOLERANCE {
                break;
            }
            z = precondition(&r);
            let rz_next = dot(&r, &z);
            let beta = rz_next / rz;
            rz = rz_next;
            for (pi, &zi) in p.iter_mut().zip(&z) {
                *pi = zi + beta * *pi;
            }
        }
    }
    for (&(a, f), &v) in compact.faces.iter().zip(&xc) {
        vel[a][f] = v as f32;
    }
    report.solved = layout.unknown;
    report
}

/// `x += alpha y`.
fn axpy(x: &mut [f64], alpha: f64, y: &[f64]) {
    for (xi, &yi) in x.iter_mut().zip(y) {
        *xi += alpha * yi;
    }
}

/// The dot product over all three axes, in a fixed order.
fn dot(x: &[f64], y: &[f64]) -> f64 {
    let chunks = x.len().div_ceil(DOT_CHUNK);
    let parts = par_map(chunks, |c| {
        let range = c * DOT_CHUNK..((c + 1) * DOT_CHUNK).min(x.len());
        x[range.clone()]
            .iter()
            .zip(&y[range])
            .map(|(p, q)| p * q)
            .sum::<f64>()
    });
    parts.iter().sum()
}

/// `m p + k L p` on the unknown faces, the fixed faces at zero, over the
/// whole grid: what the compact operator must match.
#[cfg(test)]
fn operator(d: &Dims, layout: &Layout, p: &[Vec<f64>; 3], k: f64) -> [Vec<f64>; 3] {
    let lp = stress_masked(d, layout, p, true);
    [0, 1, 2].map(|a| {
        (0..p[a].len())
            .map(|f| {
                if layout.unknown[a][f] {
                    layout.mass[a][f] * p[a][f] + k * lp[a][f]
                } else {
                    0.0
                }
            })
            .collect()
    })
}

/// The viscous term's gradient `L x` at every face, the fixed faces at
/// their velocity.
fn stress(d: &Dims, layout: &Layout, x: &[Vec<f64>; 3]) -> [Vec<f64>; 3] {
    stress_masked(d, layout, x, false)
}

/// The gradient of `Σ w D:D` (times the voxel volume over `dx²`) with
/// respect to each face velocity; `zero_fixed` reads fixed faces as zero.
fn stress_masked(d: &Dims, layout: &Layout, x: &[Vec<f64>; 3], zero_fixed: bool) -> [Vec<f64>; 3] {
    let value = |face: Option<Face>| -> f64 {
        let Some(f) = face else { return 0.0 };
        let i = face_index(d, f.axis, f.ijk);
        match layout.fixed[f.axis][i] {
            Some(v) if !zero_fixed => v,
            Some(_) => 0.0,
            None => x[f.axis][i],
        }
    };
    // Stretch at each voxel centre, weighted: w (u_upper − u_lower).
    let centre: [Vec<f64>; 3] = [0, 1, 2].map(|a| {
        par_map(d.cells(), |c| {
            let w = layout.centre[c];
            if w == 0.0 {
                return 0.0;
            }
            let ijk = d.ijk(c);
            let mut upper = ijk;
            upper[a] += 1;
            w * (value(Some(Face {
                axis: a,
                ijk: upper,
            })) - value(Some(Face { axis: a, ijk })))
        })
    });
    // Shear on each edge along `c`, weighted: w (Δ_b u_a + Δ_a u_b).
    let shear: [Vec<f64>; 3] = [0, 1, 2].map(|c| {
        let (a, b) = others(c);
        let size = edge_size(d, c);
        par_map(layout.edge[c].len(), |e| {
            let w = layout.edge[c][e];
            if w == 0.0 {
                return 0.0;
            }
            let ijk = unflatten(size, e);
            let du_a = value(face_beside(d, a, ijk, b, 0)) - value(face_beside(d, a, ijk, b, 1));
            let du_b = value(face_beside(d, b, ijk, a, 0)) - value(face_beside(d, b, ijk, a, 1));
            w * (du_a + du_b)
        })
    });
    [0, 1, 2].map(|a| {
        let size = d.face_size(a);
        par_map(size.iter().product(), |f| {
            let ijk = unflatten(size, f);
            let mut sum = 0.0;
            // Stretch: the face is the upper face of the voxel below it
            // and the lower face of the one above.
            if ijk[a] > 0 {
                let mut below = ijk;
                below[a] -= 1;
                sum += 2.0 * centre[a][d.cell(below[0], below[1], below[2])];
            }
            if ijk[a] < d.n[a] {
                sum -= 2.0 * centre[a][d.cell(ijk[0], ijk[1], ijk[2])];
            }
            // Shear: across each other axis `b`, the face is the upper
            // one of the edge at its lower corner and the lower one of
            // the edge at its upper corner.
            for b in [0, 1, 2] {
                if b == a {
                    continue;
                }
                let c = 3 - a - b;
                let size = edge_size(d, c);
                let mut lower = ijk;
                sum += shear[c][flatten(size, lower)];
                lower[b] += 1;
                sum -= shear[c][flatten(size, lower)];
            }
            sum
        })
    })
}

/// The preconditioner: the operator's diagonal.
fn diagonal(d: &Dims, layout: &Layout, k: f64) -> [Vec<f64>; 3] {
    [0, 1, 2].map(|a| {
        let size = d.face_size(a);
        par_map(size.iter().product(), |f| {
            if !layout.unknown[a][f] {
                return 0.0;
            }
            let ijk = unflatten(size, f);
            let mut sum = 0.0;
            if ijk[a] > 0 {
                let mut below = ijk;
                below[a] -= 1;
                sum += 2.0 * layout.centre[d.cell(below[0], below[1], below[2])];
            }
            if ijk[a] < d.n[a] {
                sum += 2.0 * layout.centre[d.cell(ijk[0], ijk[1], ijk[2])];
            }
            for b in [0, 1, 2] {
                if b == a {
                    continue;
                }
                let c = 3 - a - b;
                let size = edge_size(d, c);
                let mut lower = ijk;
                sum += layout.edge[c][flatten(size, lower)];
                lower[b] += 1;
                sum += layout.edge[c][flatten(size, lower)];
            }
            layout.mass[a][f] + k * sum
        })
    })
}

/// Which faces are fixed or free, and the liquid's weights.
fn layout(g: &ViscousGrid, k: f64) -> Layout {
    let d = g.d;
    let solid = &g.solids.solid;
    let thick = |c: usize| g.scale.map_or(1.0, |s| f64::from(s.viscosity[c]));
    let heavy = |c: usize| g.scale.map_or(1.0, |s| f64::from(s.density[c]));
    let centre: Vec<f64> = (g.liquid.iter().enumerate())
        .map(|(c, &l)| if l { thick(c) } else { 0.0 })
        .collect();
    let fixed: [Vec<Option<f64>>; 3] = [0, 1, 2].map(|a| {
        let size = d.face_size(a);
        par_map(size.iter().product(), |f| {
            fixed_velocity(g, a, unflatten(size, f))
        })
    });
    let edge: [Vec<f64>; 3] = [0, 1, 2].map(|c| {
        let size = edge_size(d, c);
        par_map(size.iter().product(), |e| {
            edge_weight(g, c, unflatten(size, e))
        })
    });
    let mass: [Vec<f64>; 3] = [0, 1, 2].map(|a| {
        let size = d.face_size(a);
        par_map(size.iter().product(), |f| {
            let ijk = unflatten(size, f);
            let mut m = 0.0;
            for side in [0, 1] {
                if let Some(c) = cell_beside(d, a, ijk, side)
                    && g.liquid[c]
                    && !solid[c]
                {
                    m += 0.5 * heavy(c);
                }
            }
            m
        })
    });
    // A free face is solved for when it carries liquid or a liquid sample
    // reads it.
    let mut unknown: [Vec<bool>; 3] = [0, 1, 2].map(|a| {
        (0..fixed[a].len())
            .map(|f| fixed[a][f].is_none() && mass[a][f] > 0.0)
            .collect()
    });
    for (c, &w) in centre.iter().enumerate() {
        if w > 0.0 {
            let ijk = d.ijk(c);
            for a in 0..3 {
                let mut upper = ijk;
                upper[a] += 1;
                for f in [ijk, upper] {
                    let i = face_index(d, a, f);
                    unknown[a][i] |= fixed[a][i].is_none();
                }
            }
        }
    }
    for (c, weights) in edge.iter().enumerate() {
        let (a, b) = others(c);
        let size = edge_size(d, c);
        for (e, &w) in weights.iter().enumerate() {
            if w == 0.0 {
                continue;
            }
            let ijk = unflatten(size, e);
            for face in [
                face_beside(d, a, ijk, b, 0),
                face_beside(d, a, ijk, b, 1),
                face_beside(d, b, ijk, a, 0),
                face_beside(d, b, ijk, a, 1),
            ]
            .into_iter()
            .flatten()
            {
                let i = face_index(d, face.axis, face.ijk);
                unknown[face.axis][i] |= fixed[face.axis][i].is_none();
            }
        }
    }
    let mass = [0, 1, 2].map(|a| {
        mass[a]
            .iter()
            .zip(&unknown[a])
            .map(|(&m, &u)| if u { m.max(AIR_MASS * k.min(1.0)) } else { 0.0 })
            .collect()
    });
    Layout {
        fixed,
        unknown,
        mass,
        centre,
        edge,
    }
}

/// A face's velocity when a body or a closed wall holds it.
fn fixed_velocity(g: &ViscousGrid, axis: usize, ijk: [usize; 3]) -> Option<f64> {
    let d = g.d;
    let wall = (ijk[axis] == 0 && g.closed[2 * axis])
        || (ijk[axis] == d.n[axis] && g.closed[2 * axis + 1]);
    if wall {
        return Some(0.0);
    }
    let mut sum = 0.0;
    let mut count = 0;
    for side in [0, 1] {
        if let Some(c) = cell_beside(d, axis, ijk, side)
            && g.solids.solid[c]
        {
            sum += f64::from(g.solids.velocity[c][axis]);
            count += 1;
        }
    }
    (count > 0).then(|| sum / f64::from(count))
}

/// How much an edge along `c` at corner `ijk` counts: the share of its
/// four voxels with liquid or with a body or wall the liquid sticks to
/// (its shear against the liquid counts in full), times the mean
/// viscosity of its liquid voxels over the step's; none without liquid, or
/// when a body or wall beside it lets the liquid slide, or past an open
/// wall.
fn edge_weight(g: &ViscousGrid, c: usize, ijk: [usize; 3]) -> f64 {
    let d = g.d;
    let (a, b) = others(c);
    let (mut liquid, mut sticky) = (0, 0);
    let mut thick = 0.0f64;
    for da in [0, 1] {
        for db in [0, 1] {
            let mut cell = ijk;
            let out_a = ijk[a] + da == 0 || ijk[a] + da > d.n[a];
            let out_b = ijk[b] + db == 0 || ijk[b] + db > d.n[b];
            if out_a || out_b {
                // Past the domain: a closed wall the liquid sticks to, or
                // nothing.
                let wall_closed = |axis: usize, out: bool| {
                    !out || g.closed[2 * axis + usize::from(ijk[axis] != 0)]
                };
                if !(g.no_slip && wall_closed(a, out_a) && wall_closed(b, out_b)) {
                    return 0.0;
                }
                sticky += 1;
                continue;
            }
            cell[a] = ijk[a] + da - 1;
            cell[b] = ijk[b] + db - 1;
            let i = d.cell(cell[0], cell[1], cell[2]);
            if g.solids.solid[i] {
                if !g.no_slip {
                    return 0.0;
                }
                sticky += 1;
            } else if g.liquid[i] {
                liquid += 1;
                thick += g.scale.map_or(1.0, |s| f64::from(s.viscosity[i]));
            }
        }
    }
    if liquid == 0 {
        return 0.0;
    }
    // As thick as the liquid voxels around it are on average.
    f64::from(liquid + sticky) / 4.0 * thick / f64::from(liquid)
}

/// The other two axes, in order.
fn others(c: usize) -> (usize, usize) {
    match c {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    }
}

/// Edges along `c`: on the voxel corners across the other two axes, at
/// the voxel centres along `c`.
fn edge_size(d: &Dims, c: usize) -> [usize; 3] {
    let mut size = d.n.map(|n| n + 1);
    size[c] = d.n[c];
    size
}

fn flatten(size: [usize; 3], ijk: [usize; 3]) -> usize {
    ijk[0] + size[0] * (ijk[1] + size[1] * ijk[2])
}

fn unflatten(size: [usize; 3], i: usize) -> [usize; 3] {
    [
        i % size[0],
        (i / size[0]) % size[1],
        i / (size[0] * size[1]),
    ]
}

fn face_index(d: &Dims, axis: usize, ijk: [usize; 3]) -> usize {
    flatten(d.face_size(axis), ijk)
}

/// The voxel below (`side` 0) or above (1) a face across `axis`.
fn cell_beside(d: &Dims, axis: usize, ijk: [usize; 3], side: usize) -> Option<usize> {
    let mut cell = ijk;
    if side == 0 {
        cell[axis] = ijk[axis].checked_sub(1)?;
    } else if ijk[axis] >= d.n[axis] {
        return None;
    }
    Some(d.cell(cell[0], cell[1], cell[2]))
}

/// The face across `axis` that an edge at corner `ijk` reads, on its upper
/// (`side` 0) or lower (1) voxel along `across`; `None` past the domain,
/// which reads as a still wall.
fn face_beside(d: &Dims, axis: usize, ijk: [usize; 3], across: usize, side: usize) -> Option<Face> {
    let mut f = ijk;
    if side == 1 {
        f[across] = ijk[across].checked_sub(1)?;
    } else if ijk[across] >= d.n[across] {
        return None;
    }
    Some(Face { axis, ijk: f })
}

/// `(A p)·q` and `p·(A q)` for the operator of `g` with `k`, the fixed
/// faces and those the solve leaves alone at zero.
#[cfg(test)]
pub(crate) fn symmetry_check(g: &ViscousGrid, p: &Faces, q: &Faces, k: f64) -> (f64, f64) {
    let layout = layout(g, k);
    let masked = |v: &Faces| -> [Vec<f64>; 3] {
        [0, 1, 2].map(|a| {
            v[a].iter()
                .zip(&layout.unknown[a])
                .map(|(&x, &u)| if u { f64::from(x) } else { 0.0 })
                .collect()
        })
    };
    let (p, q) = (masked(p), masked(q));
    let compact = Compact::new(g.d, &layout);
    let (p, q) = (compact.take(&p), compact.take(&q));
    let (ap, aq) = (compact.apply(&p, k), compact.apply(&q, k));
    (dot(&ap, &q), dot(&p, &aq))
}

/// The compact operator against the whole-grid one for `p` on `g` with
/// `k`: the largest difference on any unknown face, and the largest value.
#[cfg(test)]
pub(crate) fn compact_check(g: &ViscousGrid, p: &Faces, k: f64) -> (f64, f64) {
    let layout = layout(g, k);
    let full: [Vec<f64>; 3] = [0, 1, 2].map(|a| {
        p[a].iter()
            .zip(&layout.unknown[a])
            .map(|(&x, &u)| if u { f64::from(x) } else { 0.0 })
            .collect()
    });
    let whole = operator(g.d, &layout, &full, k);
    let compact = Compact::new(g.d, &layout);
    let short = compact.apply(&compact.take(&full), k);
    let mut worst: (f64, f64) = (0.0, 0.0);
    for (&(a, f), &v) in compact.faces.iter().zip(&short) {
        worst.0 = worst.0.max((v - whole[a][f]).abs());
        worst.1 = worst.1.max(whole[a][f].abs());
    }
    // Every face off the compact list is zero on the whole grid too.
    for (unknown, whole) in layout.unknown.iter().zip(&whole) {
        for (&u, &v) in unknown.iter().zip(whole) {
            if !u {
                worst.0 = worst.0.max(v.abs());
            }
        }
    }
    (worst.0, worst.1)
}
