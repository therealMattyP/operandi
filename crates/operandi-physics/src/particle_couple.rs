//! Particles push the rigid bodies they hit
//! (`ParticleSystemDesc::push_bodies`): a hail of balls knocks a light box
//! over, a stream of grit shoves a crate along, a heavy shot spins a door.
//!
//! As for cloth (`cloth_couple.rs`), the rigid solver steps a frame first,
//! as if there were no particles. While a system then steps through the
//! frame, each dynamic body near its particles is carried (`carry.rs`,
//! `mpm_couple.rs`): it follows the solver's path plus what the particles
//! have pushed it off that path so far. Every substep, each particle that
//! bounces off a carried body gains momentum, its mass times how its
//! velocity changed (the bounce and the friction); the body takes the
//! opposite at the point of contact. At the end of the frame the solver's
//! body is moved to where the particles left it.
//!
//! What a body takes is capped so that it moves off no faster than the
//! particles came at it ([`Reaction::hand_over`]): a body heavier than the
//! particles hitting it in a substep takes the whole reaction; a lighter
//! one only as much as moves it off at their speed, and the particles keep
//! the rest as speed towards it (they bounce less), so nothing is lost and
//! the two share the momentum as in an inelastic hit.
//!
//! Own design, after the cloth's. One thread, particles in order: the same
//! input gives the same bits.

use parry3d::math::Vector;
use rapier3d::parry::bounding_volume::{Aabb, BoundingVolume};

use super::ParticleWorld;
use crate::carry::Afloat;
use crate::mpm_world::Mover;
use crate::mpm_world::couple::{Carried, wake_impulse};
use crate::particles::{ParticleFrame, ParticleSystemDesc};
use crate::rapier_solver::rapier_pose;
use crate::results::FrameState;
use crate::setup::BodyId;

/// Shorter than this a push counts as none.
const TINY: f32 = 1.0e-12;
/// A body this many radii past where the particles may get to still counts
/// as near.
const REACH_RADII: f32 = 4.0;

/// What a system's particles did to the carried bodies over one substep.
pub(crate) struct Reaction {
    /// Per collider of the particle world, the carried body it is part of.
    of: Vec<Option<usize>>,
    /// Per carried body: the momentum the particles took from it (kg m/s)
    /// and its moment about the body's centre of mass, and the summed mass
    /// of the particles it met times how readily the body gives way there.
    push: Vec<Vector>,
    spin: Vec<Vector>,
    give: Vec<f32>,
    /// Per contact: the carried body, the particle and the momentum it
    /// gained.
    gains: Vec<(usize, usize, Vector)>,
}

impl Reaction {
    /// Nothing yet, for colliders whose bodies are `bodies` (in the
    /// particle world's order).
    pub fn new(afloat: &Afloat, bodies: impl Iterator<Item = BodyId>) -> Reaction {
        let n = afloat.carried.len();
        Reaction {
            of: bodies.map(|b| afloat.holding(b)).collect(),
            push: vec![Vector::ZERO; n],
            spin: vec![Vector::ZERO; n],
            give: vec![0.0; n],
            gains: Vec::new(),
        }
    }

    /// Whether collider `ci` is part of a carried body.
    pub fn carries(&self, ci: usize) -> bool {
        self.of.get(ci).copied().flatten().is_some()
    }

    /// Collider `ci` gave particle `i` of `mass` kg the momentum `gained`
    /// at `at` on its surface.
    pub fn add(
        &mut self,
        afloat: &Afloat,
        ci: usize,
        (i, mass): (usize, f32),
        at: Vector,
        gained: Vector,
    ) {
        let Some(Some(n)) = self.of.get(ci).copied() else {
            return;
        };
        let speed = gained.length();
        if speed <= TINY || !gained.is_finite() {
            return;
        }
        self.gains.push((n, i, gained));
        let m = afloat.carried[n].mover();
        let arm = at - afloat.com[n];
        let lever = arm.cross(gained / speed);
        let light = 1.0 / m.mass.max(TINY) + lever.dot(m.inertia.inverse() * lever);
        self.push[n] -= gained;
        self.spin[n] -= arm.cross(gained);
        if light.is_finite() {
            self.give[n] += mass * light;
        }
    }

    /// The substep of `dt` seconds is over: each body takes what the
    /// particles gave it, and every carried body moves on. A body that
    /// gives way more readily than the particles it met (`give` above 1)
    /// takes only as much as moves it off at their speed; the rest goes
    /// back to the particles as speed towards it.
    pub fn hand_over(self, afloat: &mut Afloat, dt: f32, masses: &[f32], p: &mut ParticleFrame) {
        let share: Vec<f32> = self.give.iter().map(|g| 1.0 / g.max(1.0)).collect();
        for (n, c) in afloat.carried.iter_mut().enumerate() {
            if self.push[n] == Vector::ZERO {
                continue;
            }
            c.take_push(self.push[n] * share[n], self.spin[n] * share[n], dt);
        }
        for (n, i, gained) in self.gains {
            let m = masses[i];
            if share[n] < 1.0 && m > 0.0 {
                let back = gained * ((1.0 - share[n]) / m);
                let v = &mut p.velocities[i];
                for a in 0..3 {
                    v[a] -= back[a];
                }
            }
        }
        afloat.move_on(dt);
    }
}

impl ParticleWorld {
    /// The impulse in a frame that wakes `m`.
    pub(crate) fn wakes_at(&self, m: &Mover) -> f32 {
        let g = self.gravity;
        let gravity = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
        wake_impulse(m, gravity, self.frame_seconds)
    }

    /// The movers system `s`'s particles may reach this frame, when it
    /// pushes bodies.
    pub(super) fn carry(
        &self,
        s: &ParticleSystemDesc,
        p: &ParticleFrame,
        (before, now): (&FrameState, &FrameState),
        movers: &[Mover],
    ) -> Afloat {
        if !(s.push_bodies && s.collide) || movers.is_empty() {
            return Afloat::default();
        }
        let seconds = self.frame_seconds;
        let (mut lo, mut hi) = (Vector::INFINITY, Vector::NEG_INFINITY);
        let mut fastest = 0.0f32;
        let mut widest = 0.0f32;
        for i in 0..p.len() {
            let x = Vector::from_array(p.positions[i]);
            (lo, hi) = (lo.min(x), hi.max(x));
            fastest = fastest.max(Vector::from_array(p.velocities[i]).length());
            widest = widest.max(s.radius * p.scales[i]);
        }
        // Particles born this frame start at their emitters.
        for e in &s.emitters {
            for f in [e.frame_at(now.frame - 1), e.frame_at(now.frame)] {
                let x = Vector::from_array(f.position);
                (lo, hi) = (lo.min(x), hi.max(x));
            }
            fastest = fastest.max(e.speed * (1.0 + e.speed_random));
            widest = widest.max(s.radius * e.size);
        }
        if !lo.is_finite() || !hi.is_finite() {
            return Afloat::default();
        }
        let g = Vector::from_array(self.gravity);
        let fall = g.length() * s.gravity_scale.abs() * seconds;
        let reach = 2.0 * (fastest + fall) * seconds + REACH_RADII * widest;
        let around = Aabb::new(lo, hi).loosened(reach);
        let near = |m: &&Mover| {
            self.colliders.iter().any(|c| {
                m.members.contains(&c.body)
                    && [before, now].into_iter().any(|f| {
                        f.body(c.body).is_some_and(|b| {
                            let pose = rapier_pose(b.pose) * c.offset;
                            c.shape.compute_aabb(&pose).intersects(&around)
                        })
                    })
            })
        };
        let carried: Vec<Carried> = (movers.iter().filter(near))
            .filter_map(|m| {
                let wakes_at = self.wakes_at(m);
                Carried::begin(m.clone(), (before, now), seconds, wakes_at)
            })
            .collect();
        Afloat::new(carried)
    }
}
