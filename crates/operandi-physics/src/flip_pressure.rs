//! The FLIP liquid's pressure projection, finer than whole voxels.
//!
//! The smoke's projection (`smoke_pressure.rs`) treats a voxel as all
//! liquid or all air and a face as all open or all blocked. The liquid
//! gets its own, which differs in four ways:
//!
//! * **Ghost-fluid free surface** (Gibou et al. 2002, "A Second-Order-
//!   Accurate Symmetric Discretization of the Poisson Equation on
//!   Irregular Domains"; Enright, Nguyen, Gibou and Fedkiw 2003): where a
//!   liquid voxel meets air, the surface's pressure is set where the level
//!   set crosses between the two centres (`flip_level.rs`), not at the air
//!   voxel's centre. Waves and drops stop stepping along the voxel faces.
//! * **Partly open faces** (Batty, Bertails and Bridson 2007): a face's
//!   flow counts by the share of it outside the bodies, so liquid runs
//!   along slopes and round bodies instead of down voxel stairs, and
//!   doesn't stick in corners.
//! * **Surface tension** (optional): the surface's pressure is the
//!   tension times its curvature instead of zero, in the same ghost-fluid
//!   step (as in Enright et al.'s and Bridson's treatment).
//! * **Volume correction**: voxels deep inside the liquid holding more than
//!   their share of particles get a little outflow to aim for, so the
//!   liquid spreads back out instead of slowly losing volume (the idea of
//!   density-based correction, e.g. Kugelstadt et al. 2019, "Implicit
//!   Density Projection for Volume Conserving Liquids", in its simplest
//!   form: a target divergence).
//!
//! * **Bodies the liquid pushes** (optional, `flip_couple.rs`; Batty,
//!   Bertails and Bridson 2007, section 4): such a body's velocity is
//!   solved together with the pressure. What the pressure on its covered
//!   faces does to it within the step counts in every voxel's flow, which
//!   adds a low-rank term per body to the system, so even a light body
//!   in heavy liquid stays stable.
//!
//! The system stays symmetric and positive, solved by conjugate gradients
//! with a modified incomplete Cholesky preconditioner (MIC(0), Bridson and
//! Müller-Fischer's 2007 course notes) per slab of [`SLAB_LAYERS`] Z
//! layers so it runs on every core; slab and sum block sizes don't depend
//! on the thread count, so the same input gives the same bits anywhere.
//! The solve runs over the liquid voxels only (`flip_packed.rs`), so the
//! air in the box costs next to nothing.
//! As in the smoke, the pressure has the step's length over the density
//! folded in: a face's velocity changes by the pressure difference over
//! the voxel size.

use rayon::prelude::*;

use crate::flip::FlipDesc;
use crate::flip_grid::{Faces, cell_of};
use crate::flip_level::crossing;
use crate::flip_packed::{Link, NO_LINK, Packed, starts};
use crate::smoke_advect::{Dims, par_map};

/// Z layers per slab of the preconditioner.
const SLAB_LAYERS: usize = 8;
/// Voxels per block of a sum.
const SUM_BLOCK: usize = 4096;
/// How far from the voxel face, as a share of the way between centres, the
/// surface is still put on the face (see [`settle`]).
const SURFACE_DEADBAND: f32 = 0.15;
/// The surface is never put closer than this share of the way to a liquid
/// voxel's centre: closer would give that voxel an enormous weight for no
/// visible gain (Gibou et al. use a similar floor).
const MIN_CROSSING: f32 = 0.01;

/// Everything the projection needs besides the velocity.
pub(crate) struct LiquidBoundary<'a> {
    /// Voxels with a pressure unknown: the liquid, and solid voxels next to
    /// it (so a partly open face into a body isn't taken for air).
    pub liquid: &'a [bool],
    /// The liquid's level set at the voxel centres, metres.
    pub phi: &'a [f32],
    /// Each face's open share (0 shut, 1 open) and the velocity of what
    /// covers the rest.
    pub open: &'a Faces,
    pub solid_velocity: &'a Faces,
    /// The domain walls that are closed (shut faces in `open` too).
    pub closed: [bool; 6],
    /// The surface's pressure per voxel (tension times curvature, folded
    /// like the pressure), used where the surface crosses next to it.
    pub surface_pressure: Option<&'a [f32]>,
    /// Extra outflow to aim for per voxel, m/s (the volume correction).
    pub target: Option<&'a [f32]>,
    /// The bodies the liquid pushes; their velocity in `solid_velocity`
    /// is the one before the pressure acts.
    pub floaters: &'a [Floater],
    /// The graphics card that solves, when Compute is GPU
    /// (`flip_gpu_pressure.rs`); `None` solves on the CPU.
    pub card: crate::smoke_pressure::Card<'a>,
    /// Keep the pressure (for cloth across shut faces) even without
    /// floaters.
    pub keep: bool,
    /// kg/m³: the liquid's density, which a floater weighs against.
    pub density: f64,
    /// Per face, the liquid's density over the face's, where particles
    /// carry their own (`flip_density.rs`); `None` is 1 everywhere.
    pub lightness: Option<&'a Faces>,
}

/// A body the liquid pushes, as the projection sees it.
pub(crate) struct Floater {
    /// Per voxel with a face the body covers: what the body's velocity
    /// (linear, then angular about its centre of mass) adds to the voxel's
    /// weighted outflow. Voxel order.
    pub rows: Vec<(u32, [f64; 6])>,
    /// What an impulse (linear, then its moment about the centre of mass)
    /// changes of that velocity: the inverse of its mass and inertia.
    /// All zero for a body that takes the pressure without giving way.
    pub light: [[f64; 6]; 6],
}

impl Floater {
    /// The pressure's pull on the body, summed over its voxels: an
    /// impulse (and moment) once times the liquid's density and a face's
    /// area.
    fn pull(&self, p: &[f64], unknown: &[bool]) -> [f64; 6] {
        let mut sum = [0.0f64; 6];
        for (c, row) in &self.rows {
            let c = *c as usize;
            if unknown[c] {
                for (s, r) in sum.iter_mut().zip(row) {
                    *s += r * p[c];
                }
            }
        }
        sum
    }

    /// The body's change of velocity for a pull, per unit of `scale`.
    pub(crate) fn gives(&self, pull: [f64; 6]) -> [f64; 6] {
        self.light
            .map(|row| row.iter().zip(&pull).map(|(l, g)| l * g).sum())
    }
}

/// What a projection did besides changing the velocity.
pub(crate) struct Projected {
    /// Conjugate gradient iterations taken.
    #[cfg_attr(not(test), allow(dead_code))]
    pub iterations: u32,
    /// Per floater, the impulse the pressure gave it and its moment about
    /// the centre of mass (N·s and N·m·s).
    pub impulses: Vec<[f64; 6]>,
    /// The pressure per voxel (folded, as solved) and which voxels have
    /// one; only kept with floaters.
    pub pressure: Vec<f64>,
    pub unknown: Vec<bool>,
}

/// A face's index in its axis's face grid, from the voxel below it.
fn face_index(d: &Dims, axis: usize, ijk: [usize; 3]) -> usize {
    let s = d.face_size(axis);
    ijk[0] + s[0] * (ijk[1] + s[1] * ijk[2])
}

/// What lies past one face of a liquid voxel.
enum Past {
    /// Another unknown.
    Unknown,
    /// Air: the surface crosses at this share of the way, with this
    /// pressure.
    Surface { theta: f32, pressure: f32 },
}

/// The neighbour of voxel `c` (at `ijk`) across `axis` (`up` or down), as
/// the solve sees it; `None` past a closed wall.
fn past(
    d: &Dims,
    b: &LiquidBoundary,
    c: usize,
    ijk: [usize; 3],
    axis: usize,
    up: bool,
) -> Option<Past> {
    let at = ijk[axis];
    let beyond = if up { at + 1 >= d.n[axis] } else { at == 0 };
    if beyond {
        return (!b.closed[2 * axis + usize::from(up)]).then_some(Past::Surface {
            theta: 1.0,
            pressure: 0.0,
        });
    }
    let mut m = ijk;
    m[axis] = if up { at + 1 } else { at - 1 };
    let m = d.cell(m[0], m[1], m[2]);
    if b.liquid[m] {
        return Some(Past::Unknown);
    }
    let theta = settle(crossing(b.phi[c], b.phi[m])).clamp(MIN_CROSSING, 1.0);
    let pressure = b
        .surface_pressure
        .map_or(0.0, |s| s[c] + theta * (s[m] - s[c]));
    Some(Past::Surface { theta, pressure })
}

/// The crossing with the particles' jitter taken out: within
/// [`SURFACE_DEADBAND`] of the voxel face (half way) it is the face, and
/// past that it moves on continuously to the level set's own crossing at
/// the centres. The level set of jittered particles wanders about a tenth
/// of a voxel from column to column even on still water; taken as it is,
/// that much uneven surface keeps a still pool stirring (a few hundredths
/// of a voxel of head drive centimetres a second). Drops, thin sheets and
/// a surface well inside a voxel still get their own crossing.
fn settle(theta: f32) -> f32 {
    let band = SURFACE_DEADBAND;
    let off = theta - 0.5;
    let past = (off.abs() - band).max(0.0);
    0.5 + off.signum() * past * 0.5 / (0.5 - band)
}

/// The open share of the face of voxel `ijk` across `axis`.
fn open_share(d: &Dims, b: &LiquidBoundary, ijk: [usize; 3], axis: usize, up: bool) -> f32 {
    let mut f = ijk;
    if up {
        f[axis] += 1;
    }
    let face = face_index(d, axis, f);
    b.open[axis][face] * b.lightness.map_or(1.0, |l| l[axis][face])
}

/// The weighted Poisson system over the liquid voxels.
struct System<'a> {
    unknown: Vec<bool>,
    diag: Vec<f64>,
    /// Per voxel, the weight of its link to the next voxel along x, y and
    /// z (zero for none).
    link: Vec<[f64; 3]>,
    rhs: Vec<f64>,
    stride: [usize; 3],
    /// Some voxel touches air or an open wall, so the pressure is pinned.
    pinned: bool,
    /// Per voxel, whether it touches air or an open wall itself.
    pins: Vec<bool>,
    /// The bodies whose velocity is solved along, and a voxel of liquid's
    /// mass, kg: with it a floater's `light` is in the system's units.
    floaters: &'a [Floater],
    voxel_mass: f64,
}

/// The weighted outflow of voxel `c`: each face's velocity counted by its
/// open share, the covering body's by the rest.
fn outflow(d: &Dims, vel: &Faces, b: &LiquidBoundary, ijk: [usize; 3]) -> f64 {
    let mut out = 0.0f64;
    for axis in 0..3 {
        for up in [false, true] {
            let mut f = ijk;
            if up {
                f[axis] += 1;
            }
            let face = face_index(d, axis, f);
            let w = b.open[axis][face];
            let flow = w * vel[axis][face] + (1.0 - w) * b.solid_velocity[axis][face];
            out += if up {
                f64::from(flow)
            } else {
                -f64::from(flow)
            };
        }
    }
    out
}

impl<'a> System<'a> {
    fn new(d: &Dims, vel: &Faces, b: &LiquidBoundary<'a>) -> System<'a> {
        let n = d.n;
        let stride = [1, n[0], n[0] * n[1]];
        let dx = f64::from(d.dx);
        let rows = par_map(d.cells(), |c| {
            if !b.liquid[c] {
                return (0.0, [0.0; 3], 0.0, false);
            }
            let ijk = [c % n[0], (c / n[0]) % n[1], c / (n[0] * n[1])];
            let mut diag = 0.0f64;
            let mut link = [0.0f64; 3];
            let mut rhs = 0.0f64;
            let mut pinned = false;
            for (axis, link) in link.iter_mut().enumerate() {
                for up in [false, true] {
                    let w = f64::from(open_share(d, b, ijk, axis, up));
                    if w == 0.0 {
                        continue;
                    }
                    match past(d, b, c, ijk, axis, up) {
                        None => {}
                        Some(Past::Unknown) => {
                            diag += w;
                            if up {
                                *link = w;
                            }
                        }
                        Some(Past::Surface { theta, pressure }) => {
                            let k = w / f64::from(theta);
                            diag += k;
                            rhs += k * f64::from(pressure);
                            pinned = true;
                        }
                    }
                }
            }
            let target = b.target.map_or(0.0, |t| f64::from(t[c]));
            rhs -= dx * (outflow(d, vel, b, ijk) - target);
            (diag, link, rhs, pinned)
        });
        let pinned = rows.iter().any(|r| r.3);
        let unknown: Vec<bool> = rows.iter().map(|r| r.0 > 0.0).collect();
        let mut sys = System {
            diag: rows.iter().map(|r| r.0).collect(),
            link: rows.iter().map(|r| r.1).collect(),
            rhs: rows
                .iter()
                .map(|r| if r.0 > 0.0 { r.2 } else { 0.0 })
                .collect(),
            unknown,
            stride,
            pinned,
            pins: rows.iter().map(|r| r.3).collect(),
            floaters: b.floaters,
            voxel_mass: b.density * dx * dx * dx,
        };
        // A link to a voxel that got no unknown (shut all round) is no link.
        for (c, (link, diag)) in sys.link.iter_mut().zip(sys.diag.iter_mut()).enumerate() {
            for (w, step) in link.iter_mut().zip(stride) {
                if *w != 0.0 && !sys.unknown.get(c + step).copied().unwrap_or(false) {
                    *diag -= *w;
                    *w = 0.0;
                }
            }
        }
        sys
    }

    /// Each unknown's piece of liquid connected through the links, numbered
    /// in voxel order ([`NO_PIECE`] for voxels without one), and how many.
    fn pieces(&self) -> (Vec<usize>, usize) {
        let mut piece = vec![NO_PIECE; self.diag.len()];
        let mut count = 0;
        let mut stack = Vec::new();
        for start in 0..piece.len() {
            if !self.unknown[start] || piece[start] != NO_PIECE {
                continue;
            }
            piece[start] = count;
            stack.push(start);
            while let Some(c) = stack.pop() {
                for a in 0..3 {
                    let lower = (self.before(c, a) != 0.0).then(|| c - self.stride[a]);
                    let upper = (self.after(c, a) != 0.0).then(|| c + self.stride[a]);
                    for m in lower.into_iter().chain(upper) {
                        if piece[m] == NO_PIECE {
                            piece[m] = count;
                            stack.push(m);
                        }
                    }
                }
            }
            count += 1;
        }
        (piece, count)
    }

    /// The weight of the link from `c` to the voxel before it along `a`.
    fn before(&self, c: usize, a: usize) -> f64 {
        if c < self.stride[a] || (c / self.stride[a]).is_multiple_of(self.size_along(a)) {
            return 0.0;
        }
        self.link[c - self.stride[a]][a]
    }

    fn size_along(&self, a: usize) -> usize {
        match a {
            0 => self.stride[1],
            1 => self.stride[2] / self.stride[1],
            _ => usize::MAX,
        }
    }

    fn after(&self, c: usize, a: usize) -> f64 {
        self.link[c][a]
    }

    /// The system over its unknowns only (`flip_packed.rs`), and the
    /// voxel of each unknown, in voxel order.
    fn pack(&self) -> (Packed<'a>, Vec<u32>) {
        let voxels = self.diag.len();
        let cells: Vec<u32> = (0..voxels)
            .filter(|&c| self.unknown[c])
            .map(|c| c as u32)
            .collect();
        let mut index = vec![u32::MAX; voxels];
        for (k, &c) in cells.iter().enumerate() {
            index[c as usize] = k as u32;
        }
        // A link only ever joins two unknowns (`new` drops the others).
        let links: Vec<([Link; 3], [Link; 3])> = cells
            .par_iter()
            .map(|&c| {
                let c = c as usize;
                let to = |w: f64, m: usize| if w == 0.0 { NO_LINK } else { (w, index[m]) };
                let before =
                    [0, 1, 2].map(|a| to(self.before(c, a), c.wrapping_sub(self.stride[a])));
                let after = [0, 1, 2].map(|a| to(self.after(c, a), c + self.stride[a]));
                (before, after)
            })
            .collect();
        let floaters = (self.floaters.iter())
            .map(|f| {
                let rows = (f.rows.iter())
                    .filter(|(c, _)| self.unknown[*c as usize])
                    .map(|(c, row)| (index[*c as usize], *row))
                    .collect();
                (f, rows)
            })
            .collect();
        let packed = Packed {
            diag: cells.iter().map(|&c| self.diag[c as usize]).collect(),
            before: links.iter().map(|l| l.0).collect(),
            after: links.iter().map(|l| l.1).collect(),
            slabs: starts(&cells, voxels, self.slab()),
            blocks: starts(&cells, voxels, SUM_BLOCK),
            floaters,
            voxel_mass: self.voxel_mass,
        };
        (packed, cells)
    }

    /// Voxels per slab of the preconditioner.
    fn slab(&self) -> usize {
        SLAB_LAYERS * self.stride[2].max(1)
    }
}

/// Sets every shut face to the velocity of what shuts it.
pub(crate) fn enforce_shut(vel: &mut Faces, open: &Faces, solid_velocity: &Faces) {
    for axis in 0..3 {
        for (face, v) in vel[axis].iter_mut().enumerate() {
            if open[axis][face] == 0.0 {
                *v = solid_velocity[axis][face];
            }
        }
    }
}

/// The liquid voxels and the solid voxels beside them: a face partly open
/// into a body is liquid on both sides, not a free surface.
pub(crate) fn with_solid_neighbours(d: &Dims, liquid: &[bool], solid: &[bool]) -> Vec<bool> {
    let n = d.n;
    par_map(d.cells(), |c| {
        if liquid[c] {
            return true;
        }
        if !solid[c] {
            return false;
        }
        let ijk = [c % n[0], (c / n[0]) % n[1], c / (n[0] * n[1])];
        let stride = [1, n[0], n[0] * n[1]];
        (0..3).any(|a| {
            (ijk[a] > 0 && liquid[c - stride[a]]) || (ijk[a] + 1 < n[a] && liquid[c + stride[a]])
        })
    })
}

/// How hard the volume correction pushes: the share of a voxel's extra
/// particles' volume it aims to move out in one step. Tuned on the dam
/// break test: stronger spreads the liquid out past its own volume.
const VOLUME_RATE: f32 = 0.1;
/// Extra share a voxel may hold before it is corrected: with 8 particles a
/// voxel, one more or less is already an eighth, which is just noise.
const VOLUME_SLACK: f32 = 0.25;
/// The most extra share one voxel is corrected for.
const MAX_EXCESS: f32 = 1.0;
/// The same beside a body. A body pressing into the liquid stacks the
/// particles it sweeps up against its face, many times a voxel's share,
/// and a correction capped at [`MAX_EXCESS`] can't spread them out again
/// as fast as they come: the liquid packs ever tighter there and loses
/// its volume (a dropped box sinking in a tank that drains away).
const MAX_EXCESS_BY_BODY: f32 = 8.0;

/// Extra share a voxel at the surface may hold before it is corrected. A
/// surface voxel is full up to its top at one share and its liquid is free
/// to rise, so only a voxel packed to twice what fits is pushed apart; less
/// would stir a calm surface. (Even Particles clears voxels from there on,
/// `flip_reseed.rs`, so this mostly acts without it.)
const SURFACE_SLACK: f32 = 1.0;

/// How many particles each voxel holds.
pub(crate) fn particle_counts(d: &Dims, positions: &[[f32; 3]]) -> Vec<u32> {
    let mut count = vec![0u32; d.cells()];
    for p in positions {
        count[cell_of(d, *p)] += 1;
    }
    count
}

/// The volume correction's outflow targets, m/s: voxels holding more than
/// their share of particles (`count`) aim to push the extra out over
/// several steps; every other voxel aims for none. Deep inside the liquid
/// (every neighbour liquid, solid or a closed wall) that is past
/// [`VOLUME_SLACK`], at the surface past [`SURFACE_SLACK`]. Beside a body a
/// voxel's share is only as large as the `room` the body leaves in it.
/// Solid voxels count too: particles crowd into the sliver of one a body's
/// face cuts through, and only its own target pushes them out of there.
pub(crate) fn volume_targets(
    d: &Dims,
    desc: &FlipDesc,
    count: &[u32],
    (liquid, solid): (&[bool], &[bool]),
    room: impl Fn(usize) -> f32 + Sync,
    h: f32,
) -> Vec<f32> {
    let n = d.n;
    let share = desc.particles_per_cell as f32;
    par_map(d.cells(), |c| {
        if !(liquid[c] || solid[c]) || count[c] == 0 || h <= 0.0 {
            return 0.0;
        }
        let deep = is_deep(n, desc.closed_walls, (liquid, solid), c);
        let slack = if deep { VOLUME_SLACK } else { SURFACE_SLACK };
        let (room, cap) = if beside_solid(n, solid, c) {
            (room(c), MAX_EXCESS_BY_BODY)
        } else {
            (1.0, MAX_EXCESS)
        };
        let excess = count[c] as f32 / share - room * (1.0 + slack);
        VOLUME_RATE * excess.clamp(0.0, cap) * d.dx / h
    })
}

/// Whether voxel `c` of a grid of `n` lies deep inside the liquid: every
/// face neighbour is liquid, solid or a `closed` wall.
fn is_deep(
    n: [usize; 3],
    closed: [bool; 6],
    (liquid, solid): (&[bool], &[bool]),
    c: usize,
) -> bool {
    let ijk = [c % n[0], (c / n[0]) % n[1], c / (n[0] * n[1])];
    let stride = [1, n[0], n[0] * n[1]];
    let filled = |c: usize| liquid[c] || solid[c];
    (0..3).all(|a| {
        let below = if ijk[a] > 0 {
            filled(c - stride[a])
        } else {
            closed[2 * a]
        };
        let above = if ijk[a] + 1 < n[a] {
            filled(c + stride[a])
        } else {
            closed[2 * a + 1]
        };
        below && above
    })
}

/// How far below its share the deep liquid may thin out on average before
/// it is drawn together. Water standing still settles about 4 % below
/// (the particles find room the seeding didn't give them), so less would
/// squeeze a calm pool.
const DEEP_THINNING_SLACK: f32 = 0.05;
/// How hard the deep liquid is drawn together: the share of its missing
/// fill it aims to take back in one step, as [`VOLUME_RATE`] does for an
/// extra one.
const DEEP_THINNING_RATE: f32 = 0.05;
/// The most missing share one voxel is drawn in for.
const MAX_DEFICIT: f32 = 0.5;

/// Adds to every liquid voxel away from bodies an even inflow when the
/// liquid deep inside, away from bodies, holds on average fewer particles
/// a voxel than its share by more than [`DEEP_THINNING_SLACK`]. Bodies
/// moving through the liquid leave voxels behind with fewer particles,
/// and [`volume_targets`] only pushes extra ones out: the liquid swelled
/// round them and rose in its tank. One voxel's count is too noisy to draw
/// it in on its own (a calm pool then squeezes); their mean is not.
pub(crate) fn hold_deep_fill(
    d: &Dims,
    desc: &FlipDesc,
    count: &[u32],
    (liquid, solid): (&[bool], &[bool]),
    h: f32,
    targets: &mut [f32],
) {
    let n = d.n;
    let away = |c: usize| {
        liquid[c] && !beside_solid(n, solid, c) && is_deep(n, desc.closed_walls, (liquid, solid), c)
    };
    let (sum, cells) = (0..d.cells())
        .into_par_iter()
        .filter(|&c| away(c))
        .map(|c| (u64::from(count[c]), 1u64))
        .reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    if cells == 0 || h <= 0.0 || desc.particles_per_cell == 0 {
        return;
    }
    let fill = sum as f32 / cells as f32 / desc.particles_per_cell as f32;
    let missing = 1.0 - DEEP_THINNING_SLACK - fill;
    if missing <= 0.0 {
        return;
    }
    // Only the voxels that thinned out draw particles in, each by what it
    // misses: an even inflow everywhere lowers the pressure all through
    // the liquid and a light box on the floor of a tank stayed down.
    let share = desc.particles_per_cell as f32;
    let scale = d.dx / h;
    for (c, t) in targets.iter_mut().enumerate() {
        let short = 1.0 - DEEP_THINNING_SLACK - count[c] as f32 / share;
        if short > 0.0 && away(c) {
            *t -= DEEP_THINNING_RATE * short.min(MAX_DEFICIT) * scale;
        }
    }
}

/// Whether voxel `c` of a grid of `n` is solid or has a solid face
/// neighbour.
fn beside_solid(n: [usize; 3], solid: &[bool], c: usize) -> bool {
    let ijk = [c % n[0], (c / n[0]) % n[1], c / (n[0] * n[1])];
    let stride = [1, n[0], n[0] * n[1]];
    solid[c]
        || (0..3).any(|a| {
            (ijk[a] > 0 && solid[c - stride[a]]) || (ijk[a] + 1 < n[a] && solid[c + stride[a]])
        })
}

/// Makes the liquid's velocity divergence-free (up to the volume
/// correction's targets): solves for the pressure and takes its gradient
/// off every open face next to liquid. The faces a floater covers keep
/// the velocity it had; the impulse it took is handed back.
pub(crate) fn project_liquid(
    d: &Dims,
    vel: &mut Faces,
    b: &LiquidBoundary,
    iterations: u32,
    tolerance: f32,
) -> Projected {
    enforce_shut(vel, b.open, b.solid_velocity);
    let mut sys = System::new(d, vel, b);
    relax_pockets(&mut sys);
    let (p, taken) = match solve_on_card(d, b, &sys, iterations, tolerance) {
        Some(solved) => solved,
        None => solve_packed(d, &sys, iterations, tolerance),
    };
    subtract_gradient(d, vel, b, &sys.unknown, &p);
    // Folded pressure times density is pressure times the step; times a
    // face's area it is an impulse.
    let area = face_impulse(d.dx, b.density);
    let impulses = (b.floaters.iter())
        .map(|f| f.pull(&p, &sys.unknown).map(|v| v * area))
        .collect();
    let keep = !b.floaters.is_empty() || b.keep;
    Projected {
        iterations: taken,
        impulses,
        pressure: if keep { p } else { Vec::new() },
        unknown: if keep { sys.unknown } else { Vec::new() },
    }
}

/// The pressure per voxel and the iterations, by MIC(0) conjugate
/// gradients over the unknowns only (`flip_packed.rs`).
fn solve_packed(d: &Dims, sys: &System, iterations: u32, tolerance: f32) -> (Vec<f64>, u32) {
    let (packed, cells) = sys.pack();
    let rhs: Vec<f64> = cells.iter().map(|&c| sys.rhs[c as usize]).collect();
    let mut solved = vec![0.0f64; packed.len()];
    let taken = packed.solve(&rhs, &mut solved, iterations, f64::from(tolerance));
    let mut p = vec![0.0f64; d.cells()];
    for (&c, v) in cells.iter().zip(&solved) {
        p[c as usize] = *v;
    }
    (p, taken)
}

/// The same on the graphics card (`flip_gpu_pressure.rs`), when there is
/// one; floaters that give way go in as a low-rank correction. `None`
/// without a card, with too many such floaters, or when one touches a
/// piece of liquid with no air (the matrix alone can't be solved there).
#[cfg(feature = "gpu")]
fn solve_on_card(
    d: &Dims,
    b: &LiquidBoundary,
    sys: &System,
    iterations: u32,
    tolerance: f32,
) -> Option<(Vec<f64>, u32)> {
    use crate::flip_gpu_pressure::{LowRank, MAX_CARD_FLOATERS};
    let card = b.card?;
    let gives_way = |f: &&Floater| f.light.iter().flatten().any(|l| *l != 0.0);
    let floaters: Vec<&Floater> = b.floaters.iter().filter(gives_way).collect();
    if floaters.len() > MAX_CARD_FLOATERS {
        return None;
    }
    if !floaters.is_empty() {
        let (piece, count) = sys.pieces();
        let mut open = vec![false; count];
        for (c, &p) in piece.iter().enumerate() {
            if p != NO_PIECE {
                open[p] |= sys.pins[c];
            }
        }
        let shut = |c: u32| {
            let p = piece[c as usize];
            p != NO_PIECE && !open[p]
        };
        if floaters
            .iter()
            .any(|f| f.rows.iter().any(|(c, _)| shut(*c)))
        {
            return None;
        }
    }
    let low: Vec<LowRank> = floaters
        .iter()
        .map(|f| LowRank {
            rows: (f.rows.iter())
                .filter(|(c, _)| sys.unknown[*c as usize])
                .copied()
                .collect(),
            light: f.light.map(|row| row.map(|l| l * sys.voxel_mass)),
        })
        .collect();
    let rows = crate::flip_gpu_pressure::box_rows(&sys.diag, &sys.link);
    let tolerance = f64::from(tolerance);
    let solve = crate::flip_gpu_pressure::solve_on_card;
    solve(card, d.n, rows, (&sys.rhs, &low), iterations, tolerance)
}

/// Without the `gpu` feature the CPU always solves.
#[cfg(not(feature = "gpu"))]
fn solve_on_card(
    _: &Dims,
    b: &LiquidBoundary,
    _: &System,
    _: u32,
    _: f32,
) -> Option<(Vec<f64>, u32)> {
    let _ = b.card;
    None
}

/// Makes every piece of liquid that touches no air solvable. Its pressure
/// is free up to a constant there, and only a right-hand side summing to
/// zero over it can be met, so the piece loses its mean: a closed box full
/// of liquid, or a pocket the grid sees shut in, such as the thin layer
/// under a body settling on the floor. The one exception is the largest
/// such piece of a closed box with a body that gives way to it: the
/// pressure rises until the body has made room. Beside open air a pocket
/// is shut in only as the grid sees it, and a body's six ways of moving
/// can't make room in many pockets at once (that system has no solution,
/// and the solver blows up trying).
fn relax_pockets(sys: &mut System) {
    let (piece, count) = sys.pieces();
    let mut open = vec![false; count];
    let mut size = vec![0usize; count];
    let mut sum = vec![0.0f64; count];
    for (c, &p) in piece.iter().enumerate() {
        if p != NO_PIECE {
            open[p] |= sys.pins[c];
            size[p] += 1;
            sum[p] += sys.rhs[c];
        }
    }
    let keep = if sys.pinned {
        NO_PIECE
    } else {
        let gives_way = |f: &&Floater| f.light.iter().flatten().any(|l| *l != 0.0);
        let touched = (sys.floaters.iter().filter(gives_way))
            .flat_map(|f| f.rows.iter().map(|(c, _)| piece[*c as usize]))
            .filter(|&p| p != NO_PIECE);
        touched
            .max_by_key(|&p| (size[p], std::cmp::Reverse(p)))
            .unwrap_or(NO_PIECE)
    };
    for (r, &p) in sys.rhs.iter_mut().zip(&piece) {
        if p != NO_PIECE && !open[p] && p != keep {
            *r -= sum[p] / size[p] as f64;
        }
    }
}

/// No piece: a voxel without an unknown.
const NO_PIECE: usize = usize::MAX;

/// An impulse per unit of folded pressure on one face of a grid of `dx`.
pub(crate) fn face_impulse(dx: f32, density: f64) -> f64 {
    density * f64::from(dx) * f64::from(dx)
}

/// Takes the pressure's gradient off the open faces with an unknown on at
/// least one side; air sides get the ghost pressure that puts the
/// surface's own pressure where the surface crosses.
fn subtract_gradient(d: &Dims, vel: &mut Faces, b: &LiquidBoundary, unknown: &[bool], p: &[f64]) {
    let dx = f64::from(d.dx);
    let n = d.n;
    for axis in 0..3 {
        let size = d.face_size(axis);
        let field = &mut vel[axis];
        let changes = par_map(field.len(), |face| {
            if b.open[axis][face] == 0.0 {
                return None;
            }
            let ijk = [
                face % size[0],
                (face / size[0]) % size[1],
                face / (size[0] * size[1]),
            ];
            let cell = |up: bool| -> Option<([usize; 3], usize)> {
                let mut c = ijk;
                if up {
                    (c[axis] < n[axis]).then(|| (c, d.cell(c[0], c[1], c[2])))
                } else {
                    (c[axis] > 0).then(|| {
                        c[axis] -= 1;
                        (c, d.cell(c[0], c[1], c[2]))
                    })
                }
            };
            let (lower, upper) = (cell(false), cell(true));
            let known = |s: Option<([usize; 3], usize)>| s.filter(|&(_, c)| unknown[c]);
            let (pl, pu) = match (known(lower), known(upper)) {
                (Some((_, l)), Some((_, u))) => (p[l], p[u]),
                (Some((lijk, l)), None) => (p[l], ghost(d, b, p, l, lijk, axis, true)?),
                (None, Some((uijk, u))) => (ghost(d, b, p, u, uijk, axis, false)?, p[u]),
                (None, None) => return None,
            };
            let light = b.lightness.map_or(1.0, |l| f64::from(l[axis][face]));
            Some(((pu - pl) / dx * light) as f32)
        });
        for (v, change) in field.iter_mut().zip(changes) {
            if let Some(change) = change {
                *v -= change;
            }
        }
    }
}

/// The pressure just past the liquid voxel `c` across `axis`: the value
/// that, interpolated, gives the surface's pressure where it crosses.
fn ghost(
    d: &Dims,
    b: &LiquidBoundary,
    p: &[f64],
    c: usize,
    ijk: [usize; 3],
    axis: usize,
    up: bool,
) -> Option<f64> {
    match past(d, b, c, ijk, axis, up)? {
        Past::Unknown => None,
        Past::Surface { theta, pressure } => {
            let pc = p[c];
            Some(pc + (f64::from(pressure) - pc) / f64::from(theta))
        }
    }
}

/// What is left of each liquid voxel's weighted outflow after a
/// projection, less its target (for tests: zero once solved).
pub(crate) fn liquid_outflow(d: &Dims, vel: &Faces, b: &LiquidBoundary) -> Vec<f64> {
    (0..d.cells())
        .map(|c| {
            if !b.liquid[c] {
                return 0.0;
            }
            let ijk = [c % d.n[0], (c / d.n[0]) % d.n[1], c / (d.n[0] * d.n[1])];
            outflow(d, vel, b, ijk) - b.target.map_or(0.0, |t| f64::from(t[c]))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows as the card takes them (`flip_gpu_pressure::box_rows`) times
    /// `x`: the diagonal less the links to both sides.
    fn times_rows(n: [usize; 3], rows: &[[f32; 4]], x: &[f64]) -> Vec<f64> {
        let stride = [1, n[0], n[0] * n[1]];
        (0..x.len())
            .map(|c| {
                let ijk = [c % n[0], (c / n[0]) % n[1], c / (n[0] * n[1])];
                let mut sum = f64::from(rows[c][0]) * x[c];
                for a in 0..3 {
                    if ijk[a] + 1 < n[a] {
                        sum -= f64::from(rows[c][a + 1]) * x[c + stride[a]];
                    }
                    if ijk[a] > 0 {
                        sum -= f64::from(rows[c - stride[a]][a + 1]) * x[c - stride[a]];
                    }
                }
                sum
            })
            .collect()
    }

    /// The card's method on the CPU: multigrid-preconditioned conjugate
    /// gradients over the box-wide rows.
    fn multigrid_cg(n: [usize; 3], rows: Vec<[f32; 4]>, b: &[f64]) -> Vec<f64> {
        let mut mg = crate::smoke_multigrid::Multigrid::new(n, rows.clone());
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let mut x = vec![0.0f64; b.len()];
        let mut r = b.to_vec();
        let mut z = vec![0.0f64; b.len()];
        mg.apply(&r, &mut z);
        let mut q = z.clone();
        let mut rz = dot(&r, &z);
        for _ in 0..200 {
            let aq = times_rows(n, &rows, &q);
            let alpha = rz / dot(&q, &aq);
            for c in 0..x.len() {
                x[c] += alpha * q[c];
                r[c] -= alpha * aq[c];
            }
            if dot(&r, &r).sqrt() < 1.0e-9 * dot(b, b).sqrt() {
                break;
            }
            mg.apply(&r, &mut z);
            let next = dot(&r, &z);
            for c in 0..x.len() {
                q[c] = z[c] + next / rz * q[c];
            }
            rz = next;
        }
        x
    }

    /// The card takes a liquid of two densities as the CPU builds it: the
    /// lightness is in the rows, and the card's multigrid method finds the
    /// CPU's pressure in them.
    #[test]
    fn the_cards_method_solves_a_liquid_of_two_densities() {
        let d = Dims {
            n: [6, 8, 5],
            dx: 0.1,
            origin: [0.0; 3],
        };
        let height = |c: usize| (c / 6) % 8;
        let liquid: Vec<bool> = (0..d.cells()).map(|c| height(c) < 6).collect();
        let phi: Vec<f32> = (0..d.cells())
            .map(|c| if liquid[c] { -0.05 } else { 0.05 })
            .collect();
        let rho: Vec<f32> = (0..d.cells())
            .map(|c| if height(c) < 3 { 1000.0 } else { 400.0 })
            .collect();
        let matter = crate::flip_density::CellMatter {
            density: Some(rho),
            ..Default::default()
        };
        let lightness = matter
            .lightness(&d, &liquid, 1000.0)
            .expect("two densities");
        let mut open: Faces = [0, 1, 2].map(|a| vec![1.0f32; d.face_size(a).iter().product()]);
        for axis in 0..3 {
            let s = d.face_size(axis);
            for (f, w) in open[axis].iter_mut().enumerate() {
                let at = [f % s[0], (f / s[0]) % s[1], f / (s[0] * s[1])][axis];
                if at == 0 || at == d.n[axis] {
                    *w = 0.0;
                }
            }
        }
        let zero: Faces = [0, 1, 2].map(|a| vec![0.0f32; d.face_size(a).iter().product()]);
        let mut vel = zero.clone();
        for (i, v) in vel[1].iter_mut().enumerate() {
            *v = -1.0 + 0.01 * (i % 13) as f32;
        }
        let b = LiquidBoundary {
            keep: false,
            liquid: &liquid,
            phi: &phi,
            open: &open,
            solid_velocity: &zero,
            closed: [true; 6],
            surface_pressure: None,
            target: None,
            floaters: &[],
            card: None,
            density: f64::from(crate::flip::WATER_DENSITY),
            lightness: Some(&lightness),
        };
        enforce_shut(&mut vel, b.open, b.solid_velocity);
        let mut sys = System::new(&d, &vel, &b);
        relax_pockets(&mut sys);
        let (cpu, _) = solve_packed(&d, &sys, 500, 1.0e-9);
        let rows = crate::flip_gpu_pressure::box_rows(&sys.diag, &sys.link);
        let card = multigrid_cg(d.n, rows, &sys.rhs);
        let most = cpu.iter().fold(0.0f64, |m, p| m.max(p.abs()));
        let gap = (cpu.iter().zip(&card)).fold(0.0f64, |m, (a, b)| m.max((a - b).abs()));
        // The card's rows are f32.
        assert!(most > 0.0 && gap < 1.0e-4 * most, "gap {gap} of {most}");
    }

    #[test]
    fn a_projection_leaves_no_outflow() {
        let d = Dims {
            n: [6, 7, 5],
            dx: 0.1,
            origin: [0.0; 3],
        };
        let liquid: Vec<bool> = (0..d.cells()).map(|c| (c / 6) % 7 < 4).collect();
        let phi: Vec<f32> = (0..d.cells())
            .map(|c| if liquid[c] { -0.05 } else { 0.05 })
            .collect();
        let mut open: Faces = [0, 1, 2].map(|a| vec![1.0f32; d.face_size(a).iter().product()]);
        for axis in 0..3 {
            let s = d.face_size(axis);
            for (f, w) in open[axis].iter_mut().enumerate() {
                let at = [f % s[0], (f / s[0]) % s[1], f / (s[0] * s[1])][axis];
                if at == 0 || at == d.n[axis] {
                    *w = 0.0;
                }
            }
        }
        // Part-open faces too.
        open[0][7] = 0.5;
        open[2][40] = 0.3;
        let zero: Faces = [0, 1, 2].map(|a| vec![0.0f32; d.face_size(a).iter().product()]);
        let mut vel = zero.clone();
        for (i, v) in vel[1].iter_mut().enumerate() {
            *v = -1.0 + 0.01 * (i % 13) as f32;
        }
        for (i, v) in vel[0].iter_mut().enumerate() {
            *v = 0.3 * ((i * 7 % 11) as f32 / 11.0 - 0.5);
        }
        let b = LiquidBoundary {
            keep: false,
            liquid: &liquid,
            phi: &phi,
            open: &open,
            solid_velocity: &zero,
            closed: [true; 6],
            surface_pressure: None,
            target: None,
            floaters: &[],
            card: None,
            density: f64::from(crate::flip::WATER_DENSITY),
            lightness: None,
        };
        project_liquid(&d, &mut vel, &b, 500, 1.0e-9);
        let worst = liquid_outflow(&d, &vel, &b)
            .iter()
            .fold(0.0f64, |m, v| m.max(v.abs()));
        assert!(worst < 1.0e-4, "{worst}");
    }

    /// A light piston coming down on a column of liquid that has nowhere
    /// to go: the pressure takes all of its momentum, and the solve still
    /// converges with a body much lighter than the liquid.
    #[test]
    fn a_full_column_stops_a_piston() {
        let d = Dims {
            n: [3, 6, 3],
            dx: 0.1,
            origin: [0.0; 3],
        };
        const TOP: usize = 4;
        let liquid: Vec<bool> = (0..d.cells()).map(|c| (c / 3) % 6 < TOP).collect();
        let phi: Vec<f32> = (0..d.cells())
            .map(|c| if liquid[c] { -0.05 } else { 0.05 })
            .collect();
        let mut open: Faces = [0, 1, 2].map(|a| vec![1.0f32; d.face_size(a).iter().product()]);
        let zero: Faces = [0, 1, 2].map(|a| vec![0.0f32; d.face_size(a).iter().product()]);
        let mut solid_velocity = zero.clone();
        let mut rows = Vec::new();
        for axis in 0..3 {
            let s = d.face_size(axis);
            for (f, w) in open[axis].iter_mut().enumerate() {
                let ijk = [f % s[0], (f / s[0]) % s[1], f / (s[0] * s[1])];
                if ijk[axis] == 0 || ijk[axis] == d.n[axis] {
                    *w = 0.0;
                }
                if axis == 1 && ijk[1] == TOP {
                    // The piston's face, coming down at 1 m/s.
                    *w = 0.0;
                    solid_velocity[1][f] = -1.0;
                    let below = d.cell(ijk[0], TOP - 1, ijk[2]) as u32;
                    rows.push((below, [0.0, 1.0, 0.0, 0.0, 0.0, 0.0]));
                }
            }
        }
        rows.sort_by_key(|r| r.0);
        const MASS: f64 = 5.0; // the liquid is 36 kg
        let mut light = [[0.0f64; 6]; 6];
        for (a, row) in light.iter_mut().enumerate().take(3) {
            row[a] = 1.0 / MASS;
        }
        let floaters = [Floater { rows, light }];
        let mut vel = zero.clone();
        let b = LiquidBoundary {
            keep: false,
            liquid: &liquid,
            phi: &phi,
            open: &open,
            solid_velocity: &solid_velocity,
            closed: [true; 6],
            surface_pressure: None,
            target: None,
            floaters: &floaters,
            card: None,
            density: f64::from(crate::flip::WATER_DENSITY),
            lightness: None,
        };
        let done = project_liquid(&d, &mut vel, &b, 500, 1.0e-9);
        assert!(done.iterations < 100, "{}", done.iterations);
        let push = done.impulses[0];
        assert!((push[1] - MASS).abs() < 1.0e-3 * MASS, "{push:?}");
        assert!(push[0].abs() + push[2].abs() < 1.0e-6, "{push:?}");
        // The liquid itself has nowhere to go (the piston's own faces
        // keep the velocity it came with).
        let fastest = (vel.iter().flatten().zip(open.iter().flatten()))
            .filter(|(_, w)| **w > 0.0)
            .fold(0.0f32, |m, (v, _)| m.max(v.abs()));
        assert!(fastest < 1.0e-3, "{fastest}");
    }
}
