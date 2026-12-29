//! Floating: water holds up and slows the dynamic bodies in it.
//!
//! Each floating body is filled with sample points inside its colliders,
//! each standing for an equal share of the body's volume. Every substep a
//! point under the surface of its water ([`WaterSurface`], any solver's)
//! is pushed up by the weight of the water it displaces (Archimedes) and
//! dragged towards the water's own velocity; a point half in the water
//! counts half, so bodies sink in smoothly. Each push acts where its point
//! is, so a body rights itself, rolls with the waves and bobs. Points
//! cost little and need nothing of the solver but a force and a torque, so
//! both rigid solvers share it. This is the per-element hydrostatic model
//! most real-time tools use (Kerner 2015; Algis et al. 2025, "Arc Blanc");
//! written fresh.
//!
//! Pushes are given one by one ([`FloatField::sample_pushes`]) so a water
//! solver that feels bodies (shallow water) can hand the opposite push
//! back to its water.
//!
//! A registered world (solver_world.rs, kind [`FLOAT_KIND`]): its body
//! hook pushes the bodies every substep of the rigid solver, and it
//! touches no solver code. Its own module with a narrow interface, so it
//! can move into a kit with the ocean.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::hooks::{HookPush, HookStep, StepHook};
use crate::ocean::OceanDesc;
use crate::setup::{BodyId, ColliderDesc, Vec3};
use crate::water_surface::{WaterSpan, WaterSurface};

/// The registry's name of the floating world.
pub const FLOAT_KIND: &str = "float";

/// The most sample points along each side of a collider.
pub const MAX_FLOAT_SAMPLES: u32 = 16;

/// Which water a floating force reads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
#[non_exhaustive]
pub enum WaterRef {
    /// Still water at one height everywhere, moving at `velocity` (a lake,
    /// a river's current).
    Flat { height: f32, velocity: Vec3 },
    /// An ocean (ocean/), evaluated where and when each body is.
    Ocean(Box<OceanDesc>),
    /// The water surface another registered world gives each frame (a
    /// grid with a `water_height` channel, solver_world.rs), as the frame
    /// before left it.
    Surface { kind: String, id: u64 },
}

/// One floating force: a water and the bodies it holds up (the
/// description of a [`FLOAT_KIND`] world).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FloatDesc {
    pub water: WaterRef,
    /// Only these bodies; every dynamic body when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bodies: Option<Vec<BodyId>>,
    /// With `bodies` set, the particle systems it lifts too (none when
    /// unset); with `bodies` unset it lifts every system
    /// (water_particles.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub systems: Option<Vec<crate::particles::ParticleSystemId>>,
    /// kg/m³ of the water (1000 fresh, about 1025 sea).
    pub density: f32,
    /// 1/s: how fast the water takes a body's speed to its own, for a body
    /// as dense as the water; lighter bodies follow faster.
    pub drag: f32,
    /// × the buoyancy: 1 is Archimedes; more lifts harder.
    pub strength: f32,
    /// Sample points along each side of each collider (1 to
    /// [`MAX_FLOAT_SAMPLES`]); more: smoother, slower.
    pub samples: u32,
    /// Waves the bodies make as they move (water_wake.rs); none without.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake: Option<crate::water_wake::WakeDesc>,
}

impl Default for FloatDesc {
    fn default() -> FloatDesc {
        FloatDesc {
            water: WaterRef::Flat {
                height: 0.0,
                velocity: [0.0; 3],
            },
            bodies: None,
            systems: None,
            density: 1000.0,
            drag: 1.0,
            strength: 1.0,
            samples: 6,
            wake: None,
        }
    }
}

impl FloatDesc {
    pub(crate) fn validate(&self, id: u64, body: impl Fn(BodyId) -> bool) -> crate::Result<()> {
        let bad = |m: &str| {
            Err(crate::PhysicsError::InvalidSetup(format!(
                "floating {id}: {m}"
            )))
        };
        let finite = [self.density, self.drag, self.strength];
        if finite.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return bad("density, drag and strength must be 0 or more");
        }
        if !(1..=MAX_FLOAT_SAMPLES).contains(&self.samples) {
            return bad("samples must be 1 to 16");
        }
        match &self.water {
            WaterRef::Ocean(o) => o.validate()?,
            WaterRef::Flat { height, velocity }
                if !height.is_finite() || velocity.iter().any(|v| !v.is_finite()) =>
            {
                return bad("its water height is not a number");
            }
            _ => {}
        }
        if let Some(Err(m)) = self.wake.as_ref().map(|w| w.validate()) {
            return bad(&m);
        }
        if let Some(b) = self
            .bodies
            .as_ref()
            .and_then(|bs| bs.iter().find(|b| !body(**b)))
        {
            return bad(&format!("body {} is not in the setup", b.0));
        }
        Ok(())
    }
}

/// A body as floating sees it at the start of a substep.
#[derive(Clone, Copy, Debug)]
pub struct FloatBody {
    pub id: BodyId,
    /// World position of its origin, its rotation and centre of mass.
    pub origin: Vec3,
    pub rotation: [f32; 4],
    pub com: Vec3,
    pub linear: Vec3,
    pub angular: Vec3,
    /// kg.
    pub mass: f32,
}

/// The water's push on one sample point, N, at a world point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterPush {
    pub body: BodyId,
    pub at: Vec3,
    pub force: Vec3,
}

/// A body's sample points, in its own frame.
#[derive(Clone, Debug)]
struct Samples {
    body: BodyId,
    /// Its centre of mass, in its own frame.
    com: Vec3,
    points: Vec<Sample>,
}

#[derive(Clone, Copy, Debug)]
struct Sample {
    at: Vec3,
    /// m³ it stands for.
    volume: f32,
    /// m: how deep it goes from dry to wet.
    reach: f32,
}

/// One floating force's bodies, filled with sample points, and the water
/// it reads through the frame being stepped.
#[derive(Clone)]
pub struct FloatField {
    desc: FloatDesc,
    /// In body order.
    samples: Arc<Vec<Samples>>,
    water: Option<WaterSpan>,
    /// Seconds of the frame being stepped.
    frame_length: f32,
    gravity: Vec3,
}

impl FloatField {
    /// Fills the `dynamic` bodies the float reaches with sample points.
    pub fn new(
        desc: &FloatDesc,
        dynamic: &[BodyId],
        colliders: &[ColliderDesc],
        gravity: Vec3,
    ) -> FloatField {
        let mut samples: Vec<Samples> = (dynamic.iter())
            .filter(|b| desc.bodies.as_ref().is_none_or(|bs| bs.contains(b)))
            .filter_map(|&b| body_samples(b, colliders, desc.samples))
            .collect();
        samples.sort_by_key(|s| s.body);
        FloatField {
            desc: desc.clone(),
            samples: Arc::new(samples),
            water: None,
            frame_length: 0.0,
            gravity,
        }
    }

    /// The water through the coming frame, `seconds` long; `None` holds
    /// nothing up.
    pub fn set_water(&mut self, water: Option<WaterSpan>, seconds: f32) {
        self.water = water;
        self.frame_length = seconds;
    }

    /// The water's push on every wet sample point of `bodies` (in id
    /// order) at `t` through the frame, in body and point order.
    pub fn sample_pushes(&self, bodies: &[FloatBody], t: f32) -> Vec<WaterPush> {
        let mut out = Vec::new();
        let Some(water) = &self.water else {
            return out;
        };
        for s in self.samples.iter() {
            if let Ok(i) = bodies.binary_search_by_key(&s.body, |b| b.id) {
                self.push_points(s, &bodies[i], water, t, &mut out);
            }
        }
        out
    }

    /// Force (N) and torque about the centre of mass (N·m) on each body
    /// the water reaches at `t`, in body order.
    pub fn forces(&self, bodies: &[FloatBody], t: f32) -> Vec<(BodyId, Vec3, Vec3)> {
        let mut out: Vec<(BodyId, Vec3, Vec3)> = Vec::new();
        for p in self.sample_pushes(bodies, t) {
            let Ok(i) = bodies.binary_search_by_key(&p.body, |b| b.id) else {
                continue;
            };
            let torque = cross(sub(p.at, bodies[i].com), p.force);
            match out.last_mut() {
                Some(last) if last.0 == p.body => {
                    last.1 = add(last.1, p.force);
                    last.2 = add(last.2, torque);
                }
                _ => out.push((p.body, p.force, torque)),
            }
        }
        out
    }

    /// The water each of `bodies` (in id order) holds down in `water`,
    /// m³, added into `held` cell by cell through `wake`.
    pub(crate) fn held(
        &self,
        bodies: &[FloatBody],
        water: &dyn WaterSurface,
        wake: &crate::water_wake::Wake,
    ) -> Vec<f32> {
        let mut held = vec![0.0; wake.grid().len()];
        for s in self.samples.iter() {
            let Ok(i) = bodies.binary_search_by_key(&s.body, |b| b.id) else {
                continue;
            };
            let b = &bodies[i];
            for p in &s.points {
                let at = add(b.origin, rotate(b.rotation, p.at));
                let Some(w) = water.sample(at[0], at[2]) else {
                    continue;
                };
                let wet = ((w.height - at[1]) / p.reach + 0.5).clamp(0.0, 1.0);
                if wet > 0.0 {
                    wake.hold(&mut held, at, p.volume * wet);
                }
            }
        }
        held
    }

    /// The bodies' sample points' centre of mass in their own frame, by
    /// body: where floating takes their centre from.
    pub(crate) fn local_com(&self, body: BodyId) -> Option<Vec3> {
        let i = self.samples.binary_search_by_key(&body, |s| s.body).ok()?;
        Some(self.samples[i].com)
    }

    pub(crate) fn gravity(&self) -> Vec3 {
        self.gravity
    }

    fn push_points(
        &self,
        s: &Samples,
        b: &FloatBody,
        water: &WaterSpan,
        t: f32,
        out: &mut Vec<WaterPush>,
    ) {
        let f = &self.desc;
        for p in &s.points {
            let at = add(b.origin, rotate(b.rotation, p.at));
            let Some(w) = water.sample(at[0], at[2], t) else {
                continue;
            };
            let wet = ((w.height - at[1]) / p.reach + 0.5).clamp(0.0, 1.0);
            if wet <= 0.0 {
                continue;
            }
            // The displaced water's mass: it lifts by its weight, and drags
            // so a body as dense as the water slows at `drag` per second.
            let displaced = f.density * p.volume * wet;
            let lift = scale(self.gravity, -displaced * f.strength);
            let moving = add(b.linear, cross(b.angular, sub(at, b.com)));
            let drag = scale(sub(w.velocity, moving), displaced * f.drag);
            out.push(WaterPush {
                body: b.id,
                at,
                force: add(lift, drag),
            });
        }
    }
}

impl StepHook for FloatField {
    /// Not read: the world's description names it (solver_world.rs).
    fn key(&self) -> u64 {
        0
    }

    fn pushes(&self, step: &HookStep<'_>) -> Vec<HookPush> {
        // The bodies as floating sees them: their origin from their centre
        // of mass and the sampled shape's own.
        let views: Vec<FloatBody> = (step.bodies.iter())
            .filter_map(|b| {
                let i = self.samples.binary_search_by_key(&b.id, |s| s.body).ok()?;
                let origin = sub(b.center, rotate(b.rotation, self.samples[i].com));
                Some(FloatBody {
                    id: b.id,
                    origin,
                    rotation: b.rotation,
                    com: b.center,
                    linear: b.linear,
                    angular: b.angular,
                    mass: b.mass,
                })
            })
            .collect();
        // The middle of the substep.
        let half = 0.5 * step.h / self.frame_length.max(step.h);
        let t = (step.t - half).clamp(0.0, 1.0);
        (self.forces(&views, t).into_iter())
            .filter_map(|(id, force, torque)| {
                let i = views.binary_search_by_key(&id, |b| b.id).ok()?;
                let mass = views[i].mass.max(f32::MIN_POSITIVE);
                Some(HookPush {
                    body: id,
                    linear: scale(force, step.h / mass),
                    angular: [0.0; 3],
                    torque: scale(torque, step.h),
                })
            })
            .collect()
    }
}

/// Sample points filling a body's colliders, each `n` a side over its
/// box, kept where they fall inside; `None` for a body without volume.
fn body_samples(body: BodyId, colliders: &[ColliderDesc], n: u32) -> Option<Samples> {
    let mut points = Vec::new();
    let (mut com, mut total) = ([0.0f32; 3], 0.0f32);
    for c in colliders.iter().filter(|c| c.body == body) {
        let Some(shape) = crate::rapier_solver::shared_shape(&c.shape) else {
            continue;
        };
        let props = shape.mass_properties(1.0);
        let v = props.mass();
        if v <= 0.0 {
            continue;
        }
        let c_com = props.local_com;
        let c_com = add(
            c.offset.position,
            rotate(c.offset.rotation, [c_com.x, c_com.y, c_com.z]),
        );
        com = add(com, scale(c_com, v));
        total += v;
        let aabb = shape.compute_local_aabb();
        let (lo, hi) = (aabb.mins, aabb.maxs);
        let at = |a: f32, b: f32, s: u32| a + (b - a) * (s as f32 + 0.5) / n as f32;
        let mut inside = Vec::new();
        for k in 0..n {
            for j in 0..n {
                for i in 0..n {
                    let p = parry3d::math::Vector::new(
                        at(lo.x, hi.x, i),
                        at(lo.y, hi.y, j),
                        at(lo.z, hi.z, k),
                    );
                    if shape.contains_local_point(p) {
                        inside.push([p.x, p.y, p.z]);
                    }
                }
            }
        }
        if inside.is_empty() {
            // Too thin for the grid: one point at its centre.
            inside.push([0.0; 3]);
        }
        // Each point stands for an equal share of its collider, so the
        // body displaces exactly its volume when it is under.
        let volume = v / inside.len() as f32;
        let reach = volume.cbrt();
        for p in inside {
            points.push(Sample {
                at: add(c.offset.position, rotate(c.offset.rotation, p)),
                volume,
                reach,
            });
        }
    }
    (!points.is_empty() && total > 0.0).then(|| Samples {
        body,
        com: scale(com, 1.0 / total),
        points,
    })
}

fn rotate(q: [f32; 4], v: Vec3) -> Vec3 {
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
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
