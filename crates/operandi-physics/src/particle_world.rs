//! Stepping particles (stage 4). [`crate::Simulation`] runs it after the
//! rigid solver has stepped a frame: the bodies' poses at the frame before
//! and now are blended per substep, so particles bounce off moving bodies
//! too. Particles don't push bodies back yet (one way).
//!
//! The whole state lives in [`ParticleFrame`]s, so a cached frame is also
//! the particles' checkpoint and a resumed run gives bit for bit the
//! frames of a straight one.

use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::parry::bounding_volume::BoundingVolume;
use rapier3d::prelude::SharedShape;

use crate::error::Result;
use crate::forces::{ForceField, Probe};
use crate::particles::{
    EmitterDesc, EmitterSource, ParticleFrame, ParticleSystemDesc, ParticleSystemId,
};
use crate::rapier_solver::{rapier_pose, shared_shape};
use crate::results::{BodyState, FrameState};
use crate::setup::{BodyId, Pose, Quat, SimSetup, Vec3};
use crate::shape_cache::ShapeCache;

/// A particle counts as hitting a body (for events and Die on Hit) when it
/// comes in at least this fast, m/s; slower touches are resting contact.
const HIT_SPEED: f32 = 0.5;
/// The part of a solid ball's slip that one friction impulse per mass
/// removes when it stops the slip outright (2/7: linear and turning
/// share it, with I = 2/5 m r²).
const ROLL_SHARE: f32 = 2.0 / 7.0;

/// The graphics card's frame step (stage 7).
#[cfg(feature = "gpu")]
#[path = "particle_world_gpu.rs"]
mod gpu_step;

/// One body collider as particles see it.
struct ParticleCollider {
    body: BodyId,
    shape: SharedShape,
    offset: RPose,
    /// The shape as the graphics card knows it; `None` for shapes only the
    /// CPU path collides with.
    #[cfg(feature = "gpu")]
    gpu: Option<crate::particle_gpu::GpuShape>,
}

/// A surface emitter's triangles with their running area, for picking.
struct SurfacePick {
    system: usize,
    emitter: usize,
    cumulative: Vec<f32>,
}

pub(crate) struct ParticleWorld {
    systems: Vec<ParticleSystemDesc>,
    colliders: Vec<ParticleCollider>,
    surfaces: Vec<SurfacePick>,
    forces: ForceField,
    gravity: Vec3,
    frame_seconds: f32,
    substeps: u32,
    /// The graphics card, when the solver computes there (stage 7).
    #[cfg(feature = "gpu")]
    gpu: Option<std::sync::Arc<crate::particle_gpu::Gpu>>,
    /// Which systems the graphics card can step: no force reaches them
    /// and they collide only with spheres, boxes and capsules.
    #[cfg(feature = "gpu")]
    on_gpu: Vec<bool>,
}

/// What happened in the rigid step into this frame that emitters use:
/// a new contact, or (`broke`) a constraint breaking.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Impact {
    pub point: Vec3,
    pub impulse: f32,
    /// A break's piece velocity, m/s (zero for a contact).
    pub velocity: Vec3,
    pub broke: bool,
}

impl ParticleWorld {
    /// `None` when the setup has no particle systems.
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Result<Option<ParticleWorld>> {
        if setup.particles.is_empty() {
            return Ok(None);
        }
        let mut systems = setup.particles.clone();
        systems.sort_by_key(|s| s.id);
        for s in &mut systems {
            s.emitters.sort_by_key(|e| e.id);
        }
        let colliders: Vec<ParticleCollider> = setup
            .colliders
            .iter()
            .filter_map(|c| {
                let shape = shapes.get_or_build(&c.shape, || shared_shape(&c.shape))?;
                Some(ParticleCollider {
                    body: c.body,
                    shape,
                    offset: rapier_pose(c.offset),
                    #[cfg(feature = "gpu")]
                    gpu: crate::particle_gpu::GpuShape::of(&c.shape),
                })
            })
            .collect();
        let mut surfaces = Vec::new();
        for (si, s) in systems.iter().enumerate() {
            for (ei, e) in s.emitters.iter().enumerate() {
                if let EmitterSource::Surface { triangles } = &e.source {
                    let mut total = 0.0;
                    let cumulative = triangles
                        .iter()
                        .map(|t| {
                            total += length(cross(sub(t[1], t[0]), sub(t[2], t[0]))) * 0.5;
                            total
                        })
                        .collect();
                    surfaces.push(SurfacePick {
                        system: si,
                        emitter: ei,
                        cumulative,
                    });
                }
            }
        }
        let s = &setup.settings;
        let forces = ForceField::new(
            &setup.forces,
            &[],
            s.frame_rate.frame_seconds(),
            s.frame_start,
        );
        #[cfg(feature = "gpu")]
        let (gpu, on_gpu) = {
            let gpu = (s.compute == crate::setup::Compute::Gpu)
                .then(crate::particle_gpu::gpu)
                .flatten();
            let on_gpu = systems
                .iter()
                .map(|sys| {
                    gpu.is_some()
                        && !forces.reaches(BodyId(sys.id.0))
                        && (!sys.collide || colliders.iter().all(|c| c.gpu.is_some()))
                })
                .collect();
            (gpu, on_gpu)
        };
        Ok(Some(ParticleWorld {
            systems,
            colliders,
            surfaces,
            forces,
            gravity: s.gravity,
            frame_seconds: s.frame_rate.frame_seconds() as f32,
            substeps: s.substeps.max(1),
            #[cfg(feature = "gpu")]
            gpu,
            #[cfg(feature = "gpu")]
            on_gpu,
        }))
    }

    /// Every system empty, as at the start frame.
    pub fn start(&self) -> Vec<ParticleFrame> {
        self.systems
            .iter()
            .map(|s| ParticleFrame {
                system: s.id,
                carry: s
                    .emitters
                    .iter()
                    .filter(|e| !e.source.is_event())
                    .map(|e| (e.id, 0.0))
                    .collect(),
                ..ParticleFrame::default()
            })
            .collect()
    }

    /// Steps every system from the frame before into `frame`. `before` and
    /// `now` are the bodies at those frames; `impacts` the rigid impacts
    /// of this step.
    pub fn step(
        &self,
        state: &mut [ParticleFrame],
        before: &FrameState,
        now: &FrameState,
        impacts: &[Impact],
        frame: i32,
    ) {
        // Event emitters read the hits and deaths of the step before.
        let last_hits: Vec<(ParticleSystemId, Vec<Vec3>, Vec<Vec3>)> = state
            .iter_mut()
            .map(|p| {
                (
                    p.system,
                    std::mem::take(&mut p.hits),
                    std::mem::take(&mut p.deaths),
                )
            })
            .collect();
        let h = self.frame_seconds / self.substeps as f32;
        let colliders: Vec<_> = (0..self.substeps)
            .map(|k| self.collider_poses(before, now, (k + 1) as f32 / self.substeps as f32))
            .collect();
        // Systems don't touch each other within a step (event emitters
        // read the step before), so each runs all its substeps in turn.
        for (si, system) in self.systems.iter().enumerate() {
            let p = &mut state[si];
            #[cfg(feature = "gpu")]
            if self.step_on_gpu(si, p, frame, impacts, &last_hits, &colliders, h) {
                continue;
            }
            let cap = system.max_particles as usize;
            for k in 0..self.substeps {
                let t0 = k as f32 / self.substeps as f32;
                let t1 = (k + 1) as f32 / self.substeps as f32;
                if k == 0 {
                    self.emit_events(si, p, frame, impacts, &last_hits, cap);
                }
                self.emit_timed(si, p, frame, t0, h, k == 0, cap);
                self.move_particles(system, p, frame, t1, h);
                if system.collide {
                    self.collide(system, p, &colliders[k as usize]);
                }
                age(p, h);
            }
        }
    }

    /// The graphics card's path, when it steps any system.
    #[cfg(feature = "gpu")]
    pub fn compute_path(&self) -> Option<crate::solver::ComputePath> {
        let gpu = self.gpu.as_ref()?;
        self.on_gpu.iter().any(|&on| on).then(|| gpu.path())
    }

    /// Every collider's pose at `t` through the step, its bounding box and
    /// its body's velocity.
    fn collider_poses(
        &self,
        before: &FrameState,
        now: &FrameState,
        t: f32,
    ) -> Vec<(usize, RPose, Vector, Vector)> {
        self.colliders
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let b = now.body(c.body)?;
                let a = before.body(c.body).unwrap_or(b);
                let body = blend(a, b, t);
                let pose = body * c.offset;
                Some((
                    i,
                    pose,
                    vector(b.velocity.linear),
                    vector(b.velocity.angular),
                ))
            })
            .collect()
    }

    /// The emitter's frame `t` through the step into `frame`, and how fast
    /// it moves.
    fn emitter_at(&self, e: &EmitterDesc, frame: i32, t: f32) -> (Pose, Vec3) {
        let a = e.frame_at(frame - 1);
        let b = e.frame_at(frame);
        let pose = our_pose(&blend_poses(a, b, t));
        let velocity = scale(sub(b.position, a.position), 1.0 / self.frame_seconds);
        (pose, velocity)
    }

    /// Burst and rate emitters for one substep; no more than `cap`
    /// particles live at once.
    #[allow(clippy::too_many_arguments)]
    fn emit_timed(
        &self,
        si: usize,
        p: &mut ParticleFrame,
        frame: i32,
        t: f32,
        h: f32,
        first: bool,
        cap: usize,
    ) {
        let system = &self.systems[si];
        for (ei, e) in system.emitters.iter().enumerate() {
            if e.source.is_event() || !(e.start..=e.end).contains(&frame) {
                continue;
            }
            let Some(slot) = p.carry.iter().position(|(id, _)| *id == e.id) else {
                continue;
            };
            let mut count = 0u32;
            if first && frame == e.start {
                count += e.burst;
            }
            let carry = p.carry[slot].1 + e.rate_at(frame) * h;
            let whole = carry.floor();
            p.carry[slot].1 = carry - whole;
            count = count.saturating_add(whole as u32);
            let (pose, velocity) = self.emitter_at(e, frame, t);
            for _ in 0..count {
                let r = Rand::new(system.seed, p.next_id);
                let (at, dir) = self.sample_source(si, ei, e, &r);
                let at = add(pose.position, rotate(pose.rotation, at));
                let dir = rotate(pose.rotation, dir);
                spawn(
                    system,
                    e,
                    p,
                    at,
                    dir,
                    scale(velocity, e.inherit),
                    pose.rotation,
                    cap,
                );
            }
        }
    }

    /// Event emitters, once per frame at its first substep.
    fn emit_events(
        &self,
        si: usize,
        p: &mut ParticleFrame,
        frame: i32,
        impacts: &[Impact],
        last: &[(ParticleSystemId, Vec<Vec3>, Vec<Vec3>)],
        cap: usize,
    ) {
        let system = &self.systems[si];
        for e in &system.emitters {
            if !(e.start..=e.end).contains(&frame) {
                continue;
            }
            let points: Vec<(Vec3, Vec3)> = match &e.source {
                EmitterSource::Impacts { min_impulse } => impacts
                    .iter()
                    .filter(|i| !i.broke && i.impulse >= *min_impulse)
                    .map(|i| (i.point, [0.0; 3]))
                    .collect(),
                EmitterSource::Breaks => impacts
                    .iter()
                    .filter(|i| i.broke)
                    .map(|i| (i.point, scale(i.velocity, e.inherit)))
                    .collect(),
                EmitterSource::ParticleHits { system } => last
                    .iter()
                    .find(|(s, _, _)| s == system)
                    .map(|(_, hits, _)| still(hits))
                    .unwrap_or_default(),
                EmitterSource::ParticleDeaths { system } => last
                    .iter()
                    .find(|(s, _, _)| s == system)
                    .map(|(_, _, deaths)| still(deaths))
                    .unwrap_or_default(),
                _ => continue,
            };
            let (pose, _) = self.emitter_at(e, frame, 0.0);
            let per_event = e.rate_at(frame).round() as u32;
            for (at, moving) in points {
                for _ in 0..per_event {
                    let r = Rand::new(system.seed, p.next_id);
                    let dir = cone(rotate(pose.rotation, [0.0, 1.0, 0.0]), e.spread, &r);
                    spawn(system, e, p, at, dir, moving, pose.rotation, cap);
                }
            }
        }
    }

    /// A new particle's place and direction in the emitter's space.
    fn sample_source(&self, si: usize, ei: usize, e: &EmitterDesc, r: &Rand) -> (Vec3, Vec3) {
        let up = [0.0, 1.0, 0.0];
        let (u, v, w) = (r.get(1), r.get(2), r.get(3));
        let (at, normal) = match &e.source {
            EmitterSource::Sphere { radius } => {
                let d = uniform_direction(u, v);
                (scale(d, radius * w.cbrt()), up)
            }
            EmitterSource::Box { half_extents: b } => (
                [
                    (u * 2.0 - 1.0) * b[0],
                    (v * 2.0 - 1.0) * b[1],
                    (w * 2.0 - 1.0) * b[2],
                ],
                up,
            ),
            EmitterSource::Disc { radius } => {
                let a = u * std::f32::consts::TAU;
                let d = radius * v.sqrt();
                ([d * a.cos(), 0.0, d * a.sin()], up)
            }
            EmitterSource::Surface { triangles } => {
                let pick = self
                    .surfaces
                    .iter()
                    .find(|s| s.system == si && s.emitter == ei);
                let i = pick.map_or(0, |s| {
                    let total = s.cumulative.last().copied().unwrap_or(0.0);
                    let target = u * total;
                    s.cumulative
                        .partition_point(|&c| c <= target)
                        .min(triangles.len() - 1)
                });
                let [a, b, c] = triangles[i];
                let (mut s, mut t) = (v, w);
                if s + t > 1.0 {
                    s = 1.0 - s;
                    t = 1.0 - t;
                }
                let at = add(a, add(scale(sub(b, a), s), scale(sub(c, a), t)));
                let n = normalized(cross(sub(b, a), sub(c, a)));
                (at, if n == [0.0; 3] { up } else { n })
            }
            _ => ([0.0; 3], up),
        };
        (at, cone(normal, e.spread, r))
    }

    /// Gravity, drag, forces and the move for one substep.
    fn move_particles(
        &self,
        s: &ParticleSystemDesc,
        p: &mut ParticleFrame,
        frame: i32,
        t: f32,
        h: f32,
    ) {
        let g = scale(self.gravity, s.gravity_scale * h);
        let pushes = if self.forces.is_empty() || p.is_empty() {
            Vec::new()
        } else {
            let probes: Vec<Probe> = (0..p.len())
                .map(|i| Probe {
                    id: BodyId(s.id.0),
                    com: p.positions[i],
                    origin: p.positions[i],
                    rotation: p.orientations[i],
                    linear: p.velocities[i],
                    angular: p.spins[i],
                    mass: s.mass * p.scales[i].powi(3),
                })
                .collect();
            self.forces.pushes_on_points(&probes, frame, t, h)
        };
        let drag = 1.0 / (1.0 + s.drag * h);
        for i in 0..p.len() {
            let mut v = add(p.velocities[i], g);
            if let Some(push) = pushes.get(i) {
                v = add(v, push.linear);
                p.spins[i] = add(p.spins[i], push.angular);
            }
            v = scale(v, drag);
            p.velocities[i] = v;
            p.positions[i] = add(p.positions[i], scale(v, h));
            p.orientations[i] = integrate(p.orientations[i], p.spins[i], h);
        }
    }

    // Several lists are read and written by the same index.
    #[allow(clippy::needless_range_loop)]
    /// Pushes particles out of bodies and bounces them off: the normal
    /// speed turns round times Bounce, friction slows the sliding part
    /// (Coulomb), and with Roll on the particle turns as if rolling.
    fn collide(
        &self,
        s: &ParticleSystemDesc,
        p: &mut ParticleFrame,
        colliders: &[(usize, RPose, Vector, Vector)],
    ) {
        let boxes: Vec<_> = colliders
            .iter()
            .map(|(i, pose, _, _)| self.colliders[*i].shape.compute_aabb(pose))
            .collect();
        let mut keep = vec![true; p.len()];
        let mut any_dead = false;
        for i in 0..p.len() {
            let radius = s.radius * p.scales[i];
            let mut x = vector(p.positions[i]);
            let mut v = vector(p.velocities[i]);
            let mut hit = false;
            for (k, (ci, pose, lin, ang)) in colliders.iter().enumerate() {
                let reach = boxes[k].loosened(radius);
                if !reach.contains_local_point(x) {
                    continue;
                }
                let c = &self.colliders[*ci];
                let proj = c.shape.project_point(pose, x, false);
                let offset = x - proj.point;
                let distance = offset.length();
                let (normal, depth) = if proj.is_inside {
                    if distance <= f32::EPSILON {
                        continue;
                    }
                    (-offset / distance, radius + distance)
                } else if distance < radius && distance > f32::EPSILON {
                    (offset / distance, radius - distance)
                } else {
                    continue;
                };
                x += normal * depth;
                // The body's surface velocity where the particle touches it.
                let body_v = *lin + ang.cross(proj.point - pose.translation);
                let rel = v - body_v;
                let vn = rel.dot(normal);
                if vn >= 0.0 {
                    continue;
                }
                if -vn > HIT_SPEED {
                    hit = true;
                }
                let bounce = s.bounce;
                let tangent = rel - normal * vn;
                // The most friction can take off the sliding, per mass.
                let most = s.friction * (1.0 + bounce) * -vn;
                let tangent = if s.roll {
                    // A solid ball: friction works on the slip of the
                    // touching point and turns the ball until it rolls.
                    let w = vector(p.spins[i]);
                    let touch = -normal * radius;
                    let slip = tangent + w.cross(touch);
                    let slip = slip - normal * slip.dot(normal);
                    let slip_len = slip.length();
                    if slip_len > f32::EPSILON {
                        let j = (slip_len * ROLL_SHARE).min(most);
                        let dir = slip / slip_len;
                        let w = w + touch.cross(-dir * j) * (2.5 / (radius * radius));
                        p.spins[i] = [w.x, w.y, w.z];
                        tangent - dir * j
                    } else {
                        tangent
                    }
                } else {
                    let t_len = tangent.length();
                    if t_len > f32::EPSILON {
                        tangent * ((t_len - most.min(t_len)) / t_len)
                    } else {
                        tangent
                    }
                };
                v = body_v + tangent - normal * (vn * bounce);
            }
            p.positions[i] = [x.x, x.y, x.z];
            p.velocities[i] = [v.x, v.y, v.z];
            if hit {
                p.hits.push(p.positions[i]);
                if s.die_on_hit {
                    keep[i] = false;
                    any_dead = true;
                    p.deaths.push(p.positions[i]);
                }
            }
        }
        if any_dead {
            p.retain(&keep);
        }
    }
}

/// Adds one particle, unless `cap` particles live already.
#[allow(clippy::too_many_arguments)]
fn spawn(
    s: &ParticleSystemDesc,
    e: &EmitterDesc,
    p: &mut ParticleFrame,
    at: Vec3,
    dir: Vec3,
    inherited: Vec3,
    rotation: Quat,
    cap: usize,
) {
    let id = p.next_id;
    p.next_id += 1;
    if p.len() >= cap {
        return;
    }
    let r = Rand::new(s.seed, id);
    let speed = e.speed * (1.0 - e.speed_random * r.get(4));
    let lifetime = e.lifetime * (1.0 - e.lifetime_random * r.get(5));
    let size = e.size * (1.0 - e.size_random * r.get(6));
    let spin = scale(uniform_direction(r.get(7), r.get(8)), e.spin * r.get(9));
    let orientation = if e.random_rotation {
        uniform_rotation(r.get(10), r.get(11), r.get(12))
    } else {
        rotation
    };
    p.ids.push(id);
    p.positions.push(at);
    p.velocities.push(add(scale(dir, speed), inherited));
    p.orientations.push(orientation);
    p.spins.push(spin);
    p.scales.push(size);
    p.ages.push(0.0);
    p.lifetimes.push(lifetime);
    p.prototypes
        .push((r.bits(13) % u64::from(s.prototypes)) as u32);
}

/// Ages particles and removes the ones whose life is over.
#[allow(clippy::needless_range_loop)] // several lists, one index
fn age(p: &mut ParticleFrame, h: f32) {
    let mut keep = vec![true; p.len()];
    let mut any = false;
    for i in 0..p.len() {
        p.ages[i] += h;
        if p.lifetimes[i] > 0.0 && p.ages[i] >= p.lifetimes[i] {
            keep[i] = false;
            any = true;
            p.deaths.push(p.positions[i]);
        }
    }
    if any {
        p.retain(&keep);
    }
}

/// Counter-based randomness: the same numbers for the same seed and id on
/// every machine.
struct Rand {
    base: u64,
}

impl Rand {
    fn new(seed: u64, id: u64) -> Rand {
        Rand {
            base: mix(seed ^ mix(id.wrapping_add(0x9e37_79b9_7f4a_7c15))),
        }
    }
    fn bits(&self, channel: u64) -> u64 {
        mix(self.base ^ channel.wrapping_mul(0xbf58_476d_1ce4_e5b9))
    }
    /// 0 to just under 1.
    fn get(&self, channel: u64) -> f32 {
        (self.bits(channel) >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// SplitMix64's finaliser.
/// Constraint `id` breaking in the step into `now`: where its joint is
/// now (its start point carried along by body A) and A's velocity there.
pub(crate) fn crack(
    setup: &SimSetup,
    id: crate::constraint::ConstraintId,
    now: &FrameState,
) -> Option<Impact> {
    let c = setup.constraints.iter().find(|c| c.id == id)?;
    let start = setup.bodies.iter().find(|b| b.id == c.body_a)?.start_pose;
    let body = now.body(c.body_a)?;
    let start = rapier_pose(start);
    let then = rapier_pose(body.pose);
    let point = then * (start.inverse() * vector(c.frame.position));
    let arm = point - then.translation;
    let spin = vector(body.velocity.angular).cross(arm);
    let velocity = vector(body.velocity.linear) + spin;
    Some(Impact {
        point: [point.x, point.y, point.z],
        impulse: 0.0,
        velocity: [velocity.x, velocity.y, velocity.z],
        broke: true,
    })
}

/// Event points that give their particles no velocity of their own.
fn still(points: &[Vec3]) -> Vec<(Vec3, Vec3)> {
    points.iter().map(|&p| (p, [0.0; 3])).collect()
}

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn uniform_direction(u: f32, v: f32) -> Vec3 {
    let z = u * 2.0 - 1.0;
    let r = (1.0 - z * z).max(0.0).sqrt();
    let a = v * std::f32::consts::TAU;
    [r * a.cos(), r * a.sin(), z]
}

/// A uniformly random rotation (Shoemake).
fn uniform_rotation(u1: f32, u2: f32, u3: f32) -> Quat {
    let a = (1.0 - u1).sqrt();
    let b = u1.sqrt();
    let (t2, t3) = (u2 * std::f32::consts::TAU, u3 * std::f32::consts::TAU);
    [a * t2.sin(), a * t2.cos(), b * t3.sin(), b * t3.cos()]
}

/// A direction within `spread` radians of `axis`, even over the cap.
fn cone(axis: Vec3, spread: f32, r: &Rand) -> Vec3 {
    let cos_max = spread.cos();
    let cos_t = 1.0 - r.get(14) * (1.0 - cos_max);
    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    let phi = r.get(15) * std::f32::consts::TAU;
    let (a, b) = basis(axis);
    add(
        scale(axis, cos_t),
        add(scale(a, sin_t * phi.cos()), scale(b, sin_t * phi.sin())),
    )
}

/// Two directions square to `n` and each other.
fn basis(n: Vec3) -> (Vec3, Vec3) {
    let other = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let a = normalized(cross(n, other));
    (a, cross(n, a))
}

/// The rotation after spinning at `w` rad/s for `h` seconds.
fn integrate(q: Quat, w: Vec3, h: f32) -> Quat {
    if w == [0.0; 3] {
        return q;
    }
    let [x, y, z, s] = q;
    let half = 0.5 * h;
    let dq = [
        half * (w[0] * s + w[1] * z - w[2] * y),
        half * (w[1] * s + w[2] * x - w[0] * z),
        half * (w[2] * s + w[0] * y - w[1] * x),
        half * (-w[0] * x - w[1] * y - w[2] * z),
    ];
    let n = [x + dq[0], y + dq[1], z + dq[2], s + dq[3]];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2] + n[3] * n[3]).sqrt();
    [n[0] / l, n[1] / l, n[2] / l, n[3] / l]
}

pub(crate) fn blend(a: &BodyState, b: &BodyState, t: f32) -> RPose {
    blend_poses(a.pose, b.pose, t)
}

pub(crate) fn blend_poses(a: Pose, b: Pose, t: f32) -> RPose {
    let a = rapier_pose(a);
    let b = rapier_pose(b);
    RPose::from_parts(
        a.translation.lerp(b.translation, t),
        a.rotation.slerp(b.rotation, t),
    )
}

fn our_pose(pose: &RPose) -> Pose {
    let q = pose.rotation;
    Pose {
        position: [pose.translation.x, pose.translation.y, pose.translation.z],
        rotation: [q.x, q.y, q.z, q.w],
    }
}

fn vector(v: Vec3) -> Vector {
    Vector::new(v[0], v[1], v[2])
}

fn rotate(q: Quat, v: Vec3) -> Vec3 {
    crate::forces::rotate(q, v)
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: Vec3, s: f32) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn length(a: Vec3) -> f32 {
    dot(a, a).sqrt()
}
fn normalized(a: Vec3) -> Vec3 {
    let l = length(a);
    if l > 1.0e-9 {
        scale(a, 1.0 / l)
    } else {
        [0.0; 3]
    }
}
