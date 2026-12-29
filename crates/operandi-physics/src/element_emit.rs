//! Emitting from elements (plan section 9): an emitter whose source is
//! [`EmitterSource::Elements`] makes particles where the elements of a
//! particle system, cloth, material body, liquid, whitewater or the
//! dynamic bodies
//! have its value above 0, as they were at the end of the frame before.
//! So a rule can make sparks burst from sparks, ash fall from a burning
//! cloth or steam leave a popping kernel.
//!
//! The stepper gathers the emitting elements ([`Parents`]) before
//! anything of the frame moves. Each emits `rate × value` particles (a
//! fraction emits one with that chance, the same every run), at its
//! place, with the emitter's speed and spread around its Y axis plus its
//! velocity times Inherit. With Inherit Values a new particle takes the
//! element's values, except the one that made it emit, `remove` and the
//! names the solvers write; the emitter's own values come on top. Every
//! new particle's `generation` is its element's plus one.
//!
//! Names, the timing and what is inherited are Operandi's own and
//! *provisional* (PHYS-Q49).

use std::borrow::Cow;

use super::{ParticleWorld, Rand, cone, rotate, scale, spawn};
use crate::cloth::ClothFrame;
use crate::flip::FlipFrame;
use crate::mpm::MpmFrame;
use crate::particles::{EmitterDesc, EmitterId, EmitterSource, ParticleFrame, ParticleSystemDesc};
use crate::results::{BodyState, FrameState};
use crate::rules::RuleTarget;
use crate::setup::{BodyId, Quat, Vec3};
use crate::values::{GENERATION, REMOVE, Values, valid_name};

/// Mixed into the frame's randomness so it differs from a particle's own.
const FRAME_SALT: u64 = 0x632b_e59b_d9b4_e019;

/// The stepper's lists at the start of a frame: the end of the frame
/// before. `bodies` is that frame, when the stepper has it.
#[derive(Clone, Copy)]
pub(crate) struct Lists<'a> {
    pub particles: &'a [ParticleFrame],
    pub cloths: &'a [ClothFrame],
    pub mpms: &'a [MpmFrame],
    pub flips: &'a [FlipFrame],
    pub whitewaters: &'a [crate::whitewater::WhitewaterFrame],
    pub bodies: Option<&'a FrameState>,
    pub body_values: &'a Values,
}

/// One element that emits this frame, and what its particles take.
#[derive(Clone, Debug, PartialEq)]
struct Parent {
    /// Tells it from the others in the randomness.
    key: u64,
    at: Vec3,
    velocity: Vec3,
    /// Its value: particles per unit of the emitter's rate.
    amount: f32,
    /// The values its particles take (none without Inherit Values).
    values: Vec<(String, f32)>,
    generation: f32,
}

/// The elements each Element Values emitter emits from this frame.
#[derive(Clone, Debug, Default)]
pub(crate) struct Parents {
    by_emitter: Vec<(EmitterId, Vec<Parent>)>,
}

/// The elements of one list, as [`Lists`] has them.
struct Elements<'a> {
    keys: Cow<'a, [u64]>,
    positions: Cow<'a, [Vec3]>,
    velocities: Cow<'a, [Vec3]>,
    values: &'a Values,
}

impl<'a> Elements<'a> {
    /// The elements of `from`; `bodies` are the dynamic bodies in id
    /// order (the order of `FrameState::body_values`).
    fn of(lists: Lists<'a>, from: RuleTarget, bodies: &[BodyId]) -> Option<Elements<'a>> {
        let list = |positions: &'a [Vec3], velocities: &'a [Vec3], keys, values| Elements {
            keys,
            positions: Cow::Borrowed(positions),
            velocities: Cow::Borrowed(velocities),
            values,
        };
        Some(match from {
            RuleTarget::Particles(id) => {
                let p = lists.particles.iter().find(|p| p.system == id)?;
                list(
                    &p.positions,
                    &p.velocities,
                    Cow::Borrowed(&p.ids),
                    &p.values,
                )
            }
            RuleTarget::Cloth(id) => {
                let c = lists.cloths.iter().find(|c| c.cloth == id)?;
                let keys = (0..c.positions.len() as u64).collect();
                list(&c.positions, &c.velocities, Cow::Owned(keys), &c.values)
            }
            RuleTarget::Material(id) => {
                let m = lists.mpms.iter().find(|m| m.mpm == id)?;
                let keys = m.ids.iter().map(|&k| u64::from(k)).collect();
                list(&m.positions, &m.velocities, Cow::Owned(keys), &m.values)
            }
            RuleTarget::Liquid(id) => {
                let f = lists.flips.iter().find(|f| f.flip == id)?;
                list(
                    &f.positions,
                    &f.velocities,
                    Cow::Borrowed(&f.ids),
                    &f.values,
                )
            }
            RuleTarget::Whitewater(id) => {
                let w = lists.whitewaters.iter().find(|w| w.whitewater == id)?;
                list(
                    &w.positions,
                    &w.velocities,
                    Cow::Borrowed(&w.ids),
                    &w.values,
                )
            }
            // A constraint has no elements (`SimSetup::validate` refuses it).
            RuleTarget::Constraints | RuleTarget::Constraint(_) => return None,
            RuleTarget::Bodies | RuleTarget::Body(_) => {
                let frame = lists.bodies?;
                let states: Vec<Option<&BodyState>> =
                    bodies.iter().map(|&b| frame.body(b)).collect();
                let at = |s: &Option<&BodyState>| s.map_or([0.0; 3], |s| s.pose.position);
                let moving = |s: &Option<&BodyState>| s.map_or([0.0; 3], |s| s.velocity.linear);
                Elements {
                    keys: bodies.iter().map(|b| b.0).collect(),
                    positions: states.iter().map(at).collect(),
                    velocities: states.iter().map(moving).collect(),
                    values: lists.body_values,
                }
            }
        })
    }

    /// The elements whose `value` is above 0 (of `from`: one body for
    /// `Body`), with what their particles take.
    fn parents(&self, from: RuleTarget, value: &str, inherit: bool) -> Vec<Parent> {
        let Some(trigger) = self.values.get(value) else {
            return Vec::new();
        };
        let n = self.positions.len().min(trigger.len());
        (0..n)
            // `> 0` also skips a value that isn't a number.
            .filter(|&i| trigger[i] > 0.0)
            .filter(|&i| !matches!(from, RuleTarget::Body(b) if self.keys[i] != b.0))
            .map(|i| Parent {
                key: self.keys[i],
                at: self.positions[i],
                velocity: self.velocities[i],
                amount: trigger[i],
                values: if inherit {
                    self.taken(i, value)
                } else {
                    Vec::new()
                },
                generation: self.values.value(GENERATION, i),
            })
            .collect()
    }

    /// Element `i`'s values a new particle takes: all but the one that
    /// made it emit, `remove`, `generation` and the names solvers write.
    fn taken(&self, i: usize, trigger: &str) -> Vec<(String, f32)> {
        (self.values.channels.iter())
            .filter(|c| c.name != trigger && c.name != REMOVE && c.name != GENERATION)
            .filter(|c| valid_name(&c.name))
            .filter_map(|c| Some((c.name.clone(), *c.data.get(i)?)))
            .collect()
    }
}

impl ParticleWorld {
    /// The elements every Element Values emitter emits from in the step
    /// into `frame`, gathered from `lists` before anything of it moves.
    pub(crate) fn parents(&self, lists: Lists, frame: i32) -> Parents {
        let mut by_emitter = Vec::new();
        for e in self.systems.iter().flat_map(|s| &s.emitters) {
            let EmitterSource::Elements {
                from,
                value,
                inherit_values,
            } = &e.source
            else {
                continue;
            };
            if !(e.start..=e.end).contains(&frame) {
                continue;
            }
            if let Some(elements) = Elements::of(lists, *from, &self.dynamic_bodies) {
                by_emitter.push((e.id, elements.parents(*from, value, *inherit_values)));
            }
        }
        Parents { by_emitter }
    }
}

/// Where one emitter's particles leave: its Y axis and turn.
pub(super) struct Aim {
    pub up: Vec3,
    pub rotation: Quat,
}

/// The aim of an emitter turned by `rotation`.
pub(super) fn aim(rotation: Quat) -> Aim {
    Aim {
        up: rotate(rotation, [0.0, 1.0, 0.0]),
        rotation,
    }
}

/// Emits emitter `e`'s particles (an `Elements` source) of `system` into
/// `p` from `parents`, no more than `cap` living at once.
pub(super) fn emit(
    (system, e): (&ParticleSystemDesc, &EmitterDesc),
    p: &mut ParticleFrame,
    (frame, rate): (i32, f32),
    aim: Aim,
    parents: &Parents,
    cap: usize,
) {
    let Some((_, list)) = parents.by_emitter.iter().find(|(id, _)| *id == e.id) else {
        return;
    };
    let frame_seed = system.seed ^ (frame as u64).wrapping_mul(FRAME_SALT);
    for parent in list {
        let want = rate * parent.amount;
        let chance = Rand::new(frame_seed, parent.key).get(0);
        let count = (want.floor() + f32::from(u8::from(chance < want.fract()))).min(cap as f32);
        for _ in 0..count as usize {
            if p.len() >= cap {
                // Full: the rest would be refused one by one.
                return;
            }
            let r = Rand::new(system.seed, p.next_id);
            let dir = cone(aim.up, e.spread, &r);
            let at = p.len();
            let moving = scale(parent.velocity, e.inherit);
            spawn(system, e, p, parent.at, dir, moving, aim.rotation, cap);
            take_values(p, at, parent, &e.values);
        }
    }
}

/// Gives new particle `at` its parent's values, the emitter's own
/// (`given`) on top, and its generation.
fn take_values(p: &mut ParticleFrame, at: usize, parent: &Parent, given: &[(String, f32)]) {
    let n = p.len();
    for (name, v) in parent.values.iter().chain(given) {
        p.values.set(name, at, n, *v);
    }
    p.values.set(GENERATION, at, n, parent.generation + 1.0);
}
