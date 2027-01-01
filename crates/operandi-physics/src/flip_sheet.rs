//! Keeping thin liquid sheets whole (after Ando and Tsuruno 2011,
//! "Preserving Fluid Sheets with Adaptive Particle Splitting").
//!
//! A sheet that stretches (a splash crown, a jet fanning out, water
//! sliding off a body) gets thinner than a voxel. Its particles then
//! spread apart in the sheet's plane, the voxels between them count as
//! air, and the sheet tears into droplets long before a real one would.
//! After each step, in thin voxels at the surface (some air beside them,
//! fewer than half their share of particles):
//!
//! * every pair of particles a little more than the usual spacing apart
//!   and moving apart whose midpoint lies in an empty voxel (a hole the grid would take
//!   for air) gets one new particle there, taking the pair's mean
//!   velocity (and velocity gradient);
//! * for each new particle one is dropped where there is one to spare (a
//!   crowded voxel's extras, or one of two bunched-up particles in the
//!   sheet), so the particles move to the gaps and the liquid's amount
//!   stays the same (Ando and Tsuruno add particles and accept the volume
//!   they bring; here a closed tank must keep its volume, so a hole with
//!   nothing to spare stays open).
//!
//! Nothing is random but which crowded particles go (the highest hash of
//! the setup's seed, domain, frame, step and particle id), and pairs are
//! visited in particle order, so resumed runs match straight ones.

use crate::flip::{FlipDesc, FlipFrame};
use crate::flip_apic::Affine;
use crate::flip_grid::cell_of;
use crate::flip_reseed::ReseedTime;
use crate::flip_seed::{PlacedCollider, unit};
use crate::flip_thin::parted;
use crate::smoke_advect::Dims;

/// A pair this many particle spacings apart or more has a gap between
/// them (the spacing is the voxel size over the cube root of the
/// particles per voxel).
const GAP: f32 = 1.5;
/// A pair farther apart than this many spacings is two pieces, not one
/// sheet with a gap: a gap one voxel wide is bridged at 8 particles a
/// voxel (1.75 voxels), a wider one is a real tear.
const REACH: f32 = 3.5;
/// The midpoint is free when no particle is within this many spacings.
const FREE: f32 = 0.7;
/// In a thin voxel, of two particles closer than this many spacings one
/// can move to a gap.
const CLOSE: f32 = 0.5;
/// A hole is bridged only with liquid in at least this many of the eight
/// voxels round it in the sheet's plane: a hole inside a sheet, not its
/// ragged edge or the space between drops of spray.
const HOLE_RIM: usize = 6;
/// A thin voxel holds fewer than this share of its particles.
const THIN_SHARE: f32 = 0.5;
/// Keeps these hashes apart from the other seeding's.
const SHEET_KEY: u64 = 0x0073_6865_6574;

/// The particles of each voxel: `start[c]..start[c + 1]` in `order`.
struct Buckets {
    start: Vec<usize>,
    order: Vec<usize>,
}

fn buckets(d: &Dims, positions: &[[f32; 3]]) -> Buckets {
    let mut start = vec![0usize; d.cells() + 1];
    let cells: Vec<usize> = positions.iter().map(|p| cell_of(d, *p)).collect();
    for &c in &cells {
        start[c + 1] += 1;
    }
    for c in 0..d.cells() {
        start[c + 1] += start[c];
    }
    let mut fill = start.clone();
    let mut order = vec![0; positions.len()];
    for (i, &c) in cells.iter().enumerate() {
        order[fill[c]] = i;
        fill[c] += 1;
    }
    Buckets { start, order }
}

fn ijk_of(d: &Dims, c: usize) -> [usize; 3] {
    [c % d.n[0], (c / d.n[0]) % d.n[1], c / (d.n[0] * d.n[1])]
}

/// The voxels within `r` of `c` along each axis (itself included) inside
/// the grid.
fn around(d: &Dims, c: usize, r: usize) -> impl Iterator<Item = usize> + '_ {
    // x fastest, then y, then z: the order the sheet bridging relies on.
    let ijk = ijk_of(d, c);
    let lo = ijk.map(|v| v.saturating_sub(r));
    let hi = [0, 1, 2].map(|a| (ijk[a] + r).min(d.n[a] - 1));
    (lo[2]..=hi[2]).flat_map(move |k| {
        (lo[1]..=hi[1]).flat_map(move |j| (lo[0]..=hi[0]).map(move |i| d.cell(i, j, k)))
    })
}

/// Whether voxel `c` has air (no particles, no solid) on both sides along
/// some axis: a sheet, or a hole in one, runs across it. Outside the grid
/// counts as air only through an open wall.
fn sheet_like(d: &Dims, closed: [bool; 6], c: usize, air: impl Fn(usize) -> bool) -> bool {
    sheet_axis(d, closed, c, air).is_some()
}

/// The axis across which voxel `c` has air on both sides, if any (see
/// [`sheet_like`]).
fn sheet_axis(d: &Dims, closed: [bool; 6], c: usize, air: impl Fn(usize) -> bool) -> Option<usize> {
    let stride = [1, d.n[0], d.n[0] * d.n[1]];
    let ijk = ijk_of(d, c);
    (0..3).find(|&a| {
        let below = if ijk[a] > 0 {
            air(c - stride[a])
        } else {
            !closed[2 * a]
        };
        let above = if ijk[a] + 1 < d.n[a] {
            air(c + stride[a])
        } else {
            !closed[2 * a + 1]
        };
        below && above
    })
}

/// Thin sheet voxels: some particles, fewer than `THIN_SHARE` of their
/// share, and air on both sides along some axis.
fn thin_cells(desc: &FlipDesc, d: &Dims, b: &Buckets, solid: &[bool]) -> Vec<bool> {
    let thin = (THIN_SHARE * desc.particles_per_cell as f32).ceil() as usize;
    (0..d.cells())
        .map(|c| {
            let n = b.start[c + 1] - b.start[c];
            let air = |m: usize| b.start[m + 1] == b.start[m] && !solid[m];
            n > 0 && n < thin && !solid[c] && sheet_like(d, desc.closed_walls, c, air)
        })
        .collect()
}

/// How many of the eight voxels round `c` in the plane across axis `a`
/// hold liquid.
fn rim(d: &Dims, c: usize, a: usize, wet: impl Fn(usize) -> bool) -> usize {
    let ijk = ijk_of(d, c);
    let (u, v) = ((a + 1) % 3, (a + 2) % 3);
    let mut n = 0;
    for du in -1i64..=1 {
        for dv in -1i64..=1 {
            if du == 0 && dv == 0 {
                continue;
            }
            let mut m = ijk.map(|x| x as i64);
            m[u] += du;
            m[v] += dv;
            if (0..3).all(|k| m[k] >= 0 && m[k] < d.n[k] as i64)
                && wet(d.cell(m[0] as usize, m[1] as usize, m[2] as usize))
            {
                n += 1;
            }
        }
    }
    n
}

fn distance2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]) * (a[k] - b[k])).sum()
}

/// A new particle: where, its velocity and gradient.
type Bridge = ([f32; 3], [f32; 3], Affine);

/// The midpoints of gapped pairs in thin voxels (see the module notes),
/// at most `limit` of them.
fn bridges(
    d: &Dims,
    (spacing, closed): (f32, [bool; 6]),
    particles: &FlipFrame,
    thin: &[bool],
    (b, solid, bodies): (&Buckets, &[bool], &[PlacedCollider]),
    limit: usize,
) -> Vec<Bridge> {
    let (gap2, reach2) = ((GAP * spacing).powi(2), (REACH * spacing).powi(2));
    let free2 = (FREE * spacing).powi(2);
    let pos = &particles.positions;
    let mut added: Vec<Bridge> = Vec::new();
    let mut added_in: Vec<Vec<usize>> = vec![Vec::new(); d.cells()];
    let reach = (REACH * spacing / d.dx).ceil() as usize;
    let near = |c: usize, r: usize| {
        around(d, c, r).flat_map(|m| b.order[b.start[m]..b.start[m + 1]].iter())
    };
    for (i, &p) in pos.iter().enumerate() {
        let c = cell_of(d, p);
        if !thin[c] {
            continue;
        }
        for &j in near(c, reach) {
            if j <= i || added.len() >= limit {
                continue;
            }
            let q = pos[j];
            let dd = distance2(p, q);
            if dd < gap2 || dd > reach2 {
                continue;
            }
            // Only a gap that is opening: the pair moves apart (a sheet
            // being stretched), not two drops at rest side by side.
            let (vi, vj) = (particles.velocities[i], particles.velocities[j]);
            let opening: f32 = (0..3).map(|a| (q[a] - p[a]) * (vj[a] - vi[a])).sum();
            if opening <= 0.0 {
                continue;
            }
            let m = [0, 1, 2].map(|a| 0.5 * (p[a] + q[a]));
            let mc = cell_of(d, m);
            let crowded = near(mc, 1).any(|&k| distance2(pos[k], m) < free2)
                || around(d, mc, 1).any(|x| {
                    added_in[x]
                        .iter()
                        .any(|&k| distance2(added[k].0, m) < free2)
                });
            // Only a midpoint in an empty voxel bridges a hole the grid
            // would see as air.
            let empty = b.start[mc + 1] == b.start[mc] && added_in[mc].is_empty();
            // Air counting the new particles too: a run of holes filled
            // side by side would close a voxel in, and reseeding would
            // then top it up as inside liquid.
            let air =
                |x: usize| b.start[x + 1] == b.start[x] && !solid[x] && added_in[x].is_empty();
            let hole = empty
                && sheet_axis(d, closed, mc, air)
                    .is_some_and(|a| rim(d, mc, a, |x| !air(x) && !solid[x]) >= HOLE_RIM);
            if !hole || crowded || solid[mc] || bodies.iter().any(|body| body.blocks(m)) {
                continue;
            }
            // Liquid on the two sides of a thin wall is no sheet.
            if parted(bodies, p, q) {
                continue;
            }
            let v =
                [0, 1, 2].map(|a| 0.5 * (particles.velocities[i][a] + particles.velocities[j][a]));
            let affine = match (particles.affine.get(i), particles.affine.get(j)) {
                (Some(x), Some(y)) => std::array::from_fn(|k| 0.5 * (x[k] + y[k])),
                _ => [0.0; 9],
            };
            added_in[mc].push(added.len());
            added.push((m, v, affine));
        }
    }
    added
}

/// The particles that can go to pay for the new ones: the extras of
/// crowded voxels (more than their share), and in thin voxels one of each
/// pair closer than `CLOSE` spacings (bunched up within the sheet).
fn spare(
    desc: &FlipDesc,
    d: &Dims,
    spacing: f32,
    particles: &FlipFrame,
    (b, thin): (&Buckets, &[bool]),
) -> Vec<usize> {
    let ppc = desc.particles_per_cell as usize;
    let close2 = (CLOSE * spacing).powi(2);
    let pos = &particles.positions;
    let mut out = Vec::new();
    for (c, &is_thin) in thin.iter().enumerate() {
        let members = &b.order[b.start[c]..b.start[c + 1]];
        if members.len() > ppc {
            out.extend(members.iter().skip(ppc));
        } else if is_thin {
            out.extend(members.iter().filter(|&&i| {
                around(d, c, 1).any(|m| {
                    b.order[b.start[m]..b.start[m + 1]]
                        .iter()
                        .any(|&j| j < i && distance2(pos[i], pos[j]) < close2)
                })
            }));
        }
    }
    out
}

/// Drops up to `n` of the `spare` particles, highest hash first; how many
/// it dropped.
fn drop_spare(
    desc: &FlipDesc,
    time: &ReseedTime,
    particles: &mut FlipFrame,
    spare: &[usize],
    n: usize,
) -> usize {
    if spare.is_empty() || n == 0 {
        return 0;
    }
    let keys = [
        SHEET_KEY,
        time.seed,
        desc.id.0,
        time.frame as u64,
        u64::from(time.step),
    ];
    let mut ranked: Vec<(f32, usize)> = spare
        .iter()
        .map(|&i| {
            let id = particles.ids[i];
            (unit(&[keys[0], keys[1], keys[2], keys[3], keys[4], id]), i)
        })
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut keep = vec![true; particles.len()];
    let dropped = ranked.len().min(n);
    for &(_, i) in &ranked[..dropped] {
        keep[i] = false;
    }
    particles.retain(&keep);
    dropped
}

/// Bridges the gaps of thin sheets (see the module notes).
pub(crate) fn keep_sheets(
    desc: &FlipDesc,
    d: &Dims,
    time: &ReseedTime,
    particles: &mut FlipFrame,
    solid: &[bool],
    bodies: &[PlacedCollider],
) {
    let ppc = desc.particles_per_cell.max(1);
    let spacing = d.dx / (ppc as f32).cbrt();
    let b = buckets(d, &particles.positions);
    let thin = thin_cells(desc, d, &b, solid);
    if !thin.iter().any(|&t| t) {
        return;
    }
    let room = (desc.max_particles as usize).saturating_sub(particles.len());
    let new = bridges(
        d,
        (spacing, desc.closed_walls),
        particles,
        &thin,
        (&b, solid, bodies),
        room,
    );
    if new.is_empty() {
        return;
    }
    // Each new one is paid for by a spare one: the particles move to the
    // holes and the liquid's amount stays the same.
    let spare = spare(desc, d, spacing, particles, (&b, &thin));
    let dropped = drop_spare(desc, time, particles, &spare, new.len());
    let take = new.len().min(dropped);
    let apic = !particles.affine.is_empty() || desc.transfer == crate::flip::FlipTransfer::Apic;
    if apic {
        particles.affine.resize(particles.len(), [0.0; 9]);
    }
    let first = particles.len();
    for &(p, v, a) in &new[..take] {
        particles.push(p, v, desc.rest.as_ref());
        if apic && let Some(last) = particles.affine.last_mut() {
            *last = a;
        }
    }
    crate::flip_values::adopt(d, particles, first);
}
