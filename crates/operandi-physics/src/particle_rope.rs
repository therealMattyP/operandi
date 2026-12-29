//! Particles meet ropes (cloth made of lines): a ball dropped on a taut
//! rope rests on it, beads slide down a slanted line, a hail of balls
//! makes a washing line swing. A rope is kept, where the frame before
//! left it, as capsules its Thickness round (`cloth_strands.rs`); after
//! the body collisions of each substep a particle closer to a piece than
//! its radius plus that goes out to it, loses its speed into the rope
//! (but Bounce of it) and slides along it with Friction. With Push
//! Bodies on the Particles item and on the rope, what the particle lost
//! goes to the piece's two points by their shares, through the sand's
//! path (`cloth_grains.rs`).
//!
//! Own design, provisional (PHYS-Q73): a particle that crosses a rope
//! within one substep goes through it, and the rope lags a frame.

use rapier3d::math::Vector;

use super::ParticleWorld;
use crate::cloth::{ClothDesc, ClothId};
use crate::cloth_strands::{Strand, Strands};
use crate::particles::{ParticleFrame, ParticleSystemDesc};
use crate::values::{SLEEP, STUCK};

/// The bucket of the rope pieces, in the largest particle diameter.
const BUCKET_DIAMETERS: f32 = 1.0;
/// The smallest bucket, metres.
const LEAST_BUCKET: f32 = 1.0e-3;
/// Slower into the rope than this, m/s, a particle rests on it and
/// doesn't bounce.
const REST_SPEED: f32 = 0.1;
/// No cloth has this id: particles meet every rope.
const NO_CLOTH: ClothId = ClothId(u64::MAX);

/// The ropes particles meet (cloths with lines that collide), each with
/// its Thickness.
pub(super) fn strands_of(cloths: &[ClothDesc]) -> (Vec<Strand>, Vec<(ClothId, f32)>) {
    (cloths.iter())
        .filter(|d| d.collide && !d.lines.is_empty())
        .map(|d| {
            let strand = Strand {
                cloth: d.id,
                lines: d.lines.clone(),
            };
            (strand, (d.id, d.thickness.max(0.0)))
        })
        .unzip()
}

impl ParticleWorld {
    /// The ropes' pieces for `s`'s step, held still where the frame
    /// before left them; `None` when it meets none.
    pub(super) fn rope_pieces(&self, s: &ParticleSystemDesc, p: &ParticleFrame) -> Option<Strands> {
        if !s.collide || self.strands.is_empty() || self.cloths.is_empty() {
            return None;
        }
        let largest = p.scales.iter().fold(1.0f32, |a, &b| a.max(b)) * s.radius;
        let dx = (2.0 * BUCKET_DIAMETERS * largest).max(LEAST_BUCKET);
        Strands::still(&self.strands, NO_CLOTH, &self.cloths, dx)
    }

    /// Keeps every free particle of `s` off the ropes after a substep,
    /// and keeps what that did to them (with Push Bodies) for
    /// `take_cloth_pushes`.
    pub(super) fn meet_ropes(
        &self,
        s: &ParticleSystemDesc,
        p: &mut ParticleFrame,
        ropes: &Strands,
    ) {
        let mut pushes = Vec::new();
        let most = self.rope_thickness.iter().fold(0.0f32, |a, b| a.max(b.1));
        for i in 0..p.len() {
            if p.values.value(SLEEP, i) > 0.5 || p.values.value(STUCK, i) > 0.0 {
                continue;
            }
            let radius = s.radius * p.scales[i];
            let mut x = Vector::from_array(p.positions[i]);
            let before = x;
            let Some(hit) = ropes.keep_off_point(&mut x, radius + most) else {
                continue;
            };
            // Back to the rope's own Thickness, when it is thinner than
            // the thickest.
            let Some(cloth) = ropes.cloth(hit.strand) else {
                continue;
            };
            let own = (self.rope_thickness.iter())
                .find(|(id, _)| *id == cloth)
                .map_or(most, |t| t.1);
            let out = x - before;
            let Some(n) = out.try_normalize() else {
                continue;
            };
            x -= n * (most - own);
            if (x - before).dot(n) <= 0.0 {
                // Not within its own Thickness after all.
                continue;
            }
            let mut v = Vector::from_array(p.velocities[i]);
            let was = v;
            let into = -v.dot(n);
            if into > 0.0 {
                let bounce = if into > REST_SPEED { s.bounce } else { 0.0 };
                v += n * (into * (1.0 + bounce));
                // Coulomb: the slide loses at most Friction times what the
                // stop took.
                let slide = v - n * v.dot(n);
                let size = slide.length();
                if size > f32::EPSILON {
                    v -= slide * ((s.friction * into).min(size) / size);
                }
            }
            p.positions[i] = x.to_array();
            p.velocities[i] = v.to_array();
            if s.push_bodies {
                let mass = s.mass * p.scales[i].powi(3);
                let push = -(v - was) * mass;
                for (q, w) in hit.points.iter().zip(hit.weights) {
                    pushes.push((cloth, *q, push * w));
                }
            }
        }
        if !pushes.is_empty() {
            let mut kept = self.rope_pushes.lock().unwrap_or_else(|e| e.into_inner());
            kept.extend(pushes);
        }
    }

    /// What the particles did to the ropes this frame, per cloth, point
    /// and impulse (N·s).
    pub(super) fn take_rope_pushes(&self) -> Vec<(ClothId, u32, [f32; 3])> {
        let all = std::mem::take(&mut *self.rope_pushes.lock().unwrap_or_else(|e| e.into_inner()));
        (all.into_iter())
            .map(|(c, q, v)| (c, q, v.to_array()))
            .collect()
    }
}
