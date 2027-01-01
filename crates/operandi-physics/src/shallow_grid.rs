//! One step of the shallow water equations on the staggered grid of a
//! [`ShallowFrame`] (`shallow.rs`), after Stelling and Duinmeijer 2003 as
//! Jeschke and Wojtan 2023 (section 3) use it. Written fresh.
//!
//! A step is three passes:
//!
//! 1. The face velocities are carried along the flow (semi-Lagrangian,
//!    traced back with a midpoint step). Dry faces keep none.
//! 2. The depths move by the water flowing through the faces. A face
//!    carries the depth of the cell upstream of it times its velocity, and
//!    a cell that would give more water than it holds gives what it holds,
//!    shared over its outflowing faces. So no depth goes below zero, cells
//!    run dry and wet again, and no water is lost or made.
//! 3. The surface's slope speeds the faces up downhill. A face is wet when
//!    the higher of its two surfaces is above the higher of its two beds;
//!    otherwise water can't flow through it and its velocity is zero. A
//!    lake at rest over uneven ground has a flat surface, so it stays at
//!    rest. Ground friction (Manning) is taken implicitly, so it only ever
//!    slows a face down.
//!
//! What bodies in the water push up (`lift`) adds to the surface in pass
//! 3, so water flows away from where a body moves in.
//!
//! Rows are worked on every core; each cell and face reads only the step
//! before, so the result has the same bits on any number of threads.

use rayon::prelude::*;

use crate::shallow::{ShallowFrame, ShallowSides};

/// Water shallower than this, metres, is dry.
pub(crate) const DRY: f32 = 1.0e-5;
/// No face is faster than this share of a cell a step: a waterfall off a
/// cliff would otherwise get the whole drop's speed in one step.
const FASTEST_SHARE: f32 = 0.5;

/// The settings a step needs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Params {
    /// m/s², downwards.
    pub gravity: f32,
    /// Manning's n, s/m^(1/3).
    pub roughness: f32,
    pub open: ShallowSides,
}

/// The grid of a frame in cells and metres.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Dims {
    pub nx: usize,
    pub nz: usize,
    pub dx: f32,
}

impl Dims {
    pub fn cells(&self) -> usize {
        self.nx * self.nz
    }

    pub fn x_faces(&self) -> usize {
        (self.nx + 1) * self.nz
    }

    pub fn z_faces(&self) -> usize {
        self.nx * (self.nz + 1)
    }
}

/// How far bodies push the surface up over each cell, for given depths.
pub(crate) type LiftOf<'a> = &'a dyn Fn(&[f32]) -> Vec<f32>;

/// Steps `f` on by `dt` seconds over the ground `bed` (per cell). `lift`
/// gives how far bodies push the surface up over each cell for the
/// depths it is given: it is read with the depths the step has just
/// moved, so the surface the faces are sped up by is the one those depths
/// make. Its `surface` is the new one after.
pub(crate) fn step(
    p: &Params,
    d: Dims,
    (bed, lift): (&[f32], LiftOf<'_>),
    f: &mut ShallowFrame,
    dt: f32,
) {
    let fluxes = move_depths(d, p.open, f, dt);
    advect(d, f, (&fluxes.0, &fluxes.1), dt);
    let lift = lift(&f.depth);
    let surface: Vec<f32> = (0..d.cells())
        .map(|c| bed[c] + f.depth[c] + lift[c])
        .collect();
    accelerate(p, d, (bed, &surface), f, dt);
    f.surface = surface;
    f.lift = lift;
}

/// The longest stable step for `f`: `cfl` of the time the fastest wave
/// (flow plus √(g h), times `stiffness` where bodies push the surface up)
/// takes to cross a cell.
pub(crate) fn longest_step(p: &Params, d: Dims, f: &ShallowFrame, cfl: f32, stiffness: f32) -> f32 {
    let deepest = f.depth.iter().fold(0.0f32, |m, &h| m.max(h));
    let fastest = (f.u.iter().chain(&f.w)).fold(0.0f32, |m, &v| m.max(v.abs()));
    let wave = (p.gravity.abs() * deepest * stiffness).sqrt();
    let speed = fastest + wave;
    if speed <= f32::EPSILON {
        f32::INFINITY
    } else {
        cfl * d.dx / speed
    }
}

/// Pass 2: the face velocities carried along the flow, in the
/// momentum-conserving upwind form of Stelling and Duinmeijer (2003,
/// section 3), with the fluxes pass 2 moved the depths by:
///
/// `u ∂u/∂x ≈ (1 / h̄) [ ∂(q̄ u*)/∂x − u ∂q̄/∂x ]`
///
/// where `q̄` is the flux averaged to the cell centres (and, across the
/// flow, to the cell corners), `u*` the face velocity upstream of it and
/// `h̄` the mean depth of the face's two cells. A front over dry ground
/// carries its momentum into the cells it reaches, so it thins out ahead
/// and runs at Ritter's speed; a jump moves at the speed its momentum
/// gives.
fn advect(d: Dims, f: &mut ShallowFrame, (qx, qz): (&[f32], &[f32]), dt: f32) {
    let (nx, nz) = (d.nx, d.nz);
    let (u, w, h) = (&f.u, &f.w, &f.depth);
    let k = dt / d.dx;
    let new_u: Vec<f32> = (0..d.x_faces())
        .into_par_iter()
        .map(|face| {
            let (i, j) = (face % (nx + 1), face / (nx + 1));
            if i == 0 || i == nx {
                return u[face];
            }
            let mean = 0.5 * (h[i - 1 + j * nx] + h[i + j * nx]);
            if mean <= DRY {
                return u[face];
            }
            let at = |i: usize, j: usize| i + j * (nx + 1);
            // Along the flow: cells i - 1 and i.
            let centre = |c: usize| 0.5 * (qx[at(c, j)] + qx[at(c + 1, j)]);
            let upstream = |c: usize, q: f32| {
                if q > 0.0 {
                    u[at(c, j)]
                } else {
                    u[at(c + 1, j)]
                }
            };
            let (q0, q1) = (centre(i - 1), centre(i));
            let along = q1 * upstream(i, q1) - q0 * upstream(i - 1, q0) - u[face] * (q1 - q0);
            // Across it: the corners below and above the face.
            let corner = |r: usize| 0.5 * (qz[i - 1 + r * nx] + qz[i + r * nx]);
            let upstream_z = |r: usize, p: f32| {
                let row = if p > 0.0 {
                    r.saturating_sub(1)
                } else {
                    r.min(nz - 1)
                };
                u[at(i, row)]
            };
            let (p0, p1) = (corner(j), corner(j + 1));
            let across = p1 * upstream_z(j + 1, p1) - p0 * upstream_z(j, p0) - u[face] * (p1 - p0);
            u[face] - k * (along + across) / mean
        })
        .collect();
    let new_w: Vec<f32> = (0..d.z_faces())
        .into_par_iter()
        .map(|face| {
            let (i, j) = (face % nx, face / nx);
            if j == 0 || j == nz {
                return w[face];
            }
            let mean = 0.5 * (h[i + (j - 1) * nx] + h[i + j * nx]);
            if mean <= DRY {
                return w[face];
            }
            let at = |i: usize, j: usize| i + j * nx;
            let centre = |r: usize| 0.5 * (qz[at(i, r)] + qz[at(i, r + 1)]);
            let upstream = |r: usize, q: f32| {
                if q > 0.0 {
                    w[at(i, r)]
                } else {
                    w[at(i, r + 1)]
                }
            };
            let (q0, q1) = (centre(j - 1), centre(j));
            let along = q1 * upstream(j, q1) - q0 * upstream(j - 1, q0) - w[face] * (q1 - q0);
            let corner = |c: usize| 0.5 * (qx[c + (j - 1) * (nx + 1)] + qx[c + j * (nx + 1)]);
            let upstream_x = |c: usize, p: f32| {
                let col = if p > 0.0 {
                    c.saturating_sub(1)
                } else {
                    c.min(nx - 1)
                };
                w[at(col, j)]
            };
            let (p0, p1) = (corner(i), corner(i + 1));
            let across = p1 * upstream_x(i + 1, p1) - p0 * upstream_x(i, p0) - w[face] * (p1 - p0);
            w[face] - k * (along + across) / mean
        })
        .collect();
    f.u = new_u;
    f.w = new_w;
}

/// Pass 1: the depths moved by the upwind fluxes through the faces, each
/// cell giving no more than it holds.
fn move_depths(d: Dims, open: ShallowSides, f: &mut ShallowFrame, dt: f32) -> (Vec<f32>, Vec<f32>) {
    let h = &f.depth;
    let (nx, nz) = (d.nx, d.nz);
    // Volume flux per metre of face, m²/s, before the limit.
    let qx: Vec<f32> = (0..d.x_faces())
        .into_par_iter()
        .map(|k| {
            let (i, j) = (k % (nx + 1), k / (nx + 1));
            let u = f.u[k];
            let side = (i == 0 && !open.min_x) || (i == nx && !open.max_x);
            if u == 0.0 || side {
                return 0.0;
            }
            let donor = if u > 0.0 {
                i.checked_sub(1)
            } else {
                (i < nx).then_some(i)
            };
            donor.map_or(0.0, |c| h[c + j * nx] * u)
        })
        .collect();
    let qz: Vec<f32> = (0..d.z_faces())
        .into_par_iter()
        .map(|k| {
            let (i, j) = (k % nx, k / nx);
            let w = f.w[k];
            let side = (j == 0 && !open.min_z) || (j == nz && !open.max_z);
            if w == 0.0 || side {
                return 0.0;
            }
            let donor = if w > 0.0 {
                j.checked_sub(1)
            } else {
                (j < nz).then_some(j)
            };
            donor.map_or(0.0, |r| h[i + r * nx] * w)
        })
        .collect();
    let k = dt / d.dx;
    // How much of what each cell would give it can give.
    let share: Vec<f32> = (0..d.cells())
        .into_par_iter()
        .map(|c| {
            let (i, j) = (c % nx, c / nx);
            let out = qx[i + 1 + j * (nx + 1)].max(0.0)
                + (-qx[i + j * (nx + 1)]).max(0.0)
                + qz[i + (j + 1) * nx].max(0.0)
                + (-qz[i + j * nx]).max(0.0);
            let gives = out * k;
            if gives > h[c] && gives > 0.0 {
                h[c] / gives
            } else {
                1.0
            }
        })
        .collect();
    let limited_x = |face: usize, i: usize, j: usize| {
        let q = qx[face];
        let donor = if q > 0.0 {
            i.checked_sub(1)
        } else {
            (i < nx).then_some(i)
        };
        donor.map_or(0.0, |c| q * share[c + j * nx])
    };
    let limited_z = |face: usize, i: usize, j: usize| {
        let q = qz[face];
        let donor = if q > 0.0 {
            j.checked_sub(1)
        } else {
            (j < nz).then_some(j)
        };
        donor.map_or(0.0, |r| q * share[i + r * nx])
    };
    let lx: Vec<f32> = (0..d.x_faces())
        .into_par_iter()
        .map(|face| limited_x(face, face % (nx + 1), face / (nx + 1)))
        .collect();
    let lz: Vec<f32> = (0..d.z_faces())
        .into_par_iter()
        .map(|face| limited_z(face, face % nx, face / nx))
        .collect();
    let new_h: Vec<f32> = (0..d.cells())
        .into_par_iter()
        .map(|c| {
            let (i, j) = (c % nx, c / nx);
            let west = lx[i + j * (nx + 1)];
            let east = lx[i + 1 + j * (nx + 1)];
            let south = lz[i + j * nx];
            let north = lz[i + (j + 1) * nx];
            (h[c] - k * (east - west + north - south)).max(0.0)
        })
        .collect();
    f.depth = new_h;
    (lx, lz)
}

/// Pass 3: every wet face sped up by the surface's slope and slowed by
/// the ground; dry faces stopped; closed sides held still. Past an open
/// side the ground drops away: its faces flow out as over a weir (the
/// water beyond is taken to be gone, down to the edge cell's ground), and
/// never in.
fn accelerate(
    p: &Params,
    d: Dims,
    (bed, surface): (&[f32], &[f32]),
    f: &mut ShallowFrame,
    dt: f32,
) {
    let (nx, nz) = (d.nx, d.nz);
    let h = &f.depth;
    let fastest = FASTEST_SHARE * d.dx / dt;
    // The face from cell `l` to cell `r`, a cell being (surface, ground,
    // depth).
    let face = |l: (f32, f32, f32), r: (f32, f32, f32), v: f32| -> f32 {
        let depth = l.0.max(r.0) - l.1.max(r.1);
        if depth <= DRY || (l.2 <= DRY && r.2 <= DRY) {
            return 0.0;
        }
        let v = v - p.gravity * dt * (r.0 - l.0) / d.dx;
        let v = slowed(p, v, 0.5 * (l.2 + r.2), dt);
        v.clamp(-fastest, fastest)
    };
    let cell = |c: usize| (surface[c], bed[c], h[c]);
    // What lies past an open side next to cell `c`: its ground, dry.
    let beyond = |c: usize| (bed[c], bed[c], 0.0);
    let old_u = std::mem::take(&mut f.u);
    let u: Vec<f32> = (0..d.x_faces())
        .into_par_iter()
        .map(|k| {
            let (i, j) = (k % (nx + 1), k / (nx + 1));
            let v = old_u[k];
            match i {
                0 if p.open.min_x => face(beyond(j * nx), cell(j * nx), v).min(0.0),
                i if i == nx && p.open.max_x => {
                    let c = nx - 1 + j * nx;
                    face(cell(c), beyond(c), v).max(0.0)
                }
                i if i == 0 || i == nx => 0.0,
                i => face(cell(i - 1 + j * nx), cell(i + j * nx), v),
            }
        })
        .collect();
    let old_w = std::mem::take(&mut f.w);
    let w: Vec<f32> = (0..d.z_faces())
        .into_par_iter()
        .map(|k| {
            let (i, j) = (k % nx, k / nx);
            let v = old_w[k];
            match j {
                0 if p.open.min_z => face(beyond(i), cell(i), v).min(0.0),
                j if j == nz && p.open.max_z => {
                    let c = i + (nz - 1) * nx;
                    face(cell(c), beyond(c), v).max(0.0)
                }
                j if j == 0 || j == nz => 0.0,
                j => face(cell(i + (j - 1) * nx), cell(i + j * nx), v),
            }
        })
        .collect();
    f.u = u;
    f.w = w;
}

/// `v` after Manning friction over a step of `dt` on water `depth` deep,
/// taken implicitly: `v' = v / (1 + dt g n² |v| / h^(4/3))`.
fn slowed(p: &Params, v: f32, depth: f32, dt: f32) -> f32 {
    if p.roughness <= 0.0 {
        return v;
    }
    let h = depth.max(DRY);
    let k = dt * p.gravity.abs() * p.roughness * p.roughness * v.abs() / h.powf(4.0 / 3.0);
    v / (1.0 + k)
}
