//! Cloth, ropes and soft bodies push the rigid bodies they touch
//! (`ClothDesc::push_bodies`): a sheet that lands on a light box nudges
//! it, a soft ball knocks a stack over, a rope pulls on what it lies on.
//!
//! The rigid solver steps a frame first, as if there were no cloth. While
//! the cloth then steps through the frame, each dynamic body near it is
//! carried as for liquid and sand (`carry.rs`, `mpm_couple.rs`): it follows
//! the solver's path plus what the cloth has pushed it off that path so
//! far, and what it rests on holds it. Every substep, each contact that
//! moves a cloth point out of a carried body (and the friction that drags
//! it along) gives the point momentum, its mass times how far the contact
//! moved it over the substep; the body takes the opposite. At the end of
//! the frame the solver's body is moved to where the cloth left it.
//!
//! The points are still pushed all the way out, as off a body that doesn't
//! give way, so cloth never sinks into a light body. What the body takes
//! is capped so that it moves off no faster than the cloth came at it
//! ([`Reaction::hand_over`]): a body heavier than the cloth touching it
//! takes the whole reaction; a lighter one is carried along at the
//! cloth's speed instead of being thrown off. What a light body doesn't
//! take stays with the points as speed towards it (not as overlap), so
//! nothing is lost: the next substep they meet it again, and over a few
//! substeps cloth and body share the momentum as in an inelastic hit, or
//! a body held by the ground takes the cloth's full weight.
//!
//! A point caught between a carried body and something that doesn't give
//! way (a plate on a tablecloth on the table) can't share momentum like
//! that: there the body is stopped as by the table itself, and friction
//! from that contact's normal impulse drags it along with the cloth
//! ([`Reaction::hold_caught`]).
//!
//! Own design. One thread, contacts in point order: the same input gives
//! the same bits.

use parry3d::math::Vector;
use rapier3d::parry::bounding_volume::{Aabb, BoundingVolume};

use super::ClothWorld;
use crate::carry::Afloat;
use crate::cloth::{ClothDesc, ClothFrame};
use crate::mpm_world::Mover;
use crate::mpm_world::couple::{Carried, wake_impulse};
use crate::rapier_solver::rapier_pose;
use crate::results::FrameState;
use crate::setup::BodyId;

/// Shorter than this a push counts as none.
const TINY: f32 = 1.0e-12;
/// A body this many thicknesses past where the cloth may get to still
/// counts as near.
const REACH_THICKNESSES: f32 = 4.0;
/// A point is caught between a carried body and something that doesn't
/// give way when the two push it out at least this far against each other
/// (the cosine between their normals, negated).
const CAUGHT_COS: f32 = 0.5;
/// Rounds over the caught points' contacts.
const CAUGHT_ROUNDS: usize = 8;
/// How much of a caught point's overlap a substep pushes the body off by.
const CAUGHT_PUSH_OUT: f32 = 0.2;

/// What a cloth's contacts did to the carried bodies over one substep.
pub(crate) struct Reaction {
    /// Per collider of the cloth world, the carried body it is part of.
    of: Vec<Option<usize>>,
    /// Per carried body: the momentum the cloth took from it (kg m/s) and
    /// its moment about the body's centre of mass, and the summed mass of
    /// the cloth it met times how readily the body gives way there.
    push: Vec<Vector>,
    spin: Vec<Vector>,
    give: Vec<f32>,
    /// Per contact: the carried body, the cloth point and the momentum
    /// the point gained.
    gains: Vec<(usize, usize, Vector)>,
    /// Per cloth point: the summed normal of what pushed it out that
    /// doesn't give way (the ground, a still or a not carried body), and
    /// that surface's velocity.
    backing: Vec<(Vector, Vector)>,
    /// The point contacts with carried bodies, sorted out at the end of
    /// the substep into ones caught against a backing and the rest.
    presses: Vec<Press>,
}

/// One cloth point pushed out of a carried body.
pub(crate) struct Press {
    pub collider: usize,
    pub point: usize,
    /// Where on the body's surface, and out of it towards the point.
    pub at: Vector,
    pub normal: Vector,
    /// How far the point was inside the body's thickness.
    pub depth: f32,
    /// The momentum the point gained, and its velocity before the body's
    /// friction.
    pub gained: Vector,
    pub velocity: Vector,
    /// The cloth's friction on the body.
    pub friction: f32,
}

impl Reaction {
    /// Nothing yet, for colliders whose bodies are `bodies` (in the cloth
    /// world's order).
    pub fn new(afloat: &Afloat, bodies: impl Iterator<Item = BodyId>, points: usize) -> Reaction {
        let n = afloat.carried.len();
        let backing = if afloat.is_empty() { 0 } else { points };
        Reaction {
            of: bodies.map(|b| afloat.holding(b)).collect(),
            push: vec![Vector::ZERO; n],
            spin: vec![Vector::ZERO; n],
            give: vec![0.0; n],
            gains: Vec::new(),
            backing: vec![(Vector::ZERO, Vector::ZERO); backing],
            presses: Vec::new(),
        }
    }

    /// Something that doesn't give way pushed `point` out along `normal`;
    /// its surface moves at `velocity` there.
    pub fn back(&mut self, point: usize, normal: Vector, velocity: Vector) {
        if let Some(b) = self.backing.get_mut(point) {
            *b = (b.0 + normal, velocity);
        }
    }

    /// A carried body pushed a point out (`Press`).
    pub fn press(&mut self, press: Press) {
        if self.carries(press.collider) {
            self.presses.push(press);
        }
    }

    /// Whether `press`'s point is caught between its body and a backing.
    fn caught(&self, press: &Press) -> bool {
        let Some(&(normal, _)) = self.backing.get(press.point) else {
            return false;
        };
        let length = normal.length();
        length > TINY && normal.dot(press.normal) < -CAUGHT_COS * length
    }

    /// Whether collider `ci` is part of a carried body.
    pub fn carries(&self, ci: usize) -> bool {
        self.of.get(ci).copied().flatten().is_some()
    }

    /// Collider `ci` gave each of `points` (index, momentum) at `at`, of
    /// `mass` kg in all there, the momentum it gained.
    pub fn add(
        &mut self,
        afloat: &Afloat,
        ci: usize,
        at: Vector,
        points: &[(usize, Vector)],
        mass: f32,
    ) {
        let Some(Some(n)) = self.of.get(ci).copied() else {
            return;
        };
        let gained: Vector = points.iter().map(|p| p.1).sum();
        let speed = gained.length();
        if speed <= TINY || !gained.is_finite() {
            return;
        }
        self.gains.extend(points.iter().map(|&(i, g)| (n, i, g)));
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

    /// The substep of `dt` seconds is over: each body takes what the cloth
    /// gave it, and every carried body moves on. A body that gives way
    /// more readily than the cloth it met (`give` above 1) takes only as
    /// much as moves it off at the cloth's own speed; the rest goes back
    /// to the points as speed towards it, by moving their start of the
    /// substep `prev` (their velocity is `(x - prev) / dt`).
    pub fn hand_over(mut self, afloat: &mut Afloat, dt: f32, mass: &[f32], prev: &mut [Vector]) {
        let presses = std::mem::take(&mut self.presses);
        let (caught, free): (Vec<Press>, Vec<Press>) =
            presses.into_iter().partition(|p| self.caught(p));
        for p in free {
            let m = mass[p.point];
            self.add(afloat, p.collider, p.at, &[(p.point, p.gained)], m);
        }
        let held = self.hold_caught(afloat, &caught, dt);
        let share: Vec<f32> = self.give.iter().map(|g| 1.0 / g.max(1.0)).collect();
        for (n, c) in afloat.carried.iter_mut().enumerate() {
            if self.push[n] == Vector::ZERO {
                continue;
            }
            c.take_push(self.push[n] * share[n], self.spin[n] * share[n], dt);
        }
        for (n, (push, spin)) in held.into_iter().enumerate() {
            if push != Vector::ZERO {
                afloat.carried[n].take_push(push, spin, dt);
            }
        }
        for (n, i, gained) in self.gains {
            if share[n] < 1.0 && mass[i] > 0.0 {
                prev[i] += gained * ((1.0 - share[n]) * dt / mass[i]);
            }
        }
        afloat.move_on(dt);
    }
}

impl Reaction {
    /// The impulse (and its moment) each carried body takes from the
    /// points caught between it and a backing. Such a point can't give
    /// way, so the body is stopped there as by the backing itself: no
    /// faster into it than the backing's surface moves, with Coulomb
    /// friction from that normal impulse dragging it towards the point's
    /// own velocity (a plate on a pulled tablecloth). The point's tiny
    /// mass alone made a spring of the contact that the body bounced on,
    /// and its own weight held too little friction to drag the body.
    /// Sequential impulses over the contacts, in their order.
    fn hold_caught(&self, afloat: &Afloat, caught: &[Press], dt: f32) -> Vec<(Vector, Vector)> {
        let mut held = vec![(Vector::ZERO, Vector::ZERO); afloat.carried.len()];
        if caught.is_empty() {
            return held;
        }
        let start: Vec<(Vector, Vector)> = (afloat.carried.iter()).map(|c| c.velocity()).collect();
        let mut taken = vec![(0.0f32, Vector::ZERO); caught.len()];
        for _ in 0..CAUGHT_ROUNDS {
            for (p, taken) in caught.iter().zip(&mut taken) {
                let Some(Some(n)) = self.of.get(p.collider).copied() else {
                    continue;
                };
                let m = afloat.carried[n].mover();
                let light = m.inertia.inverse();
                let arm = p.at - afloat.com[n];
                let (push, spin) = held[n];
                let v = start[n].0 + push / m.mass + (start[n].1 + light * spin).cross(arm);
                let backing = self.backing[p.point].1;
                let soft = |d: Vector| {
                    let lever = arm.cross(d);
                    1.0 / m.mass + lever.dot(light * lever)
                };
                // Into the point, off the backing's motion, less a share
                // of the overlap to push it back out by.
                let into = (v - backing).dot(p.normal) + CAUGHT_PUSH_OUT * p.depth / dt;
                let normal = (taken.0 + into / soft(p.normal)).max(0.0);
                let mut impulse = -p.normal * (normal - taken.0);
                taken.0 = normal;
                let off = v - p.velocity;
                let slide = off - p.normal * off.dot(p.normal);
                let speed = slide.length();
                if speed > TINY {
                    let way = slide / speed;
                    let most = p.friction * normal;
                    let next = (taken.1 - way * (speed / soft(way))).clamp_length_max(most);
                    impulse += next - taken.1;
                    taken.1 = next;
                }
                held[n] = (push + impulse, spin + arm.cross(impulse));
            }
        }
        held
    }
}

impl ClothWorld {
    /// The impulse in a frame that wakes `m`.
    pub(crate) fn wakes_at(&self, m: &Mover) -> f32 {
        wake_impulse(m, self.gravity.length(), self.frame_seconds)
    }

    /// The movers `cloth` may reach this frame, when it pushes bodies.
    pub(super) fn carry(
        &self,
        desc: &ClothDesc,
        attached: &[crate::cloth_attach::Attached],
        cloth: &ClothFrame,
        (before, now): (&FrameState, &FrameState),
        movers: &[Mover],
    ) -> Afloat {
        let pushes = desc.push_bodies && desc.collide;
        let tied = |m: &Mover| (attached.iter()).any(|a| a.dynamic && m.members.contains(&a.body));
        if !(pushes || movers.iter().any(tied)) || movers.is_empty() || cloth.positions.is_empty() {
            return Afloat::default();
        }
        let (mut lo, mut hi) = (Vector::INFINITY, Vector::NEG_INFINITY);
        let mut fastest = 0.0f32;
        for (p, v) in cloth.positions.iter().zip(&cloth.velocities) {
            let p = Vector::from_array(*p);
            (lo, hi) = (lo.min(p), hi.max(p));
            fastest = fastest.max(Vector::from_array(*v).length());
        }
        let seconds = self.frame_seconds;
        let fall = self.gravity.length() * desc.gravity_scale.abs() * seconds;
        let reach = 2.0 * (fastest + fall) * seconds + REACH_THICKNESSES * desc.thickness;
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
        let carried: Vec<Carried> = (movers.iter())
            .filter(|m| (pushes && near(m)) || tied(m))
            .filter_map(|m| {
                let wakes_at = self.wakes_at(m);
                Carried::begin(m.clone(), (before, now), seconds, wakes_at)
            })
            .collect();
        Afloat::new(carried)
    }
}
