//! Whitewater in a simulation (whitewater.rs is the solver): which liquid
//! each whitewater of the setup reads, the box and gravity it moves in,
//! and where the bodies are at a frame.

use rapier3d::math::Pose as RPose;
use rapier3d::parry::query::Ray;
use rapier3d::prelude::SharedShape;

use crate::clock::Clock;
use crate::flip::{FlipDesc, FlipFrame};
use crate::rapier_solver::rapier_pose;
use crate::results::FrameState;
use crate::rule_fields::Fields;
use crate::rules::{RuleTarget, Rules};
use crate::setup::{SimSetup, Vec3};
use crate::shape_cache::ShapeCache;
use crate::smoke_world::{SmokeCollider, body_colliders, vector};
use crate::whitewater::{
    BodyPush, WhitewaterBodies, WhitewaterCrossing, WhitewaterDesc, WhitewaterDomain,
    WhitewaterForces, WhitewaterFrame, WhitewaterPush, WhitewaterWorld, whitewater_step,
};

/// m/s: a body moving slower than this where a particle is in it leaves
/// the particle to the still-body rules (spray lands, foam and bubbles
/// stay before it); faster, it pushes the particle ahead.
const PUSHES_FROM: f32 = 0.05;

/// One whitewater of the setup.
struct Run {
    desc: WhitewaterDesc,
    /// Which of a frame's liquids it reads (they are in id order).
    liquid: usize,
    /// The liquid's box and walls, as its setup gives them.
    domain: WhitewaterDomain,
    /// m/s², the setup's gravity times the liquid's scale.
    gravity: Vec3,
    /// Bodies are in its way, as they are in its liquid's.
    collide: bool,
    /// Something reads its values (a rule, a smoke source or an
    /// emitter): it writes its particles' kind into them.
    read: bool,
}

/// The setup's whitewaters, in id order.
pub(crate) struct WhitewaterRuns {
    runs: Vec<Run>,
    colliders: Vec<SmokeCollider>,
    /// The setup's forces, for spray and bubbles.
    forces: crate::forces::ForceField,
    /// Simulated time: each frame's step length (slow motion).
    clock: Clock,
}

/// One body collider where it is at a frame, with the box around it
/// and how the body moves.
struct Solid<'a> {
    shape: &'a SharedShape,
    pose: RPose,
    low: Vec3,
    high: Vec3,
    /// The body's origin, linear and angular velocity.
    origin: Vec3,
    linear: Vec3,
    angular: Vec3,
}

impl Solid<'_> {
    fn holds(&self, p: Vec3) -> bool {
        (0..3).all(|a| p[a] >= self.low[a] && p[a] <= self.high[a])
            && self.shape.contains_point(&self.pose, vector(p))
    }

    /// How fast the body moves at `p`, m/s.
    fn velocity_at(&self, p: Vec3) -> Vec3 {
        let [wx, wy, wz] = self.angular;
        let [rx, ry, rz] = [0, 1, 2].map(|a| p[a] - self.origin[a]);
        let spin = [wy * rz - wz * ry, wz * rx - wx * rz, wx * ry - wy * rx];
        [0, 1, 2].map(|a| self.linear[a] + spin[a])
    }

    /// Where the way from `from` to `to` first meets its surface: the
    /// surface's normal there, facing `from`. A thin wall (a mesh with
    /// no inside, as a glass is) holds no point, so [`Solid::holds`]
    /// alone let whitewater straight through it.
    fn crossing(&self, from: Vec3, to: Vec3) -> Option<Vec3> {
        let way = [0, 1, 2].map(|a| to[a] - from[a]);
        let apart =
            (0..3).any(|a| from[a].max(to[a]) < self.low[a] || from[a].min(to[a]) > self.high[a]);
        if apart || way == [0.0; 3] {
            return None;
        }
        let ray = Ray::new(vector(from), vector(way));
        let hit = self
            .shape
            .cast_ray_and_get_normal(&self.pose, &ray, 1.0, false)?;
        let n = hit.normal;
        let facing = if n.dot(vector(way)) > 0.0 { -n } else { n };
        Some([facing.x, facing.y, facing.z])
    }

    /// Where it pushes `p`, inside it, when it moves there.
    fn push(&self, p: Vec3) -> Option<BodyPush> {
        if !self.holds(p) {
            return None;
        }
        let velocity = self.velocity_at(p);
        let speed = velocity.iter().map(|c| c * c).sum::<f32>().sqrt();
        if speed < PUSHES_FROM {
            return None;
        }
        let near = self.shape.project_point(&self.pose, vector(p), true);
        let surface = [near.point.x, near.point.y, near.point.z];
        let out = [0, 1, 2].map(|a| surface[a] - p[a]);
        let length = out.iter().map(|c| c * c).sum::<f32>().sqrt();
        // Right on the surface: out along the way the body moves.
        let normal = if length > 1.0e-6 {
            out.map(|c| c / length)
        } else {
            velocity.map(|c| c / speed)
        };
        Some(BodyPush {
            surface,
            normal,
            velocity,
        })
    }
}

impl WhitewaterRuns {
    /// `None` when the setup has no whitewater. A whitewater whose liquid
    /// the setup doesn't have is left out (`SimSetup::validate` refuses
    /// such a setup).
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Option<WhitewaterRuns> {
        if setup.whitewaters.is_empty() {
            return None;
        }
        let mut liquids: Vec<&FlipDesc> = setup.flips.iter().collect();
        liquids.sort_by_key(|f| f.id);
        let mut descs = setup.whitewaters.clone();
        descs.sort_by_key(|w| w.id);
        let runs = descs
            .into_iter()
            .filter_map(|desc| {
                let liquid = liquids.iter().position(|f| f.id == desc.liquid)?;
                let of = liquids[liquid];
                let read = reads(setup, desc.id);
                Some(Run {
                    read,
                    liquid,
                    domain: WhitewaterDomain::from(of),
                    gravity: setup.settings.gravity.map(|g| g * of.gravity_scale),
                    collide: of.collide,
                    desc,
                })
            })
            .collect();
        let clock = Clock::new(&setup.settings);
        Some(WhitewaterRuns {
            runs,
            forces: crate::forces::ForceField::new(&setup.forces, &[], &clock),
            colliders: body_colliders(setup, shapes),
            clock,
        })
    }

    /// The whitewater of the start frame: none yet.
    pub fn start(&self) -> Vec<WhitewaterFrame> {
        let empty = |run: &Run| WhitewaterFrame {
            whitewater: run.desc.id,
            ..WhitewaterFrame::default()
        };
        self.runs.iter().map(empty).collect()
    }

    /// Whether `state` is the whitewater of these runs (a cached frame's
    /// may be of an earlier setup, or of a damaged file).
    pub fn fits(&self, state: &[WhitewaterFrame]) -> bool {
        state.len() == self.runs.len()
            && (self.runs.iter().zip(state))
                .all(|(run, frame)| frame.whitewater == run.desc.id && frame.is_consistent())
    }

    /// Steps every whitewater in `state` into `frame`, over that frame's
    /// liquids and around its bodies, then runs the rules on it (reading
    /// `fields`) and takes out what they remove.
    pub fn step(
        &self,
        state: &mut [WhitewaterFrame],
        liquids: &[FlipFrame],
        bodies: &FrameState,
        frame: i32,
        (rules, fields): (&Rules, &Fields),
    ) {
        let seconds = self.clock.step_seconds(frame) as f32;
        let solids = self.solids(bodies);
        let inside = |p: Vec3| solids.iter().any(|s| s.holds(p));
        let inside: &WhitewaterBodies<'_> = &inside;
        let push = |p: Vec3| solids.iter().find_map(|s| s.push(p));
        let push: &WhitewaterPush<'_> = &push;
        let crosses = |from: Vec3, to: Vec3| solids.iter().find_map(|s| s.crossing(from, to));
        let crosses: &WhitewaterCrossing<'_> = &crosses;
        for (run, state) in self.runs.iter().zip(state) {
            let Some(liquid) = liquids.get(run.liquid) else {
                continue;
            };
            let world = WhitewaterWorld {
                domain: run.domain,
                gravity: run.gravity,
                bodies: (run.collide && !solids.is_empty()).then_some(inside),
                push: (run.collide && !solids.is_empty()).then_some(push),
                crosses: (run.collide && !solids.is_empty()).then_some(crosses),
                forces: (!self.forces.is_empty()).then_some(WhitewaterForces {
                    field: &self.forces,
                    air: fields,
                    id: run.desc.id,
                }),
                read_depth: rules.reads_value(
                    RuleTarget::Whitewater(run.desc.id),
                    crate::whitewater::DEPTH,
                ),
            };
            whitewater_step(&run.desc, liquid, &world, seconds, frame, state);
            if run.read {
                state.mark_kinds();
            }
            if rules.touch_whitewater(run.desc.id) {
                rules.apply_whitewaters(std::slice::from_mut(state), frame, fields);
                state.remove_marked();
            }
        }
    }

    /// Every collider of a body `bodies` has, where it is there.
    fn solids(&self, bodies: &FrameState) -> Vec<Solid<'_>> {
        let placed = self.colliders.iter().filter_map(|c| {
            let body = bodies.body(c.body)?;
            let pose = rapier_pose(body.pose) * c.offset;
            let aabb = c.shape.compute_aabb(&pose);
            Some(Solid {
                shape: &c.shape,
                pose,
                low: [aabb.mins.x, aabb.mins.y, aabb.mins.z],
                high: [aabb.maxs.x, aabb.maxs.y, aabb.maxs.z],
                origin: body.pose.position,
                linear: body.velocity.linear,
                angular: body.velocity.angular,
            })
        });
        placed.collect()
    }
}

/// Whether a rule, a smoke source or an emitter of `setup` reads
/// whitewater `id`'s values.
fn reads(setup: &SimSetup, id: crate::whitewater::WhitewaterId) -> bool {
    let target = RuleTarget::Whitewater(id);
    let ruled = setup.rules.iter().any(|r| r.target == target);
    let followed = (setup.smokes.iter().flat_map(|s| &s.sources)).any(|s| {
        matches!(s.from, Some(crate::smoke::SmokeFrom::Whitewater { whitewater, .. }) if whitewater == id)
    });
    let emitted = (setup.particles.iter().flat_map(|p| &p.emitters)).any(|e| {
        matches!(e.source, crate::particles::EmitterSource::Elements { from, .. } if from == target)
    });
    ruled || followed || emitted
}
