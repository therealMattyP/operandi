//! Tension between two parts of one liquid (B6 of the node plan): oil on
//! water, the wax of a lava lamp, a light dye in heavy water. Where
//! particles of different `density` values (flip_density.rs) meet, a
//! liquid's Interface Tension (N/m) pulls the border between them smooth
//! and round, as surface tension does at the liquid's surface with the
//! air: drops of one part merge, fingers of one in the other pull back,
//! and the parts settle with one clean line between them.
//!
//! The border is a level set of its own, made like the liquid's surface
//! (`flip_level.rs`) from the particles of the heavier part, and its
//! curvature is the surface's (`flip_curvature.rs`). The pressure jumps
//! by σκ across it, higher inside a bulge, as Kang, Fedkiw and Liu's
//! ghost fluid method has it ("A Boundary Condition Capturing Method for
//! Multiphase Incompressible Flow", 2000). The jump is known before the
//! pressure is solved, so it goes into the velocity of each face the
//! border cuts, and the projection then solves for the rest of the
//! pressure as before: on the processor or the graphics card alike.
//!
//! The parts are the particles above and below the middle of the
//! lightest and heaviest density; with three or more densities, the
//! tension acts where the heavier half meets the lighter half only.
//! *Provisional*, our own design (PHYS-Q73).

use crate::flip::{FlipDesc, FlipFrame};
use crate::flip_curvature::curvature;
use crate::flip_grid::{Faces, cell_of};
use crate::flip_level::liquid_level_on;
use crate::smoke_advect::Dims;

/// What the border's push needs besides the velocity: the liquid voxels
/// and, where parts differ in density, the faces' lightness
/// (flip_density.rs).
pub(crate) struct Border<'a> {
    pub liquid: &'a [bool],
    pub lightness: Option<&'a Faces>,
    /// The step's length, seconds.
    pub h: f32,
}

/// Pushes the faces the border between the heavier particles and the
/// lighter ones (`rho`, per particle) cuts by the pressure jump the interface tension makes
/// there, in the projection's folded units (pressure × step / the
/// liquid's density).
pub(crate) fn push_border(
    d: &Dims,
    desc: &FlipDesc,
    (particles, rho): (&FlipFrame, &[f32]),
    border: &Border,
    vel: &mut Faces,
) {
    if desc.interface_tension <= 0.0 {
        return;
    }
    let Some(heavy) = heavier(rho) else {
        return;
    };
    let phi = border_level(d, desc, particles, &heavy, border.liquid);
    let kappa = curvature(d, &phi);
    let scale = desc.interface_tension * border.h / desc.density / d.dx;
    for (axis, faces) in vel.iter_mut().enumerate() {
        let size = d.face_size(axis);
        for (face, u) in faces.iter_mut().enumerate() {
            let ijk = [
                face % size[0],
                (face / size[0]) % size[1],
                face / (size[0] * size[1]),
            ];
            if ijk[axis] == 0 || ijk[axis] >= d.n[axis] {
                continue;
            }
            let hi = d.cell(ijk[0], ijk[1], ijk[2]);
            let mut lo = ijk;
            lo[axis] -= 1;
            let lo = d.cell(lo[0], lo[1], lo[2]);
            if !(border.liquid[lo] && border.liquid[hi]) {
                continue;
            }
            let (a, b) = (phi[lo], phi[hi]);
            if (a < 0.0) == (b < 0.0) {
                continue;
            }
            // Where the border crosses the face's line, from `lo`.
            let theta = (a / (a - b)).clamp(0.0, 1.0);
            let k = kappa[lo] * (1.0 - theta) + kappa[hi] * theta;
            let light = border.lightness.map_or(1.0, |l| l[axis][face]);
            // The pressure inside the heavier part is σκ higher. Seen from
            // inside, the pressure past the border is the outside's plus
            // that jump (the ghost fluid), so a face from inside (`lo`)
            // out loses what the jump would push it on by.
            let side = if a < 0.0 { -1.0 } else { 1.0 };
            *u += side * light * k * scale;
        }
    }
}

/// The border's level set (metres, negative in the heavier part), from
/// the heavier particles in the liquid's voxels.
fn border_level(
    d: &Dims,
    desc: &FlipDesc,
    particles: &FlipFrame,
    heavy: &[bool],
    liquid: &[bool],
) -> Vec<f32> {
    let positions: Vec<[f32; 3]> = (particles.positions.iter().zip(heavy))
        .filter(|(_, h)| **h)
        .map(|(p, _)| *p)
        .collect();
    let mut occupied = vec![false; d.cells()];
    for p in &positions {
        let c = cell_of(d, *p);
        occupied[c] = liquid[c];
    }
    liquid_level_on(d, (&positions, None), &occupied, desc.closed_walls, None).phi
}

/// Per particle, whether its density is above the middle of the lightest
/// and heaviest; `None` when they all weigh the same.
fn heavier(rho: &[f32]) -> Option<Vec<bool>> {
    let (lo, hi) = rho
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), &r| (l.min(r), h.max(r)));
    (hi > lo).then(|| {
        let middle = 0.5 * (lo + hi);
        rho.iter().map(|&r| r > middle).collect()
    })
}

/// A drift is at most this share of a voxel a step, however light or
/// heavy a particle is.
const MOST_DRIFT: f32 = 0.5;

/// What the particles drift through: the voxels' mean densities
/// (flip_density.rs), the ones they may drift into (liquid, not solid)
/// and gravity.
pub(crate) struct Mix<'a> {
    pub density: &'a [f32],
    pub open: &'a [bool],
    pub gravity: [f32; 3],
    /// The step's length, seconds.
    pub h: f32,
}

/// Unmixes the liquid by its Separation: a lighter particle in a voxel
/// trades places with a heavier one in the voxel above it (against
/// gravity), at the rate of a mixture model's slip, τ (ρ_heavy −
/// ρ_light) / ρ_mix g (Manninen, Taivassalo and Kallio, "On the mixture
/// model for multiphase flow", 1996). Trading places keeps every voxel's
/// count, so the liquid neither crowds nor thins where its parts sort
/// (moving the particles alone packed the layers until reseeding thinned
/// them). Velocities stay with the particles. Only liquid, non-solid
/// voxels trade; each particle at most once a step.
pub(crate) fn separate(
    d: &Dims,
    desc: &FlipDesc,
    (particles, rho): (&mut FlipFrame, &[f32]),
    mix: &Mix,
) {
    if desc.separation <= 0.0 || rho.len() != particles.positions.len() {
        return;
    }
    let Some((axis, up)) = upward(mix.gravity) else {
        return;
    };
    let pull = (mix.gravity[0].powi(2) + mix.gravity[1].powi(2) + mix.gravity[2].powi(2)).sqrt();
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); d.cells()];
    for (i, p) in particles.positions.iter().enumerate() {
        let c = cell_of(d, *p);
        if mix.open[c] {
            members[c].push(i);
        }
    }
    let mut traded = vec![false; rho.len()];
    for c in 0..d.cells() {
        let Some(u) = above(d, c, axis, up) else {
            continue;
        };
        if !mix.open[u] || members[c].is_empty() || members[u].is_empty() {
            continue;
        }
        let around = 0.5 * (mix.density[c] + mix.density[u]);
        if around <= 0.0 {
            continue;
        }
        let mut light = members[c].clone();
        light.sort_by(|&a, &b| rho[a].total_cmp(&rho[b]));
        let mut heavy = members[u].clone();
        heavy.sort_by(|&a, &b| rho[b].total_cmp(&rho[a]));
        for (&l, &h) in light.iter().zip(&heavy) {
            if rho[l] >= rho[h] {
                break;
            }
            if traded[l] || traded[h] {
                continue;
            }
            let slip = desc.separation * (rho[h] - rho[l]) / around * pull;
            let share = (slip * mix.h / d.dx).min(MOST_DRIFT);
            if chance(particles.ids[l], particles.ids[h], particles.positions[l]) >= share {
                continue;
            }
            particles.positions.swap(l, h);
            // The particles keep their own places in the lists: only
            // where they are trades.
            traded[l] = true;
            traded[h] = true;
        }
    }
}

/// The axis gravity pulls along most and the step against it, `None`
/// without gravity.
fn upward(g: [f32; 3]) -> Option<(usize, isize)> {
    let axis = (0..3).max_by(|&a, &b| g[a].abs().total_cmp(&g[b].abs()))?;
    (g[axis] != 0.0).then(|| (axis, if g[axis] < 0.0 { 1 } else { -1 }))
}

/// The voxel next to `c` along `axis` by `step`, inside the grid.
fn above(d: &Dims, c: usize, axis: usize, step: isize) -> Option<usize> {
    let mut ijk = d.ijk(c);
    let to = ijk[axis] as isize + step;
    if to < 0 || to >= d.n[axis] as isize {
        return None;
    }
    ijk[axis] = to as usize;
    Some(d.cell(ijk[0], ijk[1], ijk[2]))
}

/// A number from 0 to 1 that two particles' ids and one's place pick,
/// the same on every run.
fn chance(a: u64, b: u64, at: [f32; 3]) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ b.rotate_left(29)
        ^ u64::from(at[0].to_bits()) << 32
        ^ u64::from(at[1].to_bits())
        ^ u64::from(at[2].to_bits()).rotate_left(17);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    (x >> 40) as f32 / (1u64 << 24) as f32
}
