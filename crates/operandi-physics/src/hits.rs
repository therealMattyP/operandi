//! Contact as a value (values.rs `hit`): at the end of each frame, every
//! particle, material point or cloth point within reach of a body's
//! collider gets `hit` 1, where it touches (`hitX/Y/Z`), the way out of
//! the body there (`hitNX/NY/NZ`) and how fast it moves against the
//! body's surface (`hitSpeed`); the rest get `hit` 0 and keep the place
//! of their last touch. Only targets whose rules read one of these names
//! get them, so other setups step and cache as before.
//!
//! Reach is the element's own size and half again: a particle's radius
//! times its scale, a cloth's thickness, half a material body's spacing.
//! A touch between two frames that is over by the frame's end is missed.
//! Names, reach and timing are Operandi's own and *provisional*
//! (PHYS-Q39).

use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::parry::bounding_volume::BoundingVolume;
use rapier3d::prelude::SharedShape;

use crate::cloth::{ClothFrame, ClothId};
use crate::mpm::{MpmFrame, MpmId};
use crate::particles::{ParticleFrame, ParticleSystemId};
use crate::rapier_solver::{rapier_pose, shared_shape};
use crate::results::FrameState;
use crate::rules::{RuleTarget, Rules};
use crate::setup::{BodyId, SimSetup, Vec3};
use crate::shape_cache::ShapeCache;
use crate::values::{HIT, HIT_AT, HIT_NORMAL, HIT_SPEED, Values};

/// The element counts as touching within its size times this.
const REACH: f32 = 1.5;

/// One body collider.
struct Collider {
    body: BodyId,
    shape: SharedShape,
    offset: RPose,
}

/// The colliders contacts are looked for on.
pub(crate) struct Hits {
    colliders: Vec<Collider>,
}

/// A touch: the place on the body, the way out, and the speed against
/// the body's surface there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Touch {
    pub at: Vector,
    pub normal: Vector,
    pub speed: f32,
}

impl Hits {
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Hits {
        let colliders = (setup.colliders.iter())
            .filter_map(|c| {
                let shape = shapes.get_or_build(&c.shape, || shared_shape(&c.shape))?;
                Some(Collider {
                    body: c.body,
                    shape,
                    offset: rapier_pose(c.offset),
                })
            })
            .collect();
        Hits { colliders }
    }

    /// The nearest touch of an element of size `size` at `x` moving at
    /// `v`, with the bodies where `state` has them.
    pub fn touch(&self, state: &FrameState, x: Vec3, v: Vec3, size: f32) -> Option<Touch> {
        let reach = size.max(0.0) * REACH;
        let p = Vector::new(x[0], x[1], x[2]);
        let mut best: Option<(f32, Touch)> = None;
        for c in &self.colliders {
            let Some(body) = state.body(c.body) else {
                continue;
            };
            let pose = rapier_pose(body.pose) * c.offset;
            if !c
                .shape
                .compute_aabb(&pose)
                .loosened(reach)
                .contains_local_point(p)
            {
                continue;
            }
            let proj = c.shape.project_point(&pose, p, false);
            let offset = p - proj.point;
            let distance = offset.length();
            if !proj.is_inside && distance > reach {
                continue;
            }
            let signed = if proj.is_inside { -distance } else { distance };
            if best.is_some_and(|(d, _)| d <= signed) {
                continue;
            }
            let normal = match distance > f32::EPSILON {
                true if proj.is_inside => -offset / distance,
                true => offset / distance,
                false => Vector::Y,
            };
            let [lx, ly, lz] = body.velocity.linear;
            let [ax, ay, az] = body.velocity.angular;
            let surface = Vector::new(lx, ly, lz)
                + Vector::new(ax, ay, az).cross(proj.point - pose.translation);
            let speed = (Vector::new(v[0], v[1], v[2]) - surface).length();
            let touch = Touch {
                at: proj.point,
                normal,
                speed,
            };
            best = Some((signed, touch));
        }
        best.map(|(_, t)| t)
    }

    /// Writes every element's touch into `values`: positions `x`,
    /// velocities `v`, sizes from `size`.
    pub fn mark(
        &self,
        state: &FrameState,
        x: &[Vec3],
        v: &[Vec3],
        size: impl Fn(usize) -> f32,
        values: &mut Values,
    ) {
        let n = x.len();
        let touches: Vec<Option<Touch>> = (0..n)
            .map(|i| self.touch(state, x[i], v[i], size(i)))
            .collect();
        write(&touches, n, values);
    }
}

/// The touch of an element of size `size` at `x` moving at `v` with the
/// cloth of `walls` (held where `cloths` has it), within its reach.
fn cloth_touch(
    walls: &crate::flip_cloth::ClothWalls,
    sheets: &[crate::flip_cloth::ClothSheet],
    cloths: &[ClothFrame],
    (x, v): (Vec3, Vec3),
    size: f32,
) -> Option<Touch> {
    let here = Vector::new(x[0], x[1], x[2]);
    let (at, normal, hit) = walls.nearest_hit(here, size.max(0.0) * REACH)?;
    let frame = cloths
        .iter()
        .find(|c| Some(c.cloth) == sheets.get(hit.sheet as usize).map(|s| s.cloth))?;
    let surface: Vector = (0..3)
        .filter_map(|c| {
            frame
                .velocities
                .get(hit.points[c] as usize)
                .map(|u| Vector::new(u[0], u[1], u[2]) * hit.weights[c])
        })
        .sum();
    let speed = (Vector::new(v[0], v[1], v[2]) - surface).length();
    Some(Touch { at, normal, speed })
}

/// `hit` per element from `touches`, and the touch's place, way out and
/// speed where there is one (else the last kept, speed 0).
fn write(touches: &[Option<Touch>], n: usize, values: &mut Values) {
    let flags: Vec<f32> = touches
        .iter()
        .map(|t| f32::from(u8::from(t.is_some())))
        .collect();
    *values.channel_mut(HIT, n) = flags;
    let speed = values.channel_mut(HIT_SPEED, n);
    for (s, t) in speed.iter_mut().zip(touches) {
        *s = t.map_or(0.0, |t| t.speed);
    }
    for axis in 0..3 {
        let at = values.channel_mut(HIT_AT[axis], n);
        for (a, t) in at.iter_mut().zip(touches) {
            if let Some(t) = t {
                *a = t.at[axis];
            }
        }
        let normal = values.channel_mut(HIT_NORMAL[axis], n);
        for (a, t) in normal.iter_mut().zip(touches) {
            if let Some(t) = t {
                *a = t.normal[axis];
            }
        }
    }
}

/// The targets whose rules read contacts, with each one's size.
pub(crate) struct HitRun {
    hits: Hits,
    particles: Vec<(ParticleSystemId, f32)>,
    cloths: Vec<(ClothId, f32)>,
    mpms: Vec<(MpmId, f32)>,
    flips: Vec<(crate::flip::FlipId, f32)>,
    /// The cloths particles touch too (`particle_cloth.rs`).
    sheets: Vec<crate::flip_cloth::ClothSheet>,
}

impl HitRun {
    /// `None` when no rule reads a contact.
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache, rules: &Rules) -> Option<HitRun> {
        let particles: Vec<_> = (setup.particles.iter())
            .filter(|p| rules.reads_hits(RuleTarget::Particles(p.id)))
            .map(|p| (p.id, p.radius))
            .collect();
        let cloths: Vec<_> = (setup.cloths.iter())
            .filter(|c| rules.reads_hits(RuleTarget::Cloth(c.id)))
            .map(|c| (c.id, c.thickness))
            .collect();
        let mpms: Vec<_> = (setup.mpms.iter())
            .filter(|m| rules.reads_hits(RuleTarget::Material(m.id)))
            .map(|m| (m.id, 0.5 * m.spacing))
            .collect();
        let flips: Vec<_> = (setup.flips.iter())
            .filter(|f| rules.reads_hits(RuleTarget::Liquid(f.id)))
            .map(|f| (f.id, 0.5 * f.voxel_size))
            .collect();
        if particles.is_empty() && cloths.is_empty() && mpms.is_empty() && flips.is_empty() {
            return None;
        }
        let sheets = (setup.cloths.iter())
            .filter(|c| !particles.is_empty() && c.collide && !c.triangles.is_empty())
            .map(|c| crate::flip_cloth::ClothSheet {
                cloth: c.id,
                triangles: c.triangles.clone(),
            })
            .collect();
        Some(HitRun {
            hits: Hits::new(setup, shapes),
            particles,
            cloths,
            mpms,
            flips,
            sheets,
        })
    }

    /// Marks the particles of the systems that want contacts.
    pub fn mark_particles(
        &self,
        frames: &mut [ParticleFrame],
        state: &FrameState,
        cloths: &[ClothFrame],
    ) {
        for p in frames {
            let Some(&(_, radius)) = self.particles.iter().find(|(id, _)| *id == p.system) else {
                continue;
            };
            let scales = &p.scales;
            let size = |i: usize| radius * scales.get(i).copied().unwrap_or(1.0);
            let n = p.positions.len();
            let mut touches: Vec<Option<Touch>> = (0..n)
                .map(|i| (self.hits).touch(state, p.positions[i], p.velocities[i], size(i)))
                .collect();
            if !self.sheets.is_empty() && !cloths.is_empty() {
                let largest = (0..n).map(&size).fold(radius, f32::max);
                let walls =
                    crate::flip_cloth::ClothWalls::still(&self.sheets, cloths, 2.0 * largest);
                for (i, touch) in touches.iter_mut().enumerate() {
                    let (x, v) = (p.positions[i], p.velocities[i]);
                    let Some(on) = cloth_touch(&walls, &self.sheets, cloths, (x, v), size(i))
                    else {
                        continue;
                    };
                    let here = Vector::new(x[0], x[1], x[2]);
                    if touch.is_none_or(|t| (here - on.at).length() < (here - t.at).length()) {
                        *touch = Some(on);
                    }
                }
            }
            write(&touches, n, &mut p.values);
        }
    }

    /// Marks the points of the cloths that want contacts.
    pub fn mark_cloths(&self, frames: &mut [ClothFrame], state: &FrameState) {
        for c in frames {
            let Some(&(_, size)) = self.cloths.iter().find(|(id, _)| *id == c.cloth) else {
                continue;
            };
            self.hits
                .mark(state, &c.positions, &c.velocities, |_| size, &mut c.values);
        }
    }

    /// Marks the particles of the liquids that want contacts.
    pub fn mark_liquids(&self, frames: &mut [crate::flip::FlipFrame], state: &FrameState) {
        for f in frames {
            let Some(&(_, size)) = self.flips.iter().find(|(id, _)| *id == f.flip) else {
                continue;
            };
            self.hits
                .mark(state, &f.positions, &f.velocities, |_| size, &mut f.values);
        }
    }

    /// Marks the points of the material bodies that want contacts.
    pub fn mark_material(&self, frames: &mut [MpmFrame], state: &FrameState) {
        for m in frames {
            let Some(&(_, size)) = self.mpms.iter().find(|(id, _)| *id == m.mpm) else {
                continue;
            };
            self.hits
                .mark(state, &m.positions, &m.velocities, |_| size, &mut m.values);
        }
    }
}
