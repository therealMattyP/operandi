//! Narrow-band FLIP (Ferstl, Ando, Wojtan, Westermann and Thuerey 2016,
//! "Narrow Band FLIP for Liquid Simulations"): particles only in a band
//! [`FlipDesc::narrow_band`] voxels deep under the surface, where the
//! detail is; the liquid deeper down is kept on the grid, which carries it
//! well enough on its own and costs far less than eight particles a voxel.
//!
//! The deep liquid is state like the particles ([`InteriorCell`]: which
//! voxels, how deep, and the velocity on their lower faces). Each step:
//!
//! 1. the deep voxels' face velocities fill in the faces no particle
//!    reached, and the deep voxels count as liquid;
//! 2. after the particles moved, the liquid under the surface layer is
//!    carried along the grid's velocity (semi-Lagrangian: each voxel
//!    centre looks back along the flow) and joined with the voxels now
//!    holding particles; single empty voxels left between the two are
//!    closed;
//! 3. every liquid voxel's depth under the surface is counted, voxel by
//!    voxel from the surface in;
//! 4. particles deeper than the band are dropped, and band voxels that
//!    came up from the deep (the surface sank) are seeded with particles
//!    taking the grid's velocity;
//! 5. the voxels past the band's floor are stored as the new deep
//!    liquid, with the grid's velocity.
//!
//! The band and the deep region each drift a little in volume, so the
//! domain keeps what it should hold ([`FlipFrame::band_volume`]): seeding
//! adds no more than it is short of that, and the pressure solve gets an
//! even outflow target that steers the rest back (`flip_world.rs`).
//!
//! Nothing random is carried between steps (seeding hashes the frame,
//! step and voxel), so resumed runs match straight ones.

use std::collections::VecDeque;

use crate::flip::{FlipDesc, FlipFrame, FlipTransfer, InteriorCell};
use crate::flip_apic::affine_at;
use crate::flip_grid::{Faces, Transfer, cell_of, grid_point, velocity_at};
use crate::flip_reseed::ReseedTime;
use crate::flip_seed::{PlacedCollider, unit};
use crate::smoke_advect::{Dims, Field, par_map, sample};

/// Keeps these hashes apart from the other seeding's.
const BAND_KEY: u64 = 0x6261_6e64;
/// A band voxel with fewer than this share of its particles is topped up
/// to it (a voxel with none gets its full share).
const LOW_SHARE: f32 = 0.25;
/// The level set the liquid under the surface layer is carried with is
/// this far out, in voxels, past it.
const OUTSIDE: f32 = 1.0;

/// The deep liquid laid out on the grid.
pub(crate) struct Interior {
    pub vel: Faces,
    pub known: [Vec<bool>; 3],
    pub liquid: Vec<bool>,
}

fn ijk_of(d: &Dims, c: usize) -> [usize; 3] {
    [c % d.n[0], (c / d.n[0]) % d.n[1], c / (d.n[0] * d.n[1])]
}

fn face_index(d: &Dims, axis: usize, ijk: [usize; 3]) -> usize {
    let s = d.face_size(axis);
    ijk[0] + s[0] * (ijk[1] + s[1] * ijk[2])
}

/// The stored deep liquid as grid fields.
pub(crate) fn unpack(d: &Dims, interior: &[InteriorCell]) -> Interior {
    let mut vel: Faces = [0, 1, 2].map(|a| vec![0.0f32; d.face_size(a).iter().product()]);
    let mut known = [0, 1, 2].map(|a| vec![false; vel[a].len()]);
    let mut liquid = vec![false; d.cells()];
    for cell in interior {
        let c = cell.cell as usize;
        if c >= d.cells() {
            continue;
        }
        let ijk = ijk_of(d, c);
        for a in 0..3 {
            let f = face_index(d, a, ijk);
            vel[a][f] = cell.velocity[a];
            known[a][f] = true;
        }
        liquid[c] = true;
    }
    Interior { vel, known, liquid }
}

/// Faces no particle reached take the deep liquid's velocity.
pub(crate) fn merge(transfer: &mut Transfer, interior: &Interior) {
    for a in 0..3 {
        for (f, known) in transfer.known[a].iter_mut().enumerate() {
            if !*known && interior.known[a][f] {
                transfer.vel[a][f] = interior.vel[a][f];
                *known = true;
            }
        }
    }
}

/// Where the liquid under the surface layer is after a step of `h`
/// seconds along `vel`. The surface layer itself is left to the particles
/// (carrying it too would keep every voxel a splash left liquid for good).
fn carried(d: &Dims, closed: [bool; 6], h: f32, s: &BandStep) -> Vec<bool> {
    let depth = depths(d, closed, s.start, s.solid);
    let phi: Vec<f32> = depth
        .iter()
        .map(|&dep| {
            if dep >= 2 {
                -(f32::from(dep) - 1.0) * d.dx
            } else {
                OUTSIDE * d.dx
            }
        })
        .collect();
    let field = Field {
        data: &phi,
        size: d.n,
        offset: [0.5; 3],
    };
    par_map(d.cells(), |c| {
        let ijk = ijk_of(d, c);
        let g = [0, 1, 2].map(|a| ijk[a] as f32 + 0.5);
        let v = crate::flip_grid::velocity_at(d, s.vel, g);
        let back = [0, 1, 2].map(|a| g[a] - h * v[a] / d.dx);
        sample(&field, back) < 0.0
    })
}

/// Fills the voxels left empty between the band and the deep liquid (the
/// two move separately, so a voxel can fall between them): an empty voxel
/// beside deep liquid with liquid, a body or a closed wall on all six
/// sides is liquid. One pass: only single-voxel gaps, which is what a step
/// opens.
fn close_gaps(d: &Dims, closed: [bool; 6], liquid: &mut [bool], deep: &[bool], solid: &[bool]) {
    let stride = [1, d.n[0], d.n[0] * d.n[1]];
    let gaps: Vec<usize> = (0..d.cells())
        .filter(|&c| {
            if liquid[c] || solid[c] {
                return false;
            }
            let ijk = ijk_of(d, c);
            let mut beside_deep = false;
            let enclosed = (0..3).all(|a| {
                [false, true].iter().all(|&up| {
                    let beyond = if up {
                        ijk[a] + 1 >= d.n[a]
                    } else {
                        ijk[a] == 0
                    };
                    if beyond {
                        return closed[2 * a + usize::from(up)];
                    }
                    let m = if up { c + stride[a] } else { c - stride[a] };
                    beside_deep |= deep[m];
                    liquid[m] || solid[m]
                })
            });
            enclosed && beside_deep
        })
        .collect();
    for c in gaps {
        liquid[c] = true;
    }
}

/// Each liquid voxel's depth under the surface in voxels (1 at the
/// surface), counted from every liquid voxel beside air or an open wall;
/// liquid the surface doesn't reach (a full closed box) is `u16::MAX`.
pub(crate) fn depths(d: &Dims, closed: [bool; 6], liquid: &[bool], solid: &[bool]) -> Vec<u16> {
    let mut depth = vec![0u16; d.cells()];
    let stride = [1, d.n[0], d.n[0] * d.n[1]];
    let mut queue = VecDeque::new();
    for c in 0..d.cells() {
        if !liquid[c] {
            continue;
        }
        let ijk = ijk_of(d, c);
        let open = (0..3).any(|a| {
            let below = if ijk[a] > 0 {
                let m = c - stride[a];
                !liquid[m] && !solid[m]
            } else {
                !closed[2 * a]
            };
            let above = if ijk[a] + 1 < d.n[a] {
                let m = c + stride[a];
                !liquid[m] && !solid[m]
            } else {
                !closed[2 * a + 1]
            };
            below || above
        });
        if open {
            depth[c] = 1;
            queue.push_back(c);
        }
    }
    while let Some(c) = queue.pop_front() {
        let ijk = ijk_of(d, c);
        for a in 0..3 {
            for (ok, m) in [
                (ijk[a] > 0, c.wrapping_sub(stride[a])),
                (ijk[a] + 1 < d.n[a], c + stride[a]),
            ] {
                if ok && liquid[m] && depth[m] == 0 {
                    depth[m] = depth[c].saturating_add(1);
                    queue.push_back(m);
                }
            }
        }
    }
    for (dep, &l) in depth.iter_mut().zip(liquid) {
        if l && *dep == 0 {
            *dep = u16::MAX;
        }
    }
    depth
}

/// What the band update needs besides the particles.
pub(crate) struct BandStep<'a> {
    pub h: f32,
    pub time: &'a ReseedTime,
    /// The grid velocity after the projection, extended into the air.
    pub vel: &'a Faces,
    /// The liquid voxels at the step's start (holding particles or deep).
    pub start: &'a [bool],
    pub solid: &'a [bool],
    pub bodies: &'a [PlacedCollider<'a>],
}

/// Steps 2 to 5 of the module notes.
pub(crate) fn update_band(
    desc: &FlipDesc,
    d: &Dims,
    particles: &mut FlipFrame,
    before: &Interior,
    s: &BandStep,
) {
    let band = desc.narrow_band.min(u32::from(u16::MAX - 1)) as u16;
    let mut occupied = vec![0u32; d.cells()];
    for p in &particles.positions {
        occupied[cell_of(d, *p)] += 1;
    }
    let deep = carried(d, desc.closed_walls, s.h, s);
    let mut liquid: Vec<bool> = (0..d.cells())
        .map(|c| !s.solid[c] && (occupied[c] > 0 || deep[c]))
        .collect();
    close_gaps(d, desc.closed_walls, &mut liquid, &deep, s.solid);
    let depth = depths(d, desc.closed_walls, &liquid, s.solid);
    let keep: Vec<bool> = particles
        .positions
        .iter()
        .map(|p| depth[cell_of(d, *p)] <= band)
        .collect();
    if keep.iter().any(|k| !k) {
        particles.retain(&keep);
    }
    particles.interior = (0..d.cells())
        .filter(|&c| liquid[c] && depth[c] > band)
        .map(|c| {
            let ijk = ijk_of(d, c);
            InteriorCell {
                cell: c as u32,
                depth: depth[c],
                velocity: [0, 1, 2].map(|a| s.vel[a][face_index(d, a, ijk)]),
            }
        })
        .collect();
    let first = particles.len();
    seed_band(desc, d, particles, (&occupied, &before.liquid), &depth, s);
    crate::flip_values::adopt(d, particles, first);
}

/// Seeds the band voxels below the surface layer that ran low (to a
/// quarter share) or came up from the deep (to a full share).
fn seed_band(
    desc: &FlipDesc,
    d: &Dims,
    particles: &mut FlipFrame,
    (occupied, was_deep): (&[u32], &[bool]),
    depth: &[u16],
    s: &BandStep,
) {
    let band = desc.narrow_band.min(u32::from(u16::MAX - 1)) as u16;
    let ppc = desc.particles_per_cell;
    let low = ((LOW_SHARE * ppc as f32).ceil() as u32).max(1);
    // Seeding adds liquid: no more than the domain is short of what it
    // should hold (`FlipFrame::band_volume`), so the band's volume can't
    // creep up through it.
    let short = particles.band_volume - particles.volume();
    let budget = if particles.band_volume > 0.0 {
        (short / f64::from(particles.particle_volume).max(f64::MIN_POSITIVE)).max(0.0) as usize
    } else {
        usize::MAX
    };
    let cap = (desc.max_particles as usize).min(particles.len().saturating_add(budget));
    let apic = desc.transfer == FlipTransfer::Apic;
    if apic {
        particles.affine.resize(particles.len(), [0.0; 9]);
    }
    let keys = [
        BAND_KEY,
        s.time.seed,
        desc.id.0,
        s.time.frame as u64,
        u64::from(s.time.step),
    ];
    for c in 0..d.cells() {
        let (n, dep) = (occupied[c], depth[c]);
        // A voxel that came up from the deep is liquid all through; one
        // the particles left gets topped up a little.
        let want = if was_deep[c] { ppc } else { low };
        if dep < 2 || dep > band || n >= want {
            continue;
        }
        let ijk = ijk_of(d, c);
        for k in 0..u64::from(want - n) {
            if particles.len() >= cap {
                return;
            }
            let r = |a: u64| unit(&[keys[0], keys[1], keys[2], keys[3], keys[4], c as u64, k, a]);
            let p = [0, 1, 2].map(|a| d.origin[a] + (ijk[a] as f32 + r(a as u64)) * d.dx);
            if s.bodies.iter().any(|b| b.blocks(p)) {
                continue;
            }
            let g = grid_point(d, p);
            if apic {
                let (v, a) = (velocity_at(d, s.vel, g), affine_at(d, s.vel, g));
                particles.push(p, v, desc.rest.as_ref());
                if let Some(last) = particles.affine.last_mut() {
                    *last = a;
                }
            } else {
                particles.push(p, velocity_at(d, s.vel, g), desc.rest.as_ref());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_counts_in_from_the_surface() {
        // A 1×1×6 column of liquid in a 1×1×8 grid, closed everywhere: the
        // top liquid voxel is 1 deep, the bottom one 6.
        let d = Dims {
            n: [1, 1, 8],
            dx: 1.0,
            origin: [0.0; 3],
        };
        let liquid: Vec<bool> = (0..8).map(|k| k < 6).collect();
        let depth = depths(&d, [true; 6], &liquid, &[false; 8]);
        assert_eq!(&depth[..7], &[6, 5, 4, 3, 2, 1, 0]);
        // Full to the lid: no surface.
        let full = depths(&d, [true; 6], &[true; 8], &[false; 8]);
        assert!(full.iter().all(|&v| v == u16::MAX));
    }
}
