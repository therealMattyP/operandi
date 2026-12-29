//! One particle system's frame on the graphics card (physics stage 7).
//!
//! The CPU emits the particles the frame would (at most the system's
//! limit per substep, the most it can take); the card moves, collides and ages them all, each from the
//! substep it is born in; then the CPU applies the limit in emission
//! order (a particle refused there never touched anything) and puts hits
//! and deaths in the order the CPU path makes them: substep by substep,
//! hits in particle order, then deaths by a hit, then deaths of age. So
//! only the arithmetic differs from the CPU path, never the order.

use super::{ParticleWorld, RPose, Vector, scale};
use crate::particle_gpu::{GpuCollider, GpuFrame, GpuOutcome, GpuParticle};
use crate::particles::ParticleFrame;
use crate::setup::Vec3;

impl ParticleWorld {
    /// Steps system `si` into `frame` on the graphics card. False (and
    /// `p` untouched) when this system steps on the CPU.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_on_gpu(
        &self,
        si: usize,
        p: &mut ParticleFrame,
        frame: i32,
        events: super::Events,
        colliders: &[Vec<(usize, RPose, Vector, Vector)>],
        h: f32,
    ) -> bool {
        let (Some(gpu), true) = (&self.gpu, self.on_gpu[si]) else {
            return false;
        };
        let s = &self.systems[si];
        // What the frame emits and the substep of each. Within a substep
        // the CPU takes the first ones that fit under the limit (deaths
        // free slots only at its end), so no more than the limit per
        // substep can be taken: the rest are counted but never built, so
        // a huge burst under a small limit costs nothing (review of #862).
        let mut fresh = ParticleFrame {
            system: s.id,
            next_id: p.next_id,
            carry: p.carry.clone(),
            ..ParticleFrame::default()
        };
        let mut births: Vec<u32> = Vec::new();
        let cap = s.max_particles as usize;
        for k in 0..self.substeps {
            let t0 = k as f32 / self.substeps as f32;
            let room = fresh.len().saturating_add(cap);
            if k == 0 {
                self.emit_events(si, &mut fresh, frame, events, room);
            }
            self.emit_timed(si, &mut fresh, frame, t0, h, k == 0, room);
            births.resize(fresh.len(), k);
        }
        let old = p.len();
        let input: Vec<GpuParticle> = (0..old)
            .map(|i| gpu_particle(p, i, s.radius, 0))
            .chain((0..fresh.len()).map(|j| gpu_particle(&fresh, j, s.radius, births[j])))
            .collect();
        let per_substep = if s.collide {
            colliders.first().map_or(0, Vec::len)
        } else {
            0
        };
        let shapes: Vec<GpuCollider> = if per_substep == 0 {
            Vec::new()
        } else {
            colliders
                .iter()
                .flatten()
                .filter_map(|(ci, pose, lin, ang)| {
                    let q = pose.rotation;
                    Some(GpuCollider {
                        position: [pose.translation.x, pose.translation.y, pose.translation.z],
                        rotation: [q.x, q.y, q.z, q.w],
                        linear: [lin.x, lin.y, lin.z],
                        angular: [ang.x, ang.y, ang.z],
                        shape: self.colliders[*ci].gpu?,
                    })
                })
                .collect()
        };
        let Some((out, hits)) = gpu.step(&GpuFrame {
            gravity: scale(self.gravity, s.gravity_scale * h),
            drag: 1.0 / (1.0 + s.drag * h),
            h,
            substeps: self.substeps,
            bounce: s.bounce,
            friction: s.friction,
            collide: per_substep > 0,
            roll: s.roll,
            die_on_hit: s.die_on_hit,
            per_substep: per_substep as u32,
            colliders: &shapes,
            particles: &input,
        }) else {
            return false;
        };
        let accepted = limit(&out, old, &births, s.max_particles as usize, self.substeps);
        // Hits and deaths in the CPU path's order.
        let mut hit_order: Vec<(u32, u32, Vec3)> = hits
            .iter()
            .filter(|hit| accepted[hit.particle as usize])
            .map(|hit| (hit.substep, hit.particle, hit.position))
            .collect();
        hit_order.sort_by_key(|&(k, i, _)| (k, i));
        p.hits = hit_order.into_iter().map(|(_, _, at)| at).collect();
        let mut death_order: Vec<(u32, bool, usize, Vec3)> = out
            .iter()
            .enumerate()
            .filter(|(i, _)| accepted[*i])
            .filter_map(|(i, o)| o.death.map(|(k, by_hit, at)| (k, !by_hit, i, at)))
            .collect();
        death_order.sort_by_key(|&(k, aged, i, _)| (k, aged, i));
        p.deaths = death_order.into_iter().map(|(.., at)| at).collect();
        // The new state: the old particles, then the accepted new ones,
        // without the dead.
        for j in 0..fresh.len() {
            if accepted[old + j] {
                push_copy(p, &fresh, j);
            }
        }
        let kept: Vec<usize> = (0..out.len()).filter(|&i| accepted[i]).collect();
        let mut keep = Vec::with_capacity(kept.len());
        for (slot, &i) in kept.iter().enumerate() {
            let o = &out[i];
            p.positions[slot] = o.position;
            p.velocities[slot] = o.velocity;
            p.ages[slot] = o.age;
            p.orientations[slot] = o.orientation;
            p.spins[slot] = o.spin;
            keep.push(o.death.is_none());
        }
        if keep.contains(&false) {
            p.retain(&keep);
        }
        p.next_id = fresh.next_id;
        p.carry = fresh.carry;
        true
    }
}

/// Particle `i` of `p` for the card, born in substep `birth`.
fn gpu_particle(p: &ParticleFrame, i: usize, radius: f32, birth: u32) -> GpuParticle {
    GpuParticle {
        position: p.positions[i],
        radius: radius * p.scales[i],
        velocity: p.velocities[i],
        age: p.ages[i],
        orientation: p.orientations[i],
        spin: p.spins[i],
        lifetime: p.lifetimes[i],
        birth,
    }
}

/// Appends particle `j` of `from` to `p`.
fn push_copy(p: &mut ParticleFrame, from: &ParticleFrame, j: usize) {
    p.ids.push(from.ids[j]);
    p.positions.push(from.positions[j]);
    p.velocities.push(from.velocities[j]);
    p.orientations.push(from.orientations[j]);
    p.spins.push(from.spins[j]);
    p.scales.push(from.scales[j]);
    p.ages.push(from.ages[j]);
    p.lifetimes.push(from.lifetimes[j]);
    p.prototypes.push(from.prototypes[j]);
}

/// Which particles the system's limit lets live: every old one, and each
/// new one if fewer than `cap` lived when it was emitted (the CPU path
/// emits at the start of a substep, before that substep's deaths).
fn limit(out: &[GpuOutcome], old: usize, births: &[u32], cap: usize, substeps: u32) -> Vec<bool> {
    let mut accepted = vec![true; out.len()];
    let mut dying = vec![0usize; substeps as usize + 1];
    for o in &out[..old] {
        if let Some((k, ..)) = o.death {
            dying[k as usize] += 1;
        }
    }
    let mut alive = old;
    let mut at = 0u32;
    for (j, &birth) in births.iter().enumerate() {
        while at < birth {
            alive -= dying[at as usize];
            at += 1;
        }
        if alive >= cap {
            accepted[old + j] = false;
            continue;
        }
        alive += 1;
        if let Some((k, ..)) = out[old + j].death {
            dying[k as usize] += 1;
        }
    }
    accepted
}
