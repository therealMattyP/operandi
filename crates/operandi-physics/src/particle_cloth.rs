//! Particles meet cloth (and soft bodies, which are closed cloth): a ball
//! dropped on a sheet lies on it, rain runs off an awning, sticky foam
//! clings to a flag. With Push Bodies on the Particles item, what the
//! particles lose stopping at the cloth goes to the cloth, so a hail of
//! balls dents a trampoline and a heap weighs a hammock down.
//!
//! Particles step before the cloth, so they meet the cloth where the
//! frame before left it, held still (`flip_cloth.rs`'s walls), as sand
//! does (`mpm_cloth.rs`). After each substep's body collisions a particle
//! whose move went through a triangle stops on its own side, one that is
//! closer to a triangle than its radius goes out to it, and one resting
//! on it leans on it, with the system's Friction along it (no bounce).
//! A sticky particle (`cohesion`) within reach is pulled onto it and held
//! (`particle_cohesion.rs`). Each change of momentum goes to the
//! triangle's points, for the cloth to take in the same frame
//! (`cloth_grains.rs`). After the cloth has stepped, a particle that
//! ended the frame on the other side of the cloth from where it started
//! goes back to its side.
//!
//! Own design, provisional (PHYS-Q73). Particles in order, pushes summed
//! in particle order: the same input gives the same bits.

use std::collections::HashMap;

use rapier3d::math::Vector;

use super::ParticleWorld;
use crate::cloth::{ClothDesc, ClothFrame, ClothId};
use crate::flip_cloth::{ClothSheet, ClothWalls, Hit};
use crate::particle_cohesion::{REACH, grip};
use crate::particles::{ParticleFrame, ParticleSystemDesc};
use crate::values::{COHESION, REMOVE, SLEEP, STICK, STUCK, STUCK_AT};

/// `stuck` from this up is a particle held on a cloth (Stick at 1):
/// `ON_CLOTH` plus the sheet. `stuckX` is the triangle (plus 1, its sign
/// the side of the cloth the particle is on), `stuckY` and `stuckZ` the
/// weights of the triangle's second and third points. Below it `stuck`
/// is a body collider plus 1 (`particle_world.rs`).
pub(super) const ON_CLOTH: f32 = 1.0e6;

/// A particle closer to a triangle than this many radii, moving into it,
/// leans on it (`ClothWalls::touch`).
const TOUCH_RADII: f32 = 1.05;
/// The walls' buckets, in the largest particle diameter.
const BUCKET_DIAMETERS: f32 = 1.0;
/// The smallest bucket, metres.
const LEAST_BUCKET: f32 = 1.0e-3;
/// Faster into the cloth than this, m/s, a stop counts as a hit (as on
/// bodies).
const HIT_SPEED: f32 = 0.5;
/// Slower into the cloth than this, m/s, a particle rests on it and
/// doesn't bounce.
const REST_SPEED: f32 = 0.1;

/// The cloths particles meet (those that collide), and the largest
/// Thickness among them.
pub(super) fn sheets_of(cloths: &[ClothDesc]) -> (Vec<ClothSheet>, f32) {
    let meets = || (cloths.iter()).filter(|d| d.collide && !d.triangles.is_empty());
    let sheets = meets()
        .map(|d| ClothSheet {
            cloth: d.id,
            triangles: d.triangles.clone(),
        })
        .collect();
    let thickness = meets().map(|d| d.thickness.max(0.0)).fold(0.0, f32::max);
    (sheets, thickness)
}

impl ParticleWorld {
    /// Where each cloth was left a frame ago; the stepper hands it over
    /// before each step.
    pub fn see_cloths(&mut self, cloths: &[ClothFrame]) {
        if !self.sheets.is_empty() || !self.strands.is_empty() {
            self.cloths = cloths.to_vec();
        }
    }

    /// Whether `s` meets the cloth.
    pub(super) fn meets(&self, s: &ParticleSystemDesc) -> bool {
        !self.sheets.is_empty() && s.collide
    }

    /// Whether some Particles item meets the cloth's triangles (and so
    /// may need to go back to its side after the cloth stepped).
    pub fn meets_cloth(&self) -> bool {
        self.systems.iter().any(|s| self.meets(s))
    }

    /// The cloth's triangles for `s`'s step, held still where the frame
    /// before left them; `None` when it meets none.
    pub(super) fn cloth_walls(
        &self,
        s: &ParticleSystemDesc,
        p: &ParticleFrame,
    ) -> Option<ClothWalls> {
        if !self.meets(s) || self.cloths.is_empty() {
            return None;
        }
        // Particles made this frame are about the system's radius.
        let largest = p.scales.iter().fold(1.0f32, |a, &b| a.max(b)) * s.radius;
        let dx = (2.0 * BUCKET_DIAMETERS * largest).max(LEAST_BUCKET);
        let walls = ClothWalls::still(&self.sheets, &self.cloths, dx);
        (!walls.is_empty()).then_some(walls)
    }

    /// Keeps every free particle of `s` on its side of the cloth after a
    /// substep of `h` from `from`, holds sticky ones to it, and keeps
    /// what that did to the cloth (with Push Bodies) for
    /// `take_cloth_pushes`.
    pub(super) fn meet_cloth(
        &self,
        s: &ParticleSystemDesc,
        p: &mut ParticleFrame,
        from: &[[f32; 3]],
        (walls, h): (&ClothWalls, f32),
    ) {
        let mut pushes = Vec::new();
        for (i, &start) in from.iter().enumerate().take(p.len()) {
            let radius = s.radius * p.scales[i];
            let mass = s.mass * p.scales[i].powi(3);
            let gap = radius + self.cloth_thickness;
            if p.values.value(STUCK, i) >= ON_CLOTH {
                if let Some(hit) = self.ride_cloth(p, i, gap) {
                    // Its weight hangs on the cloth.
                    let weight = scale3(self.gravity, s.gravity_scale * mass * h);
                    let push = Vector::from_array(weight);
                    if s.push_bodies {
                        for (q, w) in hit.points.iter().zip(hit.weights) {
                            pushes.push((hit.sheet, *q, push * w));
                        }
                    }
                }
                continue;
            }
            if p.values.value(SLEEP, i) > 0.5 || p.values.value(STUCK, i) > 0.0 {
                continue;
            }
            let a = Vector::from_array(start);
            let mut x = Vector::from_array(p.positions[i]);
            let mut v = Vector::from_array(p.velocities[i]);
            let was = v;
            let crossed = walls.stop_with(a, (&mut x, &mut v), h, s.friction);
            // The particle keeps its radius off the cloth's surface, which
            // is the cloth's Thickness off its points (`gap`).
            let out = walls.keep_apart(a, &mut x, gap);
            let band = (TOUCH_RADII * gap, s.friction);
            let leaned = walls.touch(a, (&mut x, &mut v), (h, band.0, band.1));
            let mut last = leaned.or(out).or(crossed);
            let met = last.is_some();
            if last.is_some() && s.bounce > 0.0 {
                bounce(walls, (&x, &mut v), (was, gap), s.bounce);
            }
            let cohesion = p.values.value(COHESION, i);
            let sticky = cohesion > 0.0 && cohesion.is_finite() && mass > 0.0;
            let grip = (cohesion, s.friction);
            if sticky
                && let Some(hit) = cling(walls, (&mut x, &mut v), (radius, gap, mass), grip, h)
            {
                last = Some(hit);
            }
            p.positions[i] = x.to_array();
            p.velocities[i] = v.to_array();
            let Some(hit) = last else {
                continue;
            };
            if met && (v - was).length() > HIT_SPEED {
                p.hits.push(p.positions[i]);
                if s.die_on_hit {
                    let n = p.len();
                    p.values.set(REMOVE, i, n, 1.0);
                    p.deaths.push(p.positions[i]);
                    continue;
                }
            }
            if p.values.value(STICK, i) >= 1.0 && self.stick_on_cloth(p, i, &hit) {
                continue;
            }
            if s.push_bodies {
                // What the particle lost the cloth gains.
                let push = -(v - was) * mass;
                for (q, w) in hit.points.iter().zip(hit.weights) {
                    pushes.push((hit.sheet, *q, push * w));
                }
            }
        }
        if !pushes.is_empty() {
            let mut kept = self.cloth_pushes.lock().unwrap_or_else(|e| e.into_inner());
            kept.extend(pushes);
        }
    }

    /// Holds particle `i` where it touched the cloth (`hit`), on the side
    /// it is on: from now on it rides the cloth (Stick at 1). Whether it
    /// could.
    fn stick_on_cloth(&self, p: &mut ParticleFrame, i: usize, hit: &Hit) -> bool {
        let Some(sheet) = self.sheets.get(hit.sheet as usize) else {
            return false;
        };
        let Some(t) = sheet.triangles.iter().position(|t| *t == hit.points) else {
            return false;
        };
        let Some(frame) = self.cloths.iter().find(|c| c.cloth == sheet.cloth) else {
            return false;
        };
        let Some((at, normal)) = place_on(frame, hit.points, hit.weights) else {
            return false;
        };
        let x = Vector::from_array(p.positions[i]);
        let side = if (x - at).dot(normal) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let n = p.len();
        p.values.set(STUCK, i, n, ON_CLOTH + hit.sheet as f32);
        p.values.set(STUCK_AT[0], i, n, side * (t + 1) as f32);
        p.values.set(STUCK_AT[1], i, n, hit.weights[1]);
        p.values.set(STUCK_AT[2], i, n, hit.weights[2]);
        true
    }

    /// Puts particle `i`, stuck on a cloth, where its place on the cloth
    /// is now, `gap` off it, moving with it; the triangle it is on. A
    /// particle whose cloth or triangle is gone lets go.
    fn ride_cloth(&self, p: &mut ParticleFrame, i: usize, gap: f32) -> Option<Hit> {
        let n = p.len();
        let at = self.cloth_place(p, i);
        let Some((sheet, points, weights, side)) = at else {
            p.values.set(STUCK, i, n, 0.0);
            return None;
        };
        let frame = self
            .cloths
            .iter()
            .find(|c| c.cloth == self.sheets[sheet].cloth)?;
        let Some((point, normal)) = place_on(frame, points, weights) else {
            p.values.set(STUCK, i, n, 0.0);
            return None;
        };
        let v: Vector = (0..3)
            .map(|c| Vector::from_array(frame.velocities[points[c] as usize]) * weights[c])
            .sum();
        p.positions[i] = (point + normal * (side * gap)).to_array();
        p.velocities[i] = v.to_array();
        Some(Hit {
            sheet: sheet as u32,
            points,
            weights,
            change: Vector::ZERO,
        })
    }

    /// Which sheet, triangle points, weights and side particle `i` is
    /// stuck on, if they still make sense.
    fn cloth_place(&self, p: &ParticleFrame, i: usize) -> Option<(usize, [u32; 3], [f32; 3], f32)> {
        if p.values.value(STICK, i) < 1.0 {
            return None;
        }
        let sheet = (p.values.value(STUCK, i) - ON_CLOTH) as usize;
        let t = p.values.value(STUCK_AT[0], i);
        let side = t.signum();
        let tri = (t.abs() as usize).checked_sub(1)?;
        let points = *self.sheets.get(sheet)?.triangles.get(tri)?;
        let (w1, w2) = (
            p.values.value(STUCK_AT[1], i),
            p.values.value(STUCK_AT[2], i),
        );
        Some((sheet, points, [1.0 - w1 - w2, w1, w2], side))
    }

    /// What the particles did to each cloth this frame: per cloth, point
    /// and impulse (N·s), in the order taken.
    pub fn take_cloth_pushes(&self) -> Vec<(ClothId, u32, [f32; 3])> {
        let all = std::mem::take(&mut *self.cloth_pushes.lock().unwrap_or_else(|e| e.into_inner()));
        let mut out: Vec<_> = (all.into_iter())
            .filter_map(|(s, q, v)| Some((self.sheets.get(s as usize)?.cloth, q, v.to_array())))
            .collect();
        out.extend(self.take_rope_pushes());
        out
    }

    /// The cloth has stepped through the frame from `was` to `now`, after
    /// the particles, which met it where `was` has it: each particle that
    /// ended up on the other side of the cloth from where it was at the
    /// frame's start (in `start`, by id) goes back to its side.
    pub fn resettle(
        &self,
        state: &mut [ParticleFrame],
        start: &[ParticleFrame],
        (was, now): (&[ClothFrame], &[ClothFrame]),
    ) {
        for ((s, p), first) in self.systems.iter().zip(state.iter_mut()).zip(start) {
            if !self.meets(s) || p.is_empty() {
                continue;
            }
            let Some(walls) = self.cloth_walls(s, p) else {
                continue;
            };
            let dx = walls.dx();
            let before = ClothWalls::new(&self.sheets, was, 0.0, dx);
            let after = ClothWalls::new(&self.sheets, now, 0.0, dx);
            let at: HashMap<u64, [f32; 3]> = (first.ids.iter().copied())
                .zip(first.positions.iter().copied())
                .collect();
            let ids = p.ids.clone();
            before.resettle(
                &after,
                |i| ids.get(i).and_then(|id| at.get(id)).copied(),
                (&mut p.positions, &mut p.velocities),
            );
        }
    }
}

/// The place on `frame`'s triangle `points` at `weights` and the
/// triangle's normal there; `None` for a point the frame doesn't have or
/// a triangle with no area.
fn place_on(frame: &ClothFrame, points: [u32; 3], weights: [f32; 3]) -> Option<(Vector, Vector)> {
    let at = |c: usize| {
        frame
            .positions
            .get(points[c] as usize)
            .copied()
            .map(Vector::from_array)
    };
    let (a, b, c) = (at(0)?, at(1)?, at(2)?);
    let normal = (b - a).cross(c - a).normalize_or_zero();
    if normal == Vector::ZERO {
        return None;
    }
    Some((a * weights[0] + b * weights[1] + c * weights[2], normal))
}

fn scale3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

/// Turns round `bounce` of the speed `was` had into the cloth, after the
/// stop took it: like on a body, a ball keeps that share of its speed off
/// the cloth. Slow touches (resting) don't bounce, so a ball comes to
/// rest.
fn bounce(
    walls: &ClothWalls,
    (x, v): (&Vector, &mut Vector),
    (was, gap): (Vector, f32),
    bounce: f32,
) {
    let Some((_, side, _)) = walls.nearest_hit(*x, TOUCH_RADII * gap) else {
        return;
    };
    let into = -was.dot(side);
    if into > REST_SPEED {
        *v += side * (bounce * into);
    }
}

/// Pulls a sticky particle within reach of the cloth onto it and holds it
/// there against sliding, as on a body (`particle_cohesion.rs`); `gap`
/// is how far off the cloth's points it rests. The triangle it held on,
/// if any.
fn cling(
    walls: &ClothWalls,
    (x, v): (&mut Vector, &mut Vector),
    (radius, gap, mass): (f32, f32, f32),
    (cohesion, friction): (f32, f32),
    h: f32,
) -> Option<Hit> {
    let (point, side, hit) = walls.nearest_hit(*x, gap + radius * REACH)?;
    let d = (*x - point).dot(side);
    if d <= 0.0 {
        return None;
    }
    // Towards the cloth; the cloth is held still for the step.
    let normal = -side;
    let pull = cohesion * std::f32::consts::PI * radius * radius * h;
    let relative = (-*v).to_array();
    let (along, hold, _) = grip(
        relative,
        normal.to_array(),
        (gap - d) / h,
        mass,
        (pull, friction),
    );
    let change = (normal * along + Vector::from_array(hold)) / mass;
    *v += change;
    *x += change * h;
    Some(hit)
}
