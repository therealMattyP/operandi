//! Liquid that takes other elements in (plan section 10, PHYS-Q51): a
//! liquid with a [`FlipTake`] turns the particles or material points
//! whose value is above 0 at the end of the frame before into liquid
//! particles, where they are and moving as they move, and fills the
//! inside of a closed cloth with liquid when any of its points has the
//! value above 0: in the voxels that hold no liquid yet, moving as the
//! cloth moves on average. A water balloon: a rule sets the value on the
//! skin on the frame it pops and tears it, and the water inside starts
//! in the balloon's shape, moving with it.
//!
//! The stepper gathers what each liquid takes ([`gather`]) before
//! anything of the frame moves, as emitting from elements does
//! (particle_world/element_emit.rs); the liquid takes it in at the first
//! step of the frame. The elements themselves stay: a rule removes them
//! (`remove`). A torn cloth isn't closed any more and fills nothing.
//!
//! Names and the timing are Operandi's own design (PHYS-Q51).

use crate::cloth::{ClothDesc, ClothFrame};
use crate::flip::{FlipDesc, FlipFrame, FlipTake, is_closed};
use crate::flip_seed::{fill_inside, in_domain};
use crate::mpm::MpmFrame;
use crate::particles::ParticleFrame;
use crate::rules::RuleTarget;
use crate::setup::{SimSetup, Vec3};
use crate::smoke_advect::Dims;
use crate::values::Values;

/// Mixed into a frame's seed so each frame's fill is jittered anew.
const TAKE_SALT: u64 = 0x9e6c_63d0_676a_9a99;

/// What one liquid takes in at the first step of a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Taken {
    /// Particles and material points: where each is and how it moves.
    pub points: Vec<(Vec3, Vec3)>,
    /// Closed cloths: their triangles (world space) and mean velocity.
    pub hulls: Vec<(Vec<[Vec3; 3]>, Vec3)>,
}

impl Taken {
    pub fn is_empty(&self) -> bool {
        self.points.is_empty() && self.hulls.is_empty()
    }
}

/// The lists a liquid takes from, as the frame before left them.
#[derive(Clone, Copy)]
pub(crate) struct Sources<'a> {
    pub particles: &'a [ParticleFrame],
    pub cloths: &'a [ClothFrame],
    pub mpms: &'a [MpmFrame],
    pub setup: &'a SimSetup,
}

/// What each of `liquids` (in their order) takes in this frame.
pub(crate) fn gather<'a>(
    liquids: impl Iterator<Item = &'a FlipDesc>,
    sources: Sources,
) -> Vec<Taken> {
    liquids
        .map(|desc| {
            let mut taken = Taken::default();
            for take in &desc.takes {
                add(&mut taken, take, sources);
            }
            taken
        })
        .collect()
}

fn add(out: &mut Taken, take: &FlipTake, s: Sources) {
    match take.from {
        RuleTarget::Particles(id) => {
            if let Some(p) = s.particles.iter().find(|p| p.system == id) {
                points(out, (&p.positions, &p.velocities), &p.values, &take.value);
            }
        }
        RuleTarget::Material(id) => {
            if let Some(m) = s.mpms.iter().find(|m| m.mpm == id) {
                points(out, (&m.positions, &m.velocities), &m.values, &take.value);
            }
        }
        RuleTarget::Cloth(id) => {
            let desc = s.setup.cloths.iter().find(|c| c.id == id);
            let frame = s.cloths.iter().find(|c| c.cloth == id);
            if let (Some(desc), Some(frame)) = (desc, frame) {
                hull(out, desc, frame, &take.value);
            }
        }
        // Validation turns down everything else.
        _ => {}
    }
}

/// The points whose value `name` is above 0.
fn points(out: &mut Taken, (at, moving): (&[Vec3], &[Vec3]), values: &Values, name: &str) {
    let Some(trigger) = values.get(name) else {
        return;
    };
    let n = at.len().min(moving.len()).min(trigger.len());
    // `> 0` also skips a value that isn't a number.
    out.points.extend(
        (0..n)
            .filter(|&i| trigger[i] > 0.0)
            .map(|i| (at[i], moving[i])),
    );
}

/// A whole, untorn, closed cloth with value `name` above 0 on any point.
fn hull(out: &mut Taken, desc: &ClothDesc, c: &ClothFrame, name: &str) {
    let Some(trigger) = c.values.get(name) else {
        return;
    };
    if !trigger.iter().any(|&v| v > 0.0) || !c.torn.is_empty() {
        return;
    }
    let removed = c.removed();
    let gone = |i: u32| removed.get(i as usize).copied().unwrap_or(false);
    let corner = |i: u32| c.positions.get(i as usize).copied();
    let mut triangles = Vec::with_capacity(desc.triangles.len());
    for t in &desc.triangles {
        if t.iter().any(|&i| gone(i)) {
            continue;
        }
        let (Some(a), Some(b), Some(d)) = (corner(t[0]), corner(t[1]), corner(t[2])) else {
            return;
        };
        triangles.push([a, b, d]);
    }
    if triangles.is_empty() || !is_closed(&triangles) {
        return;
    }
    let n = c.velocities.len().max(1) as f32;
    let velocity = [0, 1, 2].map(|a| c.velocities.iter().map(|v| v[a]).sum::<f32>() / n);
    out.hulls.push((triangles, velocity));
}

/// The voxel of grid `d` that holds `p`, if any.
fn cell_of(d: &Dims, p: Vec3) -> Option<usize> {
    let g = [0, 1, 2].map(|a| (p[a] - d.origin[a]) / d.dx);
    if (0..3).any(|a| !(g[a] >= 0.0 && g[a] < d.n[a] as f32)) {
        return None;
    }
    Some(d.cell(g[0] as usize, g[1] as usize, g[2] as usize))
}

/// Puts what `taken` brings into `particles` (the liquid of `desc` on
/// grid `d`) at the step into `frame`: one particle per point inside the
/// domain, and each hull's inside in the voxels that hold none yet, up
/// to the cap.
pub(crate) fn take_in(
    (desc, d): (&FlipDesc, &Dims),
    (seed, frame): (u64, i32),
    taken: &Taken,
    particles: &mut FlipFrame,
) {
    let cap = desc.max_particles as usize;
    for &(p, v) in &taken.points {
        if particles.len() >= cap {
            return;
        }
        if in_domain(d, p) {
            particles.push(p, v, desc.rest.as_ref());
        }
    }
    if taken.hulls.is_empty() {
        return;
    }
    let mut full = vec![false; d.cells()];
    for &p in &particles.positions {
        if let Some(c) = cell_of(d, p) {
            full[c] = true;
        }
    }
    // A narrow band's deep liquid is on the grid, not in particles.
    for cell in &particles.interior {
        if let Some(f) = full.get_mut(cell.cell as usize) {
            *f = true;
        }
    }
    let skip = |p: Vec3| cell_of(d, p).is_none_or(|c| full[c]);
    let frame_seed = seed ^ (frame as u64).wrapping_mul(TAKE_SALT);
    for (k, (triangles, velocity)) in taken.hulls.iter().enumerate() {
        let keys = [frame_seed, desc.id.0 ^ (k as u64).wrapping_mul(TAKE_SALT)];
        fill_inside(
            desc,
            d,
            keys,
            (triangles.clone(), *velocity),
            &skip,
            particles,
        );
    }
}
