//! Stepping particles (stage 4). [`crate::Simulation`] runs it after the
//! rigid solver has stepped a frame: the bodies' poses at the frame before
//! and now are blended per substep, so particles bounce off moving bodies
//! too. With `push_bodies` a system pushes the dynamic bodies it hits
//! back (`particle_couple.rs`).
//!
//! The whole state lives in [`ParticleFrame`]s, so a cached frame is also
//! the particles' checkpoint and a resumed run gives bit for bit the
//! frames of a straight one.

use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::parry::bounding_volume::BoundingVolume;
use rapier3d::prelude::SharedShape;

use crate::abort::Abort;
use crate::clock::Clock;
use crate::error::Result;
use crate::forces::{ForceField, Probe};
use crate::mpm_world::couple as carry;
use crate::mpm_world::{Mover, Pushed};
use crate::particles::{
    EmitterDesc, EmitterSource, ParticleFrame, ParticleSystemDesc, ParticleSystemId,
};
use crate::rapier_solver::{rapier_pose, shared_shape};
use crate::results::{BodyState, FrameState};
use crate::setup::{BodyId, Pose, Quat, SimSetup, Vec3};
use crate::shape_cache::ShapeCache;
use crate::values::{REMOVE, SLEEP, STICK, STUCK, STUCK_AT};
use crate::water_particles::{Floats, Sea};

/// A particle counts as hitting a body (for events and Die on Hit) when it
/// comes in at least this fast, m/s; slower touches are resting contact.
const HIT_SPEED: f32 = 0.5;
/// Keeps a Water Crests emitter's tries apart from its particles' own
/// random numbers.
const CREST_SALT: u64 = 0x63e5_7a11_0f0a_3c21;
/// The part of a solid ball's slip that one friction impulse per mass
/// removes when it stops the slip outright (2/7: linear and turning
/// share it, with I = 2/5 m r²).
const ROLL_SHARE: f32 = 2.0 / 7.0;
/// Rolling resistance as a share of Friction: a rolling ball loses this
/// much of its speed per unit of pressing speed, so it comes to rest
/// instead of rolling on for ever (at Friction 0.5, a ball rolling at
/// 1 m/s on level ground stops after about half a metre).
const ROLL_RESIST: f32 = 0.2;

#[path = "particle_cloth.rs"]
mod cloth;
#[path = "particle_couple.rs"]
mod couple;
#[path = "particle_rope.rs"]
mod rope;
use couple::Reaction;

/// The graphics card's frame step (stage 7).
#[cfg(feature = "gpu")]
#[path = "particle_world_gpu.rs"]
mod gpu_step;

/// Emitters that emit from elements (plan section 9).
#[path = "element_emit.rs"]
pub(crate) mod element_emit;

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
    /// The water each Water Crests emitter reads, by system and emitter.
    seas: Vec<(usize, usize, Sea)>,
    /// The floating forces that lift particles (water_particles.rs).
    floats: Floats,
    forces: ForceField,
    gravity: Vec3,
    /// Simulated seconds of the step being taken: set by `pace` before
    /// each step, from `clock`.
    frame_seconds: f32,
    clock: Clock,
    substeps: u32,
    /// The dynamic bodies in id order, as `FrameState::body_values` has
    /// them (emitters that emit from bodies read them).
    dynamic_bodies: Vec<BodyId>,
    /// The cloths particles meet (`particle_cloth.rs`), where the frame
    /// before left them, and what the particles did to them this frame
    /// (per sheet, point and impulse).
    sheets: Vec<crate::flip_cloth::ClothSheet>,
    cloths: Vec<crate::cloth::ClothFrame>,
    cloth_pushes: std::sync::Mutex<Vec<(u32, u32, Vector)>>,
    /// The largest Thickness of those cloths: particles keep it off them.
    cloth_thickness: f32,
    /// The ropes particles meet (`particle_rope.rs`), each rope's
    /// Thickness, and what the particles did to them this frame.
    strands: Vec<crate::cloth_strands::Strand>,
    rope_thickness: Vec<(crate::cloth::ClothId, f32)>,
    rope_pushes: std::sync::Mutex<Vec<(crate::cloth::ClothId, u32, Vector)>>,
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

/// What event emitters read: the rigid impacts of this step, the hits and
/// deaths of every system in the step before (system, hits, deaths), and
/// the elements that emit (element_emit.rs).
#[derive(Clone, Copy)]
struct Events<'a> {
    impacts: &'a [Impact],
    last: &'a [(ParticleSystemId, Vec<Vec3>, Vec<Vec3>)],
    parents: &'a element_emit::Parents,
}

impl ParticleWorld {
    /// Takes the step length of the step into `frame` from the clock
    /// (slow motion, clock.rs). The stepper calls it before each step.
    pub fn pace(&mut self, frame: i32) {
        self.frame_seconds = self.clock.step_seconds(frame) as f32;
    }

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
        let mut seas = Vec::new();
        for (si, s) in systems.iter().enumerate() {
            for (ei, e) in s.emitters.iter().enumerate() {
                if let EmitterSource::Water { water, .. } = &e.source
                    && let Some(sea) = Sea::new(water, setup)?
                {
                    seas.push((si, ei, sea));
                }
            }
        }
        let floats = Floats::new(setup)?;
        let s = &setup.settings;
        let forces = ForceField::new(&setup.forces, &[], &Clock::new(s));
        let (sheets, cloth_thickness) = cloth::sheets_of(&setup.cloths);
        let (strands, rope_thickness) = rope::strands_of(&setup.cloths);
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
                        && !floats.reaches(sys.id)
                        && !(sys.emitters.iter())
                            .any(|e| matches!(e.source, EmitterSource::Water { .. }))
                        && sys.emitters.iter().all(|e| e.values.is_empty())
                        && !(sys.emitters.iter())
                            .any(|e| matches!(e.source, EmitterSource::Elements { .. }))
                        && !sys.keep_apart
                        && !sys.drag_by_size
                        && !(sys.push_bodies && sys.collide)
                        && !(sys.collide && !(sheets.is_empty() && strands.is_empty()))
                        && !(setup.rules.iter())
                            .any(|r| r.target == crate::rules::RuleTarget::Particles(sys.id))
                        && (!sys.collide || colliders.iter().all(|c| c.gpu.is_some()))
                })
                .collect();
            (gpu, on_gpu)
        };
        let mut dynamic_bodies: Vec<BodyId> = (setup.bodies.iter())
            .filter(|b| b.kind == crate::setup::BodyKind::Dynamic)
            .map(|b| b.id)
            .collect();
        dynamic_bodies.sort();
        Ok(Some(ParticleWorld {
            systems,
            colliders,
            surfaces,
            seas,
            floats,
            forces,
            gravity: s.gravity,
            frame_seconds: s.frame_rate.frame_seconds() as f32,
            clock: Clock::new(s),
            substeps: s.substeps.max(1),
            dynamic_bodies,
            sheets,
            cloths: Vec::new(),
            cloth_pushes: Default::default(),
            cloth_thickness,
            strands,
            rope_thickness,
            rope_pushes: Default::default(),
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

    /// Whether any system pushes bodies.
    pub fn pushes_bodies(&self) -> bool {
        (self.systems.iter()).any(|s| s.push_bodies && s.collide)
    }

    /// Steps every system from the frame before into `frame`. `before` and
    /// `now` are the bodies at those frames; `impacts` the rigid impacts
    /// of this step; `movers` the dynamic bodies as the solver left them,
    /// for the systems that push bodies; `parents` the elements that
    /// emit. Returns how far the particles
    /// pushed them, to be done in order. Told to give up by `abort`, it
    /// leaves between two substeps with the state part-way.
    pub fn step(
        &self,
        state: &mut [ParticleFrame],
        (before, now): (&FrameState, &FrameState),
        (impacts, parents): (&[Impact], &element_emit::Parents),
        mut movers: Vec<Mover>,
        (frame, rules, fields): (i32, &crate::rules::Rules, &crate::rule_fields::Fields),
        abort: &Abort,
    ) -> Vec<Pushed> {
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
        let poses = |now: &FrameState| -> Vec<_> {
            (0..self.substeps)
                .map(|k| self.collider_poses(before, now, (k + 1) as f32 / self.substeps as f32))
                .collect()
        };
        let mut colliders = poses(now);
        let mut pushes = Vec::new();
        // The next system meets the bodies where this one left them.
        let mut now = std::borrow::Cow::Borrowed(now);
        let events = Events {
            impacts,
            last: &last_hits,
            parents,
        };
        // Systems don't touch each other within a step (event emitters
        // read the step before), so each runs all its substeps in turn.
        for (si, system) in self.systems.iter().enumerate() {
            let p = &mut state[si];
            size_by_radius(system, p);
            crate::particle_cohesion::start_frame(p);
            let every_substep = rules.every_substep(system.id);
            let mut afloat = self.carry(system, p, (before, &now), &movers);
            #[cfg(feature = "gpu")]
            if afloat.is_empty()
                && !every_substep
                && self.step_on_gpu(si, p, frame, events, &colliders, h)
            {
                continue;
            }
            let cap = system.max_particles as usize;
            let walls = self.cloth_walls(system, p);
            let ropes = self.rope_pieces(system, p);
            for k in 0..self.substeps {
                if abort.asked() {
                    return pushes;
                }
                let t0 = k as f32 / self.substeps as f32;
                let t1 = (k + 1) as f32 / self.substeps as f32;
                if k == 0 {
                    self.emit_events(si, p, frame, events, cap);
                }
                self.emit_timed(si, p, frame, t0, h, k == 0, cap);
                // Where each particle starts the substep: Keep Apart and
                // cohesion move it too, not only its velocity.
                let starts = system.collide.then(|| p.positions.clone());
                self.move_particles(system, p, (frame, fields), t1, h);
                if system.keep_apart {
                    // Apart first: a hold sets the speed it needs, which
                    // Keep Apart's moves mustn't change after it.
                    keep_apart(system, p);
                    crate::particle_cohesion::cohere(system, p, h);
                }
                if system.collide && afloat.is_empty() {
                    let ways = (starts.as_deref(), h);
                    let keep = self.collide(system, p, &colliders[k as usize], ways, None);
                    self.stick_to_bodies(system, p, &colliders[k as usize], h);
                    self.keep_off_walls(p, &colliders[k as usize], starts.as_deref());
                    if let (Some(walls), Some(from)) = (&walls, &starts) {
                        self.meet_cloth(system, p, from, (walls, h));
                    }
                    if let Some(ropes) = &ropes {
                        self.meet_ropes(system, p, ropes);
                    }
                    retain(p, keep);
                } else if system.collide {
                    // With bodies carried, every body where this substep
                    // has it.
                    let posed = afloat.bodies_at((before, &now), t1, self.frame_seconds);
                    let posed = self.collider_poses(&posed, &posed, t1);
                    let bodies = self.colliders.iter().map(|c| c.body);
                    let mut reaction = Reaction::new(&afloat, bodies);
                    let reacting = Some((&afloat, &mut reaction));
                    let keep = self.collide(system, p, &posed, (starts.as_deref(), h), reacting);
                    let masses: Vec<f32> =
                        (p.scales.iter()).map(|s| system.mass * s.powi(3)).collect();
                    reaction.hand_over(&mut afloat, h, &masses, p);
                    self.stick_to_bodies(system, p, &posed, h);
                    self.keep_off_walls(p, &posed, starts.as_deref());
                    if let (Some(walls), Some(from)) = (&walls, &starts) {
                        self.meet_cloth(system, p, from, (walls, h));
                    }
                    if let Some(ropes) = &ropes {
                        self.meet_ropes(system, p, ropes);
                    }
                    retain(p, keep);
                }
                age(p, h);
                if every_substep {
                    rules.apply_particles_substep(p, (frame, fields), (k, t1, h));
                }
                remove_marked(p);
            }
            if afloat.is_empty() {
                continue;
            }
            let pushed = carry::pushes(&afloat.carried, &movers, |m| self.wakes_at(m));
            if !pushed.is_empty() {
                carry::move_on(&pushed, &mut movers, now.to_mut());
                pushes.extend(pushed);
                colliders = poses(&now);
            }
        }
        crate::particle_cohesion::between(&self.systems, state, self.frame_seconds);
        pushes
    }

    /// Holds sticky particles to the bodies `colliders` within reach of
    /// them (`particle_cohesion.rs`).
    fn stick_to_bodies(
        &self,
        s: &ParticleSystemDesc,
        p: &mut ParticleFrame,
        colliders: &[(usize, RPose, Vector, Vector)],
        h: f32,
    ) {
        if p.values.get(crate::values::COHESION).is_none() {
            return;
        }
        let bodies: Vec<crate::particle_cohesion::Surface> = (colliders.iter())
            .map(|(ci, pose, lin, ang)| (&self.colliders[*ci].shape, *pose, *lin, *ang))
            .collect();
        crate::particle_cohesion::cohere_bodies(s, p, &bodies, h);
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
            if let EmitterSource::Water { .. } = &e.source {
                self.emit_crests((si, ei), p, (frame, t), (pose, count), cap);
                continue;
            }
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

    /// A Water Crests emitter's `count` tries at `t` through the step into
    /// `frame`: each picks a point of its square and emits there as
    /// strongly as the water foams.
    fn emit_crests(
        &self,
        (si, ei): (usize, usize),
        p: &mut ParticleFrame,
        (frame, t): (i32, f32),
        (pose, count): (Pose, u32),
        cap: usize,
    ) {
        let system = &self.systems[si];
        let e = &system.emitters[ei];
        let EmitterSource::Water {
            half_extents: [hx, hz],
            threshold,
            ..
        } = &e.source
        else {
            return;
        };
        let Some((_, _, sea)) = self.seas.iter().find(|(s, i, _)| *s == si && *i == ei) else {
            return;
        };
        let span = sea.span(frame, self.water_speed(frame));
        // Tries are numbered within the step, so each picks its own point
        // whether or not the ones before emitted.
        let salt = (frame as u64) << 32 ^ u64::from(t.to_bits()) ^ e.id.0.rotate_left(17);
        for k in 0..u64::from(count) {
            let r = Rand::new(system.seed ^ CREST_SALT, salt.wrapping_add(k << 8));
            let local = [
                (r.get(1) * 2.0 - 1.0) * hx,
                0.0,
                (r.get(2) * 2.0 - 1.0) * hz,
            ];
            let at = add(pose.position, rotate(pose.rotation, local));
            let Some(water) = span.sample(at[0], at[2], t) else {
                continue;
            };
            if r.get(3) >= crate::water_particles::crest(&water, *threshold) {
                continue;
            }
            let r = Rand::new(system.seed, p.next_id);
            let dir = cone(water.normal, e.spread, &r);
            let at = [at[0], water.height, at[2]];
            let carried = scale(water.velocity, e.inherit);
            spawn(system, e, p, at, dir, carried, pose.rotation, cap);
        }
    }

    /// How much faster than real the sea's water moves in the step into
    /// `frame` (slow motion, water_float_world.rs).
    fn water_speed(&self, frame: i32) -> f32 {
        (1.0 / self.clock.scale(frame)) as f32
    }

    /// Event emitters, once per frame at its first substep.
    fn emit_events(
        &self,
        si: usize,
        p: &mut ParticleFrame,
        frame: i32,
        events: Events,
        cap: usize,
    ) {
        let Events {
            impacts,
            last,
            parents,
        } = events;
        let system = &self.systems[si];
        for e in &system.emitters {
            if !(e.start..=e.end).contains(&frame) {
                continue;
            }
            let points: Vec<(Vec3, Vec3)> = match &e.source {
                EmitterSource::Elements { .. } => {
                    let (pose, _) = self.emitter_at(e, frame, 0.0);
                    let aim = element_emit::aim(pose.rotation);
                    let rate = e.rate_at(frame);
                    element_emit::emit((system, e), p, (frame, rate), aim, parents, cap);
                    continue;
                }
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

    /// Gravity, drag, forces and the move for one substep; `air` holds
    /// the smoke Flow forces read.
    fn move_particles(
        &self,
        s: &ParticleSystemDesc,
        p: &mut ParticleFrame,
        (frame, air): (i32, &crate::rule_fields::Fields),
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
            self.forces
                .pushes_on_points(&probes, (Some(&p.values), air), frame, t, h)
        };
        for i in 0..p.len() {
            if p.values.value(SLEEP, i) > 0.5 {
                p.velocities[i] = [0.0; 3];
                continue;
            }
            if p.values.value(STUCK, i) > 0.0 {
                // It rides its body: collide() puts it back on it.
                continue;
            }
            let mut v = add(p.velocities[i], g);
            if let Some(push) = pushes.get(i) {
                v = add(v, push.linear);
                p.spins[i] = add(p.spins[i], push.angular);
            }
            v = scale(v, 1.0 / (1.0 + drag_rate(s, p.scales[i]) * h));
            p.velocities[i] = v;
            p.positions[i] = add(p.positions[i], scale(v, h));
            p.orientations[i] = integrate(p.orientations[i], p.spins[i], h);
        }
        if self.floats.reaches(s.id) {
            let gravity = scale(self.gravity, s.gravity_scale);
            let water = (gravity, self.water_speed(frame));
            self.floats.push(s, p, (frame, t, h), water);
        }
    }

    // Several lists are read and written by the same index.
    #[allow(clippy::needless_range_loop)]
    /// Pushes particles out of bodies and bounces them off: the normal
    /// speed turns round times Bounce, friction slows the sliding part
    /// (Coulomb), and with Roll on the particle turns as if rolling.
    /// With `reacting`, the carried bodies take what they give the
    /// particles (`particle_couple.rs`). Returns which particles live on
    /// (Die on Hit), `None` when all do.
    fn collide(
        &self,
        s: &ParticleSystemDesc,
        p: &mut ParticleFrame,
        colliders: &[(usize, RPose, Vector, Vector)],
        (starts, h): (Option<&[Vec3]>, f32),
        mut reacting: Option<(&crate::carry::Afloat, &mut Reaction)>,
    ) -> Option<Vec<bool>> {
        let boxes: Vec<_> = colliders
            .iter()
            .map(|(i, pose, _, _)| self.colliders[*i].shape.compute_aabb(pose))
            .collect();
        let mut keep = vec![true; p.len()];
        let mut any_dead = false;
        for i in 0..p.len() {
            if p.values.value(SLEEP, i) > 0.5 || ride(p, i, colliders) {
                continue;
            }
            let radius = s.radius * p.scales[i];
            let mut x = vector(p.positions[i]);
            let mut v = vector(p.velocities[i]);
            // Where it was before this substep's move.
            let from = (starts.and_then(|s| s.get(i))).map_or(x - v * h, |&s| vector(s));
            let mut hit = false;
            let stick = p.values.value(STICK, i);
            for (k, (ci, pose, lin, ang)) in colliders.iter().enumerate() {
                let reach = boxes[k].loosened(radius);
                let c = &self.colliders[*ci];
                // A fast particle can pass a thin body within one
                // substep, and one pushed by its neighbours can pass a
                // wall with no inside by less than its radius: it goes
                // back to where it first met it.
                if let Some(at) = first_touch(&c.shape, pose, &reach, from, x, radius) {
                    x = at;
                } else if !reach.contains_local_point(x) {
                    continue;
                }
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
                let was = v;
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
                    let (tangent, w) = if slip_len > f32::EPSILON {
                        let j = (slip_len * ROLL_SHARE).min(most);
                        let dir = slip / slip_len;
                        let w = w + touch.cross(-dir * j) * (2.5 / (radius * radius));
                        (tangent - dir * j, w)
                    } else {
                        (tangent, w)
                    };
                    // Rolling resistance slows the roll and the turn alike.
                    let t_len = tangent.length();
                    let keep = if t_len > f32::EPSILON {
                        (t_len - (ROLL_RESIST * most).min(t_len)) / t_len
                    } else {
                        1.0
                    };
                    let w = w * keep;
                    p.spins[i] = [w.x, w.y, w.z];
                    tangent * keep
                } else {
                    let t_len = tangent.length();
                    if t_len > f32::EPSILON {
                        tangent * ((t_len - most.min(t_len)) / t_len)
                    } else {
                        tangent
                    }
                };
                v = body_v + tangent - normal * (vn * bounce);
                let mut react = |v: Vector| {
                    if let Some((afloat, reaction)) = reacting.as_mut()
                        && reaction.carries(*ci)
                    {
                        let mass = s.mass * p.scales[i].powi(3);
                        reaction.add(afloat, *ci, (i, mass), proj.point, (v - was) * mass);
                    }
                };
                if stick >= 1.0 {
                    // Held where it touched: it rides the body from here.
                    v = body_v;
                    react(v);
                    let local = pose.inverse() * x;
                    let n = p.len();
                    p.values.set(STUCK, i, n, (*ci + 1) as f32);
                    for (a, name) in STUCK_AT.iter().enumerate() {
                        p.values.set(name, i, n, local[a]);
                    }
                    break;
                }
                if stick > 0.0 {
                    v = body_v + (v - body_v) * (1.0 - stick);
                }
                react(v);
            }
            if starts.is_some() && self.passes_a_wall(colliders, &boxes, from, x) {
                // Pushed through where two faces meet: back where it was.
                (x, v) = (from, Vector::ZERO);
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
        any_dead.then_some(keep)
    }
}

impl ParticleWorld {
    /// Puts a sticky particle back where it started the substep when its
    /// hold on a wall pulled it through to the other side.
    fn keep_off_walls(
        &self,
        p: &mut ParticleFrame,
        colliders: &[(usize, RPose, Vector, Vector)],
        starts: Option<&[Vec3]>,
    ) {
        let Some(starts) = starts else {
            return;
        };
        if p.values.get(crate::values::COHESION).is_none() {
            return;
        }
        let boxes: Vec<_> = colliders
            .iter()
            .map(|(i, pose, _, _)| self.colliders[*i].shape.compute_aabb(pose))
            .collect();
        for (i, start) in starts.iter().enumerate().take(p.len()) {
            if p.values.value(STUCK, i) > 0.0 {
                continue; // riding its body
            }
            let (from, to) = (vector(*start), vector(p.positions[i]));
            if self.passes_a_wall(colliders, &boxes, from, to) {
                p.positions[i] = *start;
                p.velocities[i] = [0.0; 3];
            }
        }
    }

    /// Whether the way from `from` to `to` still goes through one of
    /// `colliders` (`boxes` around them) after the pushes out of them.
    fn passes_a_wall(
        &self,
        colliders: &[(usize, RPose, Vector, Vector)],
        boxes: &[rapier3d::parry::bounding_volume::Aabb],
        from: Vector,
        to: Vector,
    ) -> bool {
        let travel = to - from;
        if travel.length() <= f32::EPSILON {
            return false;
        }
        let (lo, hi) = (from.min(to), from.max(to));
        let ray = rapier3d::parry::query::Ray::new(from, travel);
        (colliders.iter().zip(boxes)).any(|((ci, pose, _, _), b)| {
            !(hi.cmplt(b.mins).any() || lo.cmpgt(b.maxs).any())
                && (self.colliders[*ci].shape)
                    .cast_ray(pose, &ray, 1.0, false)
                    .is_some_and(|toi| toi > 0.0)
        })
    }
}

/// Keeps the particles `keep` says live on.
fn retain(p: &mut ParticleFrame, keep: Option<Vec<bool>>) {
    if let Some(keep) = keep {
        p.retain(&keep);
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
    p.values.push(p.ids.len(), &e.values);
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

/// Moves a stuck particle `i` along with its collider and gives it the
/// body's speed there. False when it isn't stuck; one whose collider is
/// gone, or that no longer sticks, comes free.
fn ride(p: &mut ParticleFrame, i: usize, colliders: &[(usize, RPose, Vector, Vector)]) -> bool {
    let stuck = p.values.value(STUCK, i);
    if stuck <= 0.0 {
        return false;
    }
    if stuck >= cloth::ON_CLOTH {
        // It rides a cloth (`particle_cloth.rs`).
        return true;
    }
    let ci = stuck as usize - 1;
    let on = colliders.iter().find(|c| c.0 == ci);
    let (Some((_, pose, lin, ang)), true) = (on, p.values.value(STICK, i) >= 1.0) else {
        let n = p.len();
        p.values.set(STUCK, i, n, 0.0);
        return false;
    };
    let local = Vector::new(
        p.values.value(STUCK_AT[0], i),
        p.values.value(STUCK_AT[1], i),
        p.values.value(STUCK_AT[2], i),
    );
    let x = *pose * local;
    let v = *lin + ang.cross(x - pose.translation);
    p.positions[i] = [x.x, x.y, x.z];
    p.velocities[i] = [v.x, v.y, v.z];
    true
}

/// Where a particle that moved from `from` to `to` in one substep first
/// met `shape`, put back from the surface by just under its radius;
/// `None` when it started inside or didn't reach the surface. A move
/// shorter than its radius that reaches the surface without passing it
/// is left to the overlap test; one that passes it (a wall with no
/// inside, crossed by the centre) is not.
fn first_touch(
    shape: &SharedShape,
    pose: &RPose,
    reach: &rapier3d::parry::bounding_volume::Aabb,
    from: Vector,
    to: Vector,
    radius: f32,
) -> Option<Vector> {
    let travel = to - from;
    if travel.length() <= f32::EPSILON {
        return None;
    }
    let (lo, hi) = (from.min(to), from.max(to));
    if hi.cmplt(reach.mins).any() || lo.cmpgt(reach.maxs).any() {
        return None;
    }
    let ray = rapier3d::parry::query::Ray::new(from, travel);
    let hit = shape.cast_ray_and_get_normal(pose, &ray, 1.0, true)?;
    if hit.time_of_impact <= 0.0 || hit.normal.length() <= f32::EPSILON {
        return None;
    }
    let short = travel.length() <= radius;
    if short && shape.contains_point(pose, to) {
        // Into a body with an inside: the overlap test pushes it out.
        return None;
    }
    Some(ray.point_at(hit.time_of_impact) + hit.normal.normalize() * (radius * 0.99))
}

/// The smallest size [`drag_rate`] divides by, so a particle of size 0
/// isn't slowed infinitely fast.
const DRAG_SIZE_FLOOR: f32 = 1.0e-3;

/// How fast the air slows a particle of size `size`, 1/s: the system's
/// Drag, over the size squared with Drag by Size.
fn drag_rate(s: &ParticleSystemDesc, size: f32) -> f32 {
    if s.drag_by_size {
        s.drag / size.max(DRAG_SIZE_FLOOR).powi(2)
    } else {
        s.drag
    }
}

/// Passes of [`keep_apart`] per substep.
const APART_PASSES: usize = 4;
/// Pushes every two particles closer than their radii apart, half each,
/// or all of it onto one when the other is held (sleep, stuck). A
/// particle's pushes are averaged (so a crowd on one spot doesn't fly
/// apart). The moves don't become speed: two that come together lose the
/// speed with which they close (a heap settles instead of springing
/// back), and particles born on one spot part without being thrown off.
/// Neighbours are found through a grid of the largest diameter.
fn keep_apart(s: &ParticleSystemDesc, p: &mut ParticleFrame) {
    let n = p.len();
    if n < 2 || s.radius <= 0.0 {
        return;
    }
    let radius: Vec<f32> = p.scales.iter().map(|k| s.radius * k).collect();
    let cell = 2.0 * radius.iter().fold(0.0f32, |a, &b| a.max(b));
    if !(cell > 0.0 && cell.is_finite()) {
        return;
    }
    let free: Vec<f32> = (0..n)
        .map(|i| {
            let held = p.values.value(SLEEP, i) > 0.5 || p.values.value(STUCK, i) > 0.0;
            if held { 0.0 } else { 1.0 }
        })
        .collect();
    for _ in 0..APART_PASSES {
        let key = |q: Vec3| q.map(|v| (v / cell).floor() as i64);
        let mut grid: std::collections::HashMap<[i64; 3], Vec<usize>> = Default::default();
        for (i, q) in p.positions.iter().enumerate() {
            grid.entry(key(*q)).or_default().push(i);
        }
        let mut moves = vec![[0.0f32; 3]; n];
        let mut stops = vec![[0.0f32; 3]; n];
        let mut count = vec![0u32; n];
        for i in 0..n {
            let [cx, cy, cz] = key(p.positions[i]);
            for d in 0..27i64 {
                let at = [cx + d % 3 - 1, cy + (d / 3) % 3 - 1, cz + d / 9 - 1];
                for &j in grid.get(&at).map_or(&[][..], |v| v.as_slice()) {
                    if j <= i || free[i] + free[j] == 0.0 {
                        continue;
                    }
                    let gap = sub(p.positions[j], p.positions[i]);
                    let d = length(gap);
                    let want = radius[i] + radius[j];
                    if d >= want {
                        continue;
                    }
                    // Two on one spot part along a direction of their own.
                    let dir = if d > f32::EPSILON {
                        scale(gap, 1.0 / d)
                    } else {
                        let r = Rand::new(p.ids[i], p.ids[j]);
                        uniform_direction(r.get(0), r.get(1))
                    };
                    let push = (want - d) / (free[i] + free[j]);
                    moves[i] = sub(moves[i], scale(dir, push * free[i]));
                    moves[j] = add(moves[j], scale(dir, push * free[j]));
                    let closing = dot(sub(p.velocities[j], p.velocities[i]), dir).min(0.0);
                    let stop = closing / (free[i] + free[j]);
                    stops[i] = add(stops[i], scale(dir, stop * free[i]));
                    stops[j] = sub(stops[j], scale(dir, stop * free[j]));
                    count[i] += 1;
                    count[j] += 1;
                }
            }
        }
        for i in 0..n {
            if count[i] == 0 {
                continue;
            }
            let share = 1.0 / count[i] as f32;
            p.positions[i] = add(p.positions[i], scale(moves[i], share));
            p.velocities[i] = add(p.velocities[i], scale(stops[i], share));
        }
    }
}

/// Takes out the particles whose `remove` is above 0.5.
fn remove_marked(p: &mut ParticleFrame) {
    let Some(marks) = p.values.get(REMOVE) else {
        return;
    };
    let keep: Vec<bool> = marks.iter().map(|&m| m <= 0.5).collect();
    if keep.contains(&false) {
        p.retain(&keep);
    }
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

/// A particle whose `radius` value is above 0 takes it as its size: its
/// scale becomes that radius over the system's (PHYS-Q44).
fn size_by_radius(s: &ParticleSystemDesc, p: &mut ParticleFrame) {
    let Some(radius) = p.values.get(crate::values::RADIUS) else {
        return;
    };
    if s.radius <= 0.0 {
        return;
    }
    for (scale, r) in p.scales.iter_mut().zip(radius) {
        if *r > 0.0 && r.is_finite() {
            *scale = r / s.radius;
        }
    }
}
