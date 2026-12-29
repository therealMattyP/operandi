//! The AVBD rigid-body solver (Augmented Vertex Block Descent; Giles,
//! Diaz and Yuksel, SIGGRAPH 2025), the second solver behind the
//! [`Solver`] trait. Rapier stays as the comparison and fallback (Jason,
//! 2026-12-06, decision 3).
//!
//! Each substep moves every awake dynamic body in turn (in `BodyId`
//! order) to where its inertia and its contacts' forces balance, then
//! updates the contact forces and stiffnesses; that sweep repeats
//! `iterations` times. No threads, a fixed order, and only `+ - * / sqrt`
//! plus Parry's deterministic build, so the same scene gives the same bits
//! on every machine. A snapshot is the whole state (bodies, contacts with
//! their forces and stiffnesses), so a restored run carries on exactly.
//!
//! The step is ported from avbd-demo3d (`solver.cpp`) by Chris Giles, MIT
//! licence; its notice is in LICENSES/MIT-avbd-demo3d.txt. Added here:
//! any collider shape (Parry's contacts), several colliders per body with
//! a full inertia tensor, kinematic tracks, sleeping, and snapshots.

use parry3d::bounding_volume::BoundingVolume;
use parry3d::mass_properties::MassProperties;
use parry3d::math::{Matrix, Pose as PPose, Rotation, Vector};
use serde::{Deserialize, Serialize};

use crate::avbd_contacts::{
    BodyView, ColliderInfo, Pair, candidate_pairs, deepest, stamp, tuning, update_forces,
    update_pair,
};
use crate::avbd_joints::{Joint, JointBody, JointState, broken, fresh_states};
use crate::avbd_math::{System6, rotation_between, turned};
use crate::avbd_restitution::{Moving, bounce, normal_speeds};
use crate::avbd_substeps::{Traveller, substep_factor};
use crate::clock::Clock;
use crate::error::{PhysicsError, Result};
use crate::forces::{ForceField, Probe, WAKE_ACCELERATION};
use crate::mpm_world::{Meeting, Mover, Pushed, find_supports};
use crate::rapier_solver::{MIN_VOLUME, shared_shape};
use crate::results::{BodyState, Contact, FrameState};
use crate::setup::{
    BodyDesc, BodyId, BodyKind, ColliderDesc, KinematicTrack, MassSpec, Pose, SimSetup, Velocity,
};
use crate::shape_cache::ShapeCache;
use crate::solver::{SolvedFrame, Solver};

/// Sleeping, as in Rapier's defaults scaled to metres: a body slower than
/// this for this long goes to sleep.
const SLEEP_LINEAR: f32 = 0.05;
const SLEEP_ANGULAR: f32 = 0.1;
const SLEEP_SECONDS: f32 = 0.5;

/// What never changes during a run, but `kind` for a dynamic body the
/// stepper holds (`Solver::set_active`: kinematic, with no track).
struct BodyConst {
    id: BodyId,
    kind: BodyKind,
    /// Dynamic in the setup.
    dynamic: bool,
    mass: f32,
    /// About the centre of mass, in the body's frame.
    inertia: Matrix,
    /// The centre of mass in the body's frame.
    com: Vector,
    may_sleep: bool,
    /// Per second (BodyDesc), as Rapier applies it.
    linear_damping: f32,
    angular_damping: f32,
    /// Share of the solver's gravity that pulls it.
    gravity_scale: f32,
    track: Option<KinematicTrack>,
    /// How far any of its colliders reaches from the centre of mass.
    radius: f32,
    /// Its thinnest collider's thinnest extent, metres (`avbd_substeps`).
    thin: f32,
}

/// What a step changes: all of it goes into a snapshot.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Motion {
    /// Centre of mass and rotation.
    x: Vector,
    q: Rotation,
    v: Vector,
    w: Vector,
    /// Last substep's linear velocity, for the adaptive warm start.
    v_prev: Vector,
    asleep: bool,
    /// How long it has been slow enough to sleep, seconds.
    still: f32,
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    ids: Vec<u64>,
    motions: Vec<Motion>,
    pairs: Vec<Pair>,
}

struct ColliderConst {
    body: u32,
    shape: parry3d::shape::SharedShape,
    offset: PPose,
    desc: ColliderDesc,
}

pub struct AvbdSolver {
    bodies: Vec<BodyConst>,
    motions: Vec<Motion>,
    colliders: Vec<ColliderConst>,
    /// Contacts of the last substep, sorted by collider pair.
    pairs: Vec<Pair>,
    /// Constraints in id order (avbd_joints.rs), their changing state, and
    /// for each body the joints it is part of.
    joints: Vec<Joint>,
    joint_states: Vec<JointState>,
    joints_of: Vec<Vec<u32>>,
    substeps: u32,
    /// This frame's substeps: `substeps` or more (`avbd_substeps`).
    frame_substeps: u32,
    iterations: u32,
    /// Seconds per substep.
    h: f32,
    gravity: Vector,
    /// Forces and goals (forces.rs).
    field: ForceField,
    /// A liquid's lift through the frame (`Solver::read_lift`): per body
    /// index, force and moment.
    lifts: Vec<(usize, Vector, Vector)>,
    /// Joints that follow other joints (joint_couple.rs).
    couplings: crate::joint_couple::Couplings,
    /// Simulated time: each frame's step length (slow motion). Joints
    /// keep the stiffness scale of the first step's length.
    clock: Clock,
}

impl AvbdSolver {
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Result<AvbdSolver> {
        setup.validate()?;
        let setup = setup.clone().normalized();
        let s = &setup.settings;
        let mut bodies = Vec::with_capacity(setup.bodies.len());
        let mut motions = Vec::with_capacity(setup.bodies.len());
        let mut colliders = Vec::new();
        let mut descs = setup.colliders.iter().peekable();
        for (index, desc) in setup.bodies.iter().enumerate() {
            let mut own = Vec::new();
            while let Some(c) = descs.next_if(|c| c.body == desc.id) {
                own.push(build_collider(c, index as u32, shapes)?);
            }
            let track = setup
                .kinematic_tracks
                .iter()
                .find(|t| t.body == desc.id)
                .cloned();
            let (body, motion) = build_body(desc, &own, track);
            bodies.push(body);
            motions.push(motion);
            colliders.extend(own);
        }
        shapes.retain_only(setup.colliders.iter().map(|c| &c.shape));
        let h = (s.frame_rate.frame_seconds() / f64::from(s.substeps)) as f32;
        let joints = build_joints(&setup, &bodies, &motions, h);
        let mut joints_of = vec![Vec::new(); bodies.len()];
        for (j, joint) in joints.iter().enumerate() {
            for body in joint.bodies.into_iter().flatten() {
                joints_of[body as usize].push(j as u32);
            }
        }
        Ok(AvbdSolver {
            bodies,
            motions,
            colliders,
            pairs: Vec::new(),
            joint_states: fresh_states(&joints),
            joints,
            joints_of,
            substeps: s.substeps,
            frame_substeps: s.substeps,
            iterations: s.iterations,
            h,
            gravity: Vector::from_array(s.gravity),
            field: ForceField::new(&setup.forces, &setup.goals, &Clock::new(s)),
            lifts: Vec::new(),
            couplings: crate::joint_couple::Couplings::new(&setup.constraints, &setup.bodies),
            clock: Clock::new(s),
        })
    }

    fn moves(&self, body: usize) -> bool {
        self.bodies[body].kind == BodyKind::Dynamic && !self.motions[body].asleep
    }

    /// One substep towards `frame`; `t` is how far through the frame it ends.
    fn substep(&mut self, frame: i32, t: f32) {
        self.apply_forces(frame, t);
        self.apply_lifts();
        self.apply_couplings();
        let mut starts = self.start_bodies(frame, t);
        self.start_joints(&starts);
        self.find_contacts(&starts);
        self.wake_touched();
        self.bounce(&mut starts);
        let mut views = self.views(&starts);
        let touching = self.pairs_by_body();
        for _ in 0..self.iterations {
            for (body, pairs) in touching.iter().enumerate() {
                if self.moves(body) {
                    self.move_body(body, pairs, &starts, &mut views);
                }
            }
            for pair in &mut self.pairs {
                update_forces(pair, &views);
            }
            for (joint, state) in self.joints.iter().zip(&mut self.joint_states) {
                joint.update(state, &views, self.h);
            }
        }
        self.update_velocities(&starts);
        self.settle();
    }

    /// Changes the velocity of every dynamic body a force or goal reaches,
    /// for the substep ending `t` through the step to `frame` (forces.rs).
    fn apply_forces(&mut self, frame: i32, t: f32) {
        if self.field.is_empty() {
            return;
        }
        let mut indices = Vec::new();
        let mut probes = Vec::new();
        for (i, (body, m)) in self.bodies.iter().zip(&self.motions).enumerate() {
            if body.kind != BodyKind::Dynamic {
                continue;
            }
            indices.push(i);
            probes.push(Probe {
                id: body.id,
                com: m.x.to_array(),
                origin: (m.x - m.q * body.com).to_array(),
                rotation: m.q.to_array(),
                linear: m.v.to_array(),
                angular: m.w.to_array(),
                mass: body.mass.max(f32::MIN_POSITIVE),
            });
        }
        let pushes = self.field.pushes(&probes, frame, t, self.h);
        for (i, push) in indices.into_iter().zip(pushes) {
            let m = &mut self.motions[i];
            if push.is_zero() || (m.asleep && push.strength(self.h) < WAKE_ACCELERATION) {
                continue;
            }
            m.asleep = false;
            m.still = 0.0;
            m.v += Vector::from_array(push.linear);
            m.w += Vector::from_array(push.angular);
            let body = &self.bodies[i];
            if push.torque != [0.0; 3] && body.inertia.determinant() > 0.0 {
                let r = Matrix::from_quat(m.q);
                let inv_inertia = r * body.inertia.inverse() * r.transpose();
                m.w += inv_inertia * Vector::from_array(push.torque);
            }
        }
    }

    /// Gives the bodies a liquid lifts their lift for one substep.
    fn apply_lifts(&mut self) {
        for &(i, force, torque) in &self.lifts {
            let (body, m) = (&self.bodies[i], &mut self.motions[i]);
            if body.mass <= 0.0 {
                continue;
            }
            m.asleep = false;
            m.still = 0.0;
            m.v += force * (self.h / body.mass);
            if body.inertia.determinant() > 0.0 {
                let r = Matrix::from_quat(m.q);
                let inv_inertia = r * body.inertia.inverse() * r.transpose();
                m.w += inv_inertia * torque * self.h;
            }
        }
    }

    /// Moves coupled joints on together for the coming substep
    /// (joint_couple.rs).
    fn apply_couplings(&mut self) {
        if self.couplings.is_empty() {
            return;
        }
        let ids = self.couplings.bodies();
        let index: Vec<Option<usize>> = (ids.iter())
            .map(|&id| self.bodies.binary_search_by_key(&id, |b| b.id).ok())
            .collect();
        let seen: Vec<_> = (index.iter())
            .map(|&i| {
                let (body, m) = (&self.bodies[i?], &self.motions[i?]);
                let free = body.kind == BodyKind::Dynamic && body.inertia.determinant() > 0.0;
                let r = Matrix::from_quat(m.q);
                Some(crate::joint_couple::CoupledBody {
                    origin: m.x - m.q * body.com,
                    rotation: m.q,
                    com: m.x,
                    linear: m.v,
                    angular: m.w,
                    inv_mass: if free { 1.0 / body.mass } else { 0.0 },
                    inv_inertia: if free {
                        r * body.inertia.inverse() * r.transpose()
                    } else {
                        Matrix::ZERO
                    },
                })
            })
            .collect();
        let changes = self.couplings.velocity_changes(&seen, self.h);
        for (i, (dv, dw)) in index.into_iter().zip(changes) {
            let Some(i) = i else {
                continue;
            };
            if self.bodies[i].kind != BodyKind::Dynamic
                || (dv == Vector::ZERO && dw == Vector::ZERO)
            {
                continue;
            }
            let m = &mut self.motions[i];
            m.asleep = false;
            m.still = 0.0;
            m.v += dv;
            m.w += dw;
        }
    }

    /// Every body for the bounce: where it is (or, given `starts`, where it
    /// began the substep) and how fast it moves.
    fn moving(&self, starts: &[Start]) -> Vec<Moving> {
        let mut all = Vec::with_capacity(self.bodies.len());
        for (i, (body, m)) in self.bodies.iter().zip(&self.motions).enumerate() {
            let q = starts.get(i).map_or(m.q, |s| s.q);
            let r = Matrix::from_quat(q);
            let free = self.moves(i) && body.inertia.determinant() > 0.0;
            all.push(Moving {
                q,
                v: m.v,
                w: m.w,
                inv_mass: if free { 1.0 / body.mass } else { 0.0 },
                inv_inertia: if free {
                    r * body.inertia.inverse() * r.transpose()
                } else {
                    Matrix::ZERO
                },
            });
        }
        all
    }

    /// Bounces every point that will meet this substep faster than a
    /// small threshold (`avbd_restitution`), before the position solve:
    /// the solve would push a row of touching bodies along together as if
    /// they were one (Newton's cradle), and putting the bounce back after it
    /// can't undo that. A body whose speed changes has its guess and its
    /// inertial target moved on by the change. Does nothing when no pair
    /// bounces.
    fn bounce(&mut self, starts: &mut [Start]) {
        let mut moving = self.moving(starts);
        let came_in = normal_speeds(&self.pairs, &moving);
        if came_in.iter().all(Vec::is_empty) {
            return;
        }
        let threshold = 2.0 * self.gravity.length() * self.h;
        bounce(&self.pairs, &came_in, &mut moving, threshold, self.h);
        let h = self.h;
        for ((m, s), after) in self.motions.iter_mut().zip(starts).zip(moving) {
            let (dv, dw) = (after.v - m.v, after.w - m.w);
            if dv == Vector::ZERO && dw == Vector::ZERO {
                continue;
            }
            m.v = after.v;
            m.w = after.w;
            m.x += dv * h;
            m.q = turned(m.q, dw * h);
            s.x_inertial += dv * h;
            s.q_inertial = turned(s.q_inertial, dw * h);
        }
    }

    /// Saves where every body starts, places kinematic bodies on their
    /// track, and gives awake dynamic bodies their warm-started guess
    /// (VBD's adaptive warm start). Returns the start poses and, for moving
    /// bodies, where inertia alone would take them.
    fn start_bodies(&mut self, frame: i32, t: f32) -> Vec<Start> {
        let h = self.h;
        let mut starts = Vec::with_capacity(self.bodies.len());
        for (body, m) in self.bodies.iter().zip(&mut self.motions) {
            let g = self.gravity * body.gravity_scale;
            let g_len = g.length();
            let start = Start {
                x: m.x,
                q: m.q,
                x_inertial: m.x + m.v * h + g * (h * h),
                q_inertial: turned(m.q, m.w * h),
            };
            starts.push(start);
            if let Some(pose) = body.track.as_ref().and_then(|tr| track_pose(tr, frame, t)) {
                let q = rotation(pose.rotation);
                m.x = Vector::from_array(pose.position) + q * body.com;
                m.q = q;
            }
            if body.kind != BodyKind::Dynamic || m.asleep {
                continue;
            }
            let along_g = if g_len > 0.0 {
                ((m.v - m.v_prev) / h).dot(g) / (g_len * g_len)
            } else {
                0.0
            };
            let weight = if along_g.is_finite() {
                along_g.clamp(0.0, 1.0)
            } else {
                0.0
            };
            m.x = m.x + m.v * h + g * (weight * h * h);
            m.q = turned(m.q, m.w * h);
        }
        starts
    }

    /// Every body where it started the substep (the warm-started guess
    /// moved the moving ones on already).
    fn start_views(&self, starts: &[Start]) -> Vec<BodyView> {
        self.views(starts)
            .into_iter()
            .zip(starts)
            .map(|(v, s)| BodyView {
                x: s.x,
                q: s.q,
                dx: Vector::ZERO,
                dq: Vector::ZERO,
                ..v
            })
            .collect()
    }

    /// Each joint's errors where the bodies started the substep, and its
    /// warm-started forces.
    fn start_joints(&mut self, starts: &[Start]) {
        if self.joints.is_empty() {
            return;
        }
        let views = self.start_views(starts);
        for (joint, state) in self.joints.iter().zip(&mut self.joint_states) {
            joint.start_step(state, &views, self.h);
        }
    }

    /// Body pairs an unbroken joint keeps from colliding, sorted.
    fn kept_apart(&self) -> Vec<[u32; 2]> {
        let mut apart: Vec<[u32; 2]> = self
            .joints
            .iter()
            .zip(&self.joint_states)
            .filter(|(j, s)| j.keeps_apart && !s.broken)
            .filter_map(|(j, _)| match j.bodies {
                [Some(a), Some(b)] => Some([a.min(b), a.max(b)]),
                _ => None,
            })
            .collect();
        apart.sort_unstable();
        apart
    }

    /// Finds this substep's contacts, carrying on last substep's forces.
    fn find_contacts(&mut self, starts: &[Start]) {
        // Contacts are measured where the bodies started the substep.
        let views = self.start_views(starts);
        let infos = self.collider_infos(starts);
        let dynamic = |b: u32| self.bodies[b as usize].kind == BodyKind::Dynamic;
        let mut candidates = candidate_pairs(&infos, dynamic);
        let apart = self.kept_apart();
        if !apart.is_empty() {
            candidates.retain(|ids| {
                let [a, b] = ids.map(|c| infos[c as usize].body);
                apart.binary_search(&[a.min(b), a.max(b)]).is_err()
            });
        }
        let old = std::mem::take(&mut self.pairs);
        for ids in candidates {
            let previous = old
                .binary_search_by(|p| p.colliders.cmp(&ids))
                .ok()
                .map(|i| &old[i]);
            if let Some(pair) = update_pair(ids, &infos, &views, previous, self.h) {
                self.pairs.push(pair);
            }
        }
    }

    /// Each collider where its body started the substep, with a bounding
    /// box grown by how far it may move during it.
    fn collider_infos(&self, starts: &[Start]) -> Vec<ColliderInfo> {
        self.colliders
            .iter()
            .map(|c| {
                let b = c.body as usize;
                let m = &self.motions[b];
                let body_pose = origin_pose(starts[b].x, starts[b].q, self.bodies[b].com);
                let pose = body_pose * c.offset;
                let travel = (m.v.length() + m.w.length() * self.bodies[b].radius) * self.h;
                // Half the look-ahead on each side: a pair is found as
                // far apart as `update_pair` looks for its contacts.
                let grow = c.desc.margin + travel + 0.5 * tuning::LOOK_AHEAD;
                let reach = c.shape.compute_aabb(&pose).loosened(grow);
                ColliderInfo {
                    body: c.body,
                    shape: c.shape.clone(),
                    pose,
                    friction: c.desc.friction,
                    restitution: c.desc.restitution,
                    margin: c.desc.margin,
                    group: c.desc.group,
                    travel,
                    reach,
                }
            })
            .collect()
    }

    /// How many times the scene's substeps the frame of `seconds` needs
    /// (`avbd_substeps`). Joints keep the stiffness of the scene's own
    /// substep length, so a scene with joints keeps its substeps.
    fn substep_factor(&self, seconds: f32) -> u32 {
        if !self.joints.is_empty() {
            return 1;
        }
        let travellers: Vec<Traveller> = self
            .colliders
            .iter()
            .map(|c| {
                let b = c.body as usize;
                let (body, m) = (&self.bodies[b], &self.motions[b]);
                let pose = origin_pose(m.x, m.q, body.com) * c.offset;
                let awake = body.dynamic && !m.asleep;
                Traveller {
                    body: c.body,
                    start: c.shape.compute_aabb(&pose),
                    travel: (m.v.length() + m.w.length() * body.radius) * seconds,
                    thin: awake.then_some(body.thin),
                }
            })
            .collect();
        substep_factor(&travellers, self.substeps)
    }

    /// A sleeping body touched by something moving fast enough wakes up.
    fn wake_touched(&mut self) {
        let fast = |m: &Motion, kind: BodyKind| {
            (kind != BodyKind::Static && !m.asleep)
                && (m.v.length() > SLEEP_LINEAR || m.w.length() > SLEEP_ANGULAR)
        };
        let mut wake = Vec::new();
        let joined = self
            .joints
            .iter()
            .zip(&self.joint_states)
            .filter(|(_, s)| !s.broken)
            .filter_map(|(j, _)| match j.bodies {
                [Some(a), Some(b)] => Some([a, b]),
                _ => None,
            });
        let touching = self.pairs.iter().map(|p| p.bodies);
        for bodies in touching.chain(joined) {
            let [a, b] = bodies.map(|i| i as usize);
            let (ma, mb) = (&self.motions[a], &self.motions[b]);
            if ma.asleep && fast(mb, self.bodies[b].kind) {
                wake.push(a);
            }
            if mb.asleep && fast(ma, self.bodies[a].kind) {
                wake.push(b);
            }
        }
        for body in wake {
            let m = &mut self.motions[body];
            m.asleep = false;
            m.still = 0.0;
        }
    }

    /// For each body, its pairs (index, and 0 when it is the pair's A or 1
    /// when B), in pair order.
    fn pairs_by_body(&self) -> Vec<Vec<(u32, u8)>> {
        let mut touching = vec![Vec::new(); self.bodies.len()];
        for (i, pair) in self.pairs.iter().enumerate() {
            for (which, &body) in pair.bodies.iter().enumerate() {
                touching[body as usize].push((i as u32, which as u8));
            }
        }
        touching
    }

    fn views(&self, starts: &[Start]) -> Vec<BodyView> {
        self.bodies
            .iter()
            .zip(&self.motions)
            .zip(starts)
            .map(|((body, m), s)| BodyView {
                x: m.x,
                q: m.q,
                dx: m.x - s.x,
                dq: rotation_between(s.q, m.q),
                q0: s.q,
                mass: if body.kind == BodyKind::Dynamic {
                    body.mass
                } else {
                    0.0
                },
            })
            .collect()
    }

    /// Moves one body to where its inertia and contacts balance (paper,
    /// eq. 4): one 6x6 solve.
    fn move_body(
        &mut self,
        body: usize,
        touching: &[(u32, u8)],
        starts: &[Start],
        views: &mut [BodyView],
    ) {
        let (b, s) = (&self.bodies[body], &starts[body]);
        let m = &self.motions[body];
        let h2 = self.h * self.h;
        let r = Matrix::from_quat(s.q);
        let inertia = r * b.inertia * r.transpose();
        let mut sys = System6 {
            lin: Matrix::from_diagonal(Vector::splat(b.mass / h2)),
            ang: inertia * (1.0 / h2),
            cross: Matrix::ZERO,
        };
        let mut rhs = [
            (m.x - s.x_inertial) * (b.mass / h2),
            inertia * rotation_between(s.q_inertial, m.q) * (1.0 / h2),
        ];
        for &(pair, which) in touching {
            stamp(
                &self.pairs[pair as usize],
                usize::from(which),
                views,
                &mut sys,
                &mut rhs,
            );
        }
        for &j in &self.joints_of[body] {
            let j = j as usize;
            self.joints[j].stamp(
                &self.joint_states[j],
                body as u32,
                views,
                self.h,
                &mut sys,
                &mut rhs,
            );
        }
        let Some((dx, dq)) = sys.solve(-rhs[0], -rhs[1]) else {
            return;
        };
        let m = &mut self.motions[body];
        m.x += dx;
        m.q = turned(m.q, dq);
        views[body].x = m.x;
        views[body].q = m.q;
        views[body].dx = m.x - s.x;
        views[body].dq = rotation_between(s.q, m.q);
    }

    /// Velocities from where the bodies ended up.
    fn update_velocities(&mut self, starts: &[Start]) {
        let h = self.h;
        for ((body, m), s) in self.bodies.iter().zip(&mut self.motions).zip(starts) {
            m.v_prev = m.v;
            if body.kind == BodyKind::Static || m.asleep {
                continue;
            }
            m.v = (m.x - s.x) / h;
            m.w = rotation_between(s.q, m.q) / h;
            if body.kind == BodyKind::Dynamic {
                m.v /= 1.0 + h * body.linear_damping;
                m.w /= 1.0 + h * body.angular_damping;
            }
        }
    }

    /// Bodies slow enough for long enough go to sleep.
    fn settle(&mut self) {
        let h = self.h;
        for (body, m) in self.bodies.iter().zip(&mut self.motions) {
            if body.kind != BodyKind::Dynamic || m.asleep {
                continue;
            }
            let slow = m.v.length() < SLEEP_LINEAR && m.w.length() < SLEEP_ANGULAR;
            m.still = if slow && body.may_sleep {
                m.still + h
            } else {
                0.0
            };
            if m.still >= SLEEP_SECONDS {
                m.asleep = true;
                m.v = Vector::ZERO;
                m.w = Vector::ZERO;
                m.v_prev = Vector::ZERO;
            }
        }
    }

    fn frame_state(&self, frame: i32) -> FrameState {
        let bodies = self
            .bodies
            .iter()
            .zip(&self.motions)
            .map(|(b, m)| {
                let origin = origin_pose(m.x, m.q, b.com);
                BodyState {
                    id: b.id,
                    pose: Pose {
                        position: origin.translation.to_array(),
                        rotation: [m.q.x, m.q.y, m.q.z, m.q.w],
                    },
                    velocity: Velocity {
                        linear: m.v.to_array(),
                        angular: m.w.to_array(),
                    },
                    asleep: m.asleep,
                }
            })
            .collect();
        FrameState {
            frame,
            bodies,
            broken: broken(&self.joints, &self.joint_states),
            flips: Vec::new(),
            particles: Vec::new(),
            cloths: Vec::new(),
            mpms: Vec::new(),
            smokes: Vec::new(),
            whitewaters: Vec::new(),
            worlds: Vec::new(),
            shapes: Vec::new(),
            body_values: Default::default(),
            constraint_values: Default::default(),
        }
    }

    /// The deepest pushing point of every touching collider pair, sorted by
    /// body pair; the normal from the lower id to the higher.
    fn contacts(&self) -> Vec<Contact> {
        let views: Vec<BodyView> = self
            .motions
            .iter()
            .map(|m| BodyView {
                x: m.x,
                q: m.q,
                dx: Vector::ZERO,
                dq: Vector::ZERO,
                q0: m.q,
                mass: 0.0,
            })
            .collect();
        let mut contacts: Vec<Contact> = self
            .pairs
            .iter()
            .filter_map(|pair| {
                let (point, normal_ba, force) = deepest(pair, &views)?;
                let [a, b] = pair.bodies.map(|i| self.bodies[i as usize].id);
                // Colliders come in body order, so A has the lower id and
                // the normal from A to B is the reverse of AVBD's.
                Some(Contact {
                    bodies: [a, b],
                    point: point.to_array(),
                    normal: (-normal_ba).to_array(),
                    impulse: force * self.h,
                })
            })
            .collect();
        contacts.sort_by_key(|c| c.bodies);
        contacts
    }
}

/// A body's pose at the start of a substep, and where inertia alone takes it.
pub(crate) struct Start {
    x: Vector,
    q: Rotation,
    x_inertial: Vector,
    q_inertial: Rotation,
}

impl Solver for AvbdSolver {
    fn name(&self) -> &'static str {
        "avbd"
    }

    fn step_frame(&mut self, frame: i32) -> Result<SolvedFrame> {
        let seconds = self.clock.step_seconds(frame);
        self.frame_substeps = self.substeps * self.substep_factor(seconds as f32);
        self.h = (seconds / f64::from(self.frame_substeps)) as f32;
        for substep in 0..self.frame_substeps {
            let t = (substep + 1) as f32 / self.frame_substeps as f32;
            self.substep(frame, t);
        }
        Ok(self.current(frame))
    }

    fn movers(&self) -> Vec<Mover> {
        let mut movers: Vec<Mover> = (self.bodies.iter().zip(&self.motions))
            .filter(|(b, _)| b.kind == BodyKind::Dynamic && b.mass > 0.0)
            .map(|(b, m)| {
                let turn = Matrix::from_quat(m.q);
                Mover {
                    members: vec![b.id],
                    mass: b.mass,
                    com: m.x,
                    arm: Vector::ZERO,
                    inertia: turn * b.inertia * turn.transpose(),
                    linear: m.v,
                    angular: m.w,
                    asleep: m.asleep,
                    steps: self.frame_substeps,
                    supports: Vec::new(),
                }
            })
            .collect();
        let meetings = self.pairs.iter().flat_map(|pair| {
            let [a, b] = pair.bodies.map(|i| i as usize);
            let (ma, mb) = (&self.motions[a], &self.motions[b]);
            pair.points.iter().map(move |p| Meeting {
                bodies: [self.bodies[a].id, self.bodies[b].id],
                points: [ma.x + ma.q * p.r_a, mb.x + mb.q * p.r_b],
                // AVBD's points from B to A.
                normal: -p.basis[0],
                force: -p.lambda.x,
                friction: pair.friction,
            })
        });
        find_supports(&mut movers, meetings);
        movers
    }

    fn push(&mut self, pushes: &[Pushed]) {
        for p in pushes {
            let Ok(i) = self.bodies.binary_search_by_key(&p.body, |b| b.id) else {
                continue;
            };
            let m = &mut self.motions[i];
            m.x += p.shift;
            m.q = (p.turn * m.q).normalize();
            m.v += p.linear;
            m.w += p.angular;
            m.asleep = false;
            m.still = 0.0;
            if p.shift != Vector::ZERO {
                // Its contacts would pull it back to where it stuck.
                let i = i as u32;
                for pair in self.pairs.iter_mut().filter(|q| q.bodies.contains(&i)) {
                    for point in &mut pair.points {
                        point.stick = false;
                    }
                }
            }
        }
    }

    fn set_constraint(
        &mut self,
        desc: &crate::constraint::ConstraintDesc,
        enabled: bool,
        wake: bool,
    ) {
        let Ok(i) = self.joints.binary_search_by_key(&desc.id, |j| j.id) else {
            return;
        };
        if !self.joints[i].reset(desc, enabled) || !wake {
            return;
        }
        for body in self.joints[i].bodies.into_iter().flatten() {
            let m = &mut self.motions[body as usize];
            m.asleep = false;
            m.still = 0.0;
        }
    }

    fn set_force_values(&mut self, ids: &[BodyId], values: &crate::values::Values) {
        self.field.set_body_values(ids, values);
    }

    fn set_active(&mut self, body: BodyId, active: bool) {
        let Ok(i) = self.bodies.binary_search_by_key(&body, |b| b.id) else {
            return;
        };
        if !self.bodies[i].dynamic {
            return;
        }
        let was = self.bodies[i].kind == BodyKind::Dynamic;
        if was == active {
            return;
        }
        self.bodies[i].kind = if active {
            BodyKind::Dynamic
        } else {
            BodyKind::Kinematic
        };
        let m = &mut self.motions[i];
        m.v = Vector::ZERO;
        m.w = Vector::ZERO;
        m.v_prev = Vector::ZERO;
        m.asleep = false;
        m.still = 0.0;
    }

    fn current(&self, frame: i32) -> SolvedFrame {
        SolvedFrame {
            state: self.frame_state(frame),
            contacts: self.contacts(),
        }
    }

    fn set_hook(&mut self, hook: Option<std::sync::Arc<dyn crate::hooks::StepHook>>) {
        self.field.set_hook(hook);
    }

    fn read_air(&mut self, air: &crate::forces::AirAt) {
        let flows: Vec<_> = self.field.flows().collect();
        if flows.is_empty() {
            return;
        }
        let mut table = Vec::new();
        for (body, m) in self.bodies.iter().zip(&self.motions) {
            if body.kind != BodyKind::Dynamic {
                continue;
            }
            for &(force, domain) in &flows {
                if let Some(a) = air(domain, m.x.to_array(), body.radius) {
                    table.push(((force, body.id), a));
                }
            }
        }
        self.field.set_body_air(table);
    }

    fn read_lift(&mut self, lifts: &[(BodyId, crate::Vec3, crate::Vec3)]) {
        self.lifts = (lifts.iter())
            .filter_map(|&(id, force, torque)| {
                let i = self.bodies.binary_search_by_key(&id, |b| b.id).ok()?;
                (self.bodies[i].kind == BodyKind::Dynamic)
                    .then(|| (i, Vector::from_array(force), Vector::from_array(torque)))
            })
            .collect();
    }

    fn snapshot(&self) -> Result<Vec<u8>> {
        let snapshot = Snapshot {
            ids: self.bodies.iter().map(|b| b.id.0).collect(),
            motions: self.motions.clone(),
            pairs: self.pairs.clone(),
        };
        let error = |e: postcard::Error| PhysicsError::Solver(format!("snapshot: {e}"));
        let mut bytes = postcard::to_stdvec(&snapshot).map_err(error)?;
        // Joint states follow only when there are joints, so snapshots of
        // scenes without any stay as they were.
        if !self.joints.is_empty() {
            bytes.extend(postcard::to_stdvec(&self.joint_states).map_err(error)?);
        }
        // A custom joint's further rows follow only when there is one.
        if crate::avbd_joints::any_custom(&self.joints) {
            let rows = crate::avbd_joints::custom_rows(&self.joints, &self.joint_states);
            bytes.extend(postcard::to_stdvec(&rows).map_err(error)?);
        }
        self.couplings.seal(&mut bytes)?;
        Ok(bytes)
    }

    fn restore(&mut self, snapshot: &[u8]) -> Result<()> {
        let error = |e: postcard::Error| PhysicsError::Solver(format!("restore: {e}"));
        let mut couplings = self.couplings.clone();
        let snapshot = couplings.unseal(snapshot)?;
        let (snapshot, rest): (Snapshot, &[u8]) =
            postcard::take_from_bytes(snapshot).map_err(error)?;
        let joint_states = if self.joints.is_empty() {
            Vec::new()
        } else if crate::avbd_joints::any_custom(&self.joints) {
            let (states, rest): (Vec<JointState>, &[u8]) =
                postcard::take_from_bytes(rest).map_err(error)?;
            let rows: Vec<crate::avbd_joints::CustomRows> =
                postcard::from_bytes(rest).map_err(error)?;
            let mut states = states;
            if states.len() == self.joints.len()
                && !crate::avbd_joints::put_custom_rows(&self.joints, &mut states, &rows)
            {
                return Err(PhysicsError::Solver(
                    "restore: the snapshot is of other constraints".into(),
                ));
            }
            states
        } else {
            postcard::from_bytes::<Vec<JointState>>(rest).map_err(error)?
        };
        if joint_states.len() != self.joints.len() {
            return Err(PhysicsError::Solver(
                "restore: the snapshot is of other constraints".into(),
            ));
        }
        let same_bodies = snapshot.ids.len() == self.bodies.len()
            && snapshot.motions.len() == self.bodies.len()
            && snapshot
                .ids
                .iter()
                .zip(&self.bodies)
                .all(|(&id, b)| id == b.id.0);
        let n = self.colliders.len() as u32;
        let same_colliders = snapshot
            .pairs
            .iter()
            .all(|p| p.colliders.iter().all(|&c| c < n));
        if !(same_bodies && same_colliders) {
            return Err(PhysicsError::Solver(
                "restore: the snapshot is of other bodies".into(),
            ));
        }
        self.motions = snapshot.motions;
        self.pairs = snapshot.pairs;
        self.joint_states = joint_states;
        self.couplings = couplings;
        Ok(())
    }
}

/// The setup's constraints as AVBD joints, in id order.
fn build_joints(setup: &SimSetup, bodies: &[BodyConst], motions: &[Motion], h: f32) -> Vec<Joint> {
    let body = |id: BodyId| {
        let index = bodies.binary_search_by_key(&id, |b| b.id).ok()?;
        let (b, m) = (&bodies[index], &motions[index]);
        Some((
            index as u32,
            JointBody {
                x: m.x,
                q: m.q,
                radius: b.radius,
                mass: b.mass,
            },
        ))
    };
    setup
        .constraints
        .iter()
        .map(|c| Joint::new(c, body, h))
        .collect()
}

/// The body's origin pose from its centre of mass and rotation.
fn origin_pose(x: Vector, q: Rotation, com: Vector) -> PPose {
    PPose::from_parts(x - q * com, q)
}

fn rotation(q: crate::setup::Quat) -> Rotation {
    Rotation::from_xyzw(q[0], q[1], q[2], q[3]).normalize()
}

fn our_to_parry(pose: Pose) -> PPose {
    PPose::from_parts(Vector::from_array(pose.position), rotation(pose.rotation))
}

/// A kinematic track's pose a fraction `t` through the step to `frame`.
fn track_pose(track: &KinematicTrack, frame: i32, t: f32) -> Option<Pose> {
    let (from, to) = (track.pose_at(frame - 1)?, track.pose_at(frame)?);
    let (a, b) = (our_to_parry(from), our_to_parry(to));
    let q = a.rotation.slerp(b.rotation, t);
    Some(Pose {
        position: a.translation.lerp(b.translation, t).to_array(),
        rotation: [q.x, q.y, q.z, q.w],
    })
}

fn build_collider(
    desc: &ColliderDesc,
    body: u32,
    shapes: &mut ShapeCache,
) -> Result<ColliderConst> {
    let no_volume = || {
        PhysicsError::InvalidSetup(format!(
            "a collider of body {} has no volume (its points lie in a plane or a line)",
            desc.body.0
        ))
    };
    let shape = shapes
        .get_or_build(&desc.shape, || shared_shape(&desc.shape))
        .ok_or_else(no_volume)?;
    if !desc.shape.needs_unmoved_body() && shape.mass_properties(1.0).mass() <= MIN_VOLUME {
        return Err(no_volume());
    }
    Ok(ColliderConst {
        body,
        shape,
        offset: our_to_parry(desc.offset),
        desc: desc.clone(),
    })
}

/// A body's mass, inertia and centre of mass from its colliders (density
/// on each, or the body's mass shared by volume, as the Rapier solver
/// does), and its start state.
fn build_body(
    desc: &BodyDesc,
    own: &[ColliderConst],
    track: Option<KinematicTrack>,
) -> (BodyConst, Motion) {
    let unit: Vec<MassProperties> = own
        .iter()
        .map(|c| c.shape.mass_properties(1.0).transform_by(&c.offset))
        .collect();
    let volume: f32 = unit.iter().map(MassProperties::mass).sum();
    let mut total: Option<MassProperties> = None;
    for mp in &unit {
        let mass = match desc.mass {
            MassSpec::Density(d) => mp.mass() * d,
            MassSpec::Mass(m) if volume > 0.0 => m * mp.mass() / volume,
            MassSpec::Mass(m) => m / own.len() as f32,
        };
        let mut mp = *mp;
        mp.set_mass(mass, true);
        total = Some(total.map_or(mp, |t| t + mp));
    }
    let dynamic = desc.kind == BodyKind::Dynamic;
    let (mass, inertia, com) = match total {
        Some(mp) if dynamic => (mp.mass(), mp.reconstruct_inertia_matrix(), mp.local_com),
        _ => (0.0, Matrix::ZERO, Vector::ZERO),
    };
    let radius = own
        .iter()
        .map(|c| {
            let sphere = c.shape.compute_local_bounding_sphere();
            (c.offset.transform_point(sphere.center) - com).length() + sphere.radius
        })
        .fold(0.0, f32::max);
    let thin = own
        .iter()
        .map(|c| 2.0 * c.shape.compute_local_aabb().half_extents().min_element())
        .fold(f32::INFINITY, f32::min);
    let q = rotation(desc.start_pose.rotation);
    let v = Vector::from_array(desc.start_velocity.linear);
    let motion = Motion {
        x: Vector::from_array(desc.start_pose.position) + q * com,
        q,
        v: if dynamic { v } else { Vector::ZERO },
        w: if dynamic {
            Vector::from_array(desc.start_velocity.angular)
        } else {
            Vector::ZERO
        },
        v_prev: if dynamic { v } else { Vector::ZERO },
        asleep: dynamic && desc.start_asleep,
        still: 0.0,
    };
    let body = BodyConst {
        id: desc.id,
        kind: desc.kind,
        dynamic: desc.kind == BodyKind::Dynamic,
        mass,
        inertia,
        com,
        may_sleep: desc.may_sleep,
        linear_damping: desc.linear_damping.max(0.0),
        angular_damping: desc.angular_damping.max(0.0),
        gravity_scale: if desc.gravity_scale.is_finite() {
            desc.gravity_scale
        } else {
            1.0
        },
        track,
        radius,
        thin: if thin.is_finite() { thin } else { 0.0 },
    };
    (body, motion)
}
