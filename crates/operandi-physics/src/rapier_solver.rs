//! The stage 0-1 rigid-body solver, on Rapier (Apache-2.0).
//!
//! Stage 0 shapes: box, sphere, capsule. Bodies: dynamic, kinematic (held
//! at its start pose, or following a [`KinematicTrack`] with the substeps
//! filled in), static. Rapier runs with `enhanced-determinism` and no
//! threads, bodies go in in `BodyId` order, and a snapshot is Rapier's whole
//! serialised world, so a restored run carries on exactly.

use rapier3d::math::{Matrix, Pose as RPose, Rotation, Vector};
use rapier3d::parry::bounding_volume::{Aabb, BoundingVolume};
use rapier3d::prelude::{
    ActiveHooks, Collider, ColliderBuilder, ColliderHandle, Group, InteractionGroups,
    InteractionTestMode, PairContacts, PhysicsWorld, RigidBodyBuilder, RigidBodyHandle,
    SharedShape,
};

use crate::clock::Clock;
use crate::error::{PhysicsError, Result};
use crate::forces::{ForceField, Probe, WAKE_ACCELERATION};
use crate::mpm_world::{Meeting, Mover, Pushed, find_supports};
use crate::rapier_bonds::{
    BondSlot, BondState, PieceLoad, break_bonds, compounds, is_compound_bond, motions_before,
    overloaded,
};
use crate::rapier_joints::{
    JointSlot, WORLD_ANCHOR, break_overloaded, broken, insert_joints, mass_ratio_factor,
    rehang_joints,
};
use crate::rapier_sleep::start_asleep;
use crate::results::{BodyState, Contact, FrameState};
use crate::setup::{
    BodyDesc, BodyId, BodyKind, ColliderDesc, ColliderShape, KinematicTrack, MassSpec, Pose,
    SimSetup, Vec3, Velocity,
};
use crate::shape_cache::ShapeCache;
use crate::solver::{SolvedFrame, Solver};

/// One body as the solver keeps it.
pub(crate) struct BodySlot {
    pub id: BodyId,
    /// Its Rapier body: its own, or a compound's (rapier_bonds.rs).
    pub handle: RigidBodyHandle,
    /// Its frame in that Rapier body (the identity for a body of its own).
    pub local: Pose,
    /// Its colliders.
    pub colliders: Vec<ColliderHandle>,
    /// Its centre of mass in its own frame.
    pub com: Vec3,
    /// The track it follows, if it is kinematic and animated.
    track: Option<KinematicTrack>,
}

pub struct RapierSolver {
    world: PhysicsWorld,
    /// In `BodyId` order.
    bodies: Vec<BodySlot>,
    /// Constraints, in id order (rapier_joints.rs), less compound bonds.
    joints: Vec<JointSlot>,
    /// The bonds inside compounds and which still hold (rapier_bonds.rs).
    bonds: Vec<BondSlot>,
    alive: Vec<bool>,
    /// Each piece's force-field impulse over the last substep, N·s, by
    /// body slot; empty when no bond holds.
    pushed: Vec<Vec3>,
    /// A liquid's lift through the frame (`Solver::read_lift`): per body
    /// slot, force and moment.
    lifts: Vec<(RigidBodyHandle, Vector, Vector)>,
    /// The fixed body joints to the world hang on, if any.
    anchor: Option<RigidBodyHandle>,
    /// Forces and goals (forces.rs).
    field: ForceField,
    /// Joints that follow other joints (joint_couple.rs).
    couplings: crate::joint_couple::Couplings,
    substeps: u32,
    /// Each body's mass setting, in `bodies` order, for a reshaped one.
    masses: Vec<MassSpec>,
    /// The bodies that change their shape (`BodyDesc::reshape`).
    reshaping: Vec<BodyId>,
    /// Simulated time: each frame's step length (slow motion).
    clock: Clock,
    /// Whether each body is dynamic in the setup, in `bodies` order: only
    /// those can be held (`Solver::set_active`).
    dynamic: Vec<bool>,
    /// The run's first frame: the step into the frame after it works its
    /// contacts out afresh (`step_frame`).
    frame_start: i32,
}

impl RapierSolver {
    /// Mesh shapes come from `shapes` when an earlier start built them;
    /// afterwards it holds exactly this setup's mesh shapes.
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Result<RapierSolver> {
        setup.validate()?;
        let setup = setup.clone().normalized();
        let s = &setup.settings;
        let mut world = PhysicsWorld::new();
        world.gravity = vector(s.gravity);
        world.integration_parameters.dt =
            (s.frame_rate.frame_seconds() / f64::from(s.substeps)) as f32;
        world.integration_parameters.num_solver_iterations = s.iterations as usize;

        let (bonds, roots) = compounds(&setup);
        let mut bodies: Vec<BodySlot> = Vec::with_capacity(setup.bodies.len());
        // Colliders are sorted by body, like the bodies: walk both at once.
        let mut colliders = setup.colliders.iter().peekable();
        for (i, desc) in setup.bodies.iter().enumerate() {
            // A compound's pieces ride on its lowest piece's body.
            let (handle, local) = if roots[i] == i {
                (world.insert_body(body_builder(desc)), Pose::IDENTITY)
            } else {
                let root = &setup.bodies[roots[i]];
                let local = rapier_pose(root.start_pose).inverse() * rapier_pose(desc.start_pose);
                (bodies[roots[i]].handle, our_pose(&local))
            };
            let mut own = Vec::new();
            while let Some(c) = colliders.next_if(|c| c.body == desc.id) {
                own.push(build_collider(c, shapes)?);
            }
            set_masses(&mut own, desc.mass);
            let com = piece_com(&own);
            let mut handles = Vec::with_capacity(own.len());
            for mut collider in own {
                let at = rapier_pose(local) * *collider.position();
                collider.set_position(at);
                collider.user_data = u128::from(desc.id.0);
                handles.push(world.insert_collider(collider, Some(handle)));
            }
            let track = setup
                .kinematic_tracks
                .iter()
                .find(|t| t.body == desc.id)
                .cloned();
            bodies.push(BodySlot {
                id: desc.id,
                handle,
                local,
                colliders: handles,
                com,
                track,
            });
        }
        for body in &bodies {
            if let Some(b) = world.bodies.get_mut(body.handle) {
                b.recompute_mass_properties_from_colliders(&world.colliders);
            }
        }
        thicken_meshes(&mut world);
        shapes.retain_only(setup.colliders.iter().map(|c| &c.shape));
        // A joint on a piece of a compound hangs on the compound's body.
        let handles: Vec<(BodyId, RigidBodyHandle, Pose)> = setup
            .bodies
            .iter()
            .zip(&bodies)
            .enumerate()
            .map(|(i, (desc, slot))| (desc.id, slot.handle, setup.bodies[roots[i]].start_pose))
            .collect();
        let same_body = |a: BodyId, b: Option<BodyId>| {
            let find = |id: BodyId| handles.binary_search_by_key(&id, |h| h.0).ok();
            b.and_then(find)
                .zip(find(a))
                .is_some_and(|(i, j)| handles[i].1 == handles[j].1)
        };
        let joint_descs: Vec<_> = setup
            .constraints
            .iter()
            .filter(|c| !is_compound_bond(c, &setup) && !same_body(c.body_a, c.body_b))
            .cloned()
            .collect();
        let (joints, anchor) = insert_joints(&mut world, &joint_descs, |id| {
            handles
                .binary_search_by_key(&id, |h| h.0)
                .ok()
                .map(|i| (handles[i].1, handles[i].2))
        });
        // A compound sleeps as its lowest piece says, as it is built.
        let sleepers: Vec<RigidBodyHandle> = (setup.bodies.iter().zip(&bodies).enumerate())
            .filter(|(i, (desc, _))| roots[*i] == *i && desc.start_asleep)
            .filter(|(_, (desc, _))| desc.kind == BodyKind::Dynamic)
            .map(|(_, (_, slot))| slot.handle)
            .collect();
        start_asleep(&mut world, &sleepers);
        let alive = vec![true; bonds.len()];
        Ok(RapierSolver {
            world,
            bodies,
            joints,
            bonds,
            alive,
            pushed: Vec::new(),
            lifts: Vec::new(),
            anchor,
            field: ForceField::new(&setup.forces, &setup.goals, &Clock::new(s)),
            couplings: crate::joint_couple::Couplings::new(&setup.constraints, &setup.bodies),
            substeps: s.substeps,
            masses: setup.bodies.iter().map(|b| b.mass).collect(),
            dynamic: (setup.bodies.iter())
                .map(|b| b.kind == BodyKind::Dynamic)
                .collect(),
            reshaping: (setup.bodies.iter())
                .filter(|b| b.reshape.is_some())
                .map(|b| b.id)
                .collect(),
            clock: Clock::new(s),
            frame_start: s.frame_start,
        })
    }

    /// The collider of a reshaping body takes the hull of `points`; the
    /// body's mass and centre follow.
    fn reshape_body(&mut self, body: BodyId, points: &[Vec3]) -> Result<()> {
        let fail = |why: &str| Err(PhysicsError::Solver(format!("body {}: {why}", body.0)));
        let Ok(i) = self.bodies.binary_search_by_key(&body, |b| b.id) else {
            return fail("isn't in the simulation");
        };
        let vectors: Vec<Vector> = points.iter().map(|&p| vector(p)).collect();
        let Some(shape) = SharedShape::convex_hull(&vectors) else {
            return fail("its new shape has no volume");
        };
        let slot = &self.bodies[i];
        let [handle] = slot.colliders[..] else {
            return fail("a body that changes its shape needs exactly one collider");
        };
        let mass = self.masses[i];
        let Some(mut collider) = self.world.colliders.get(handle).cloned() else {
            return fail("lost its collider");
        };
        collider.set_shape(shape);
        if collider.volume() <= MIN_VOLUME {
            return fail("its new shape has no volume");
        }
        set_masses(std::slice::from_mut(&mut collider), mass);
        self.bodies[i].com = piece_com(std::slice::from_ref(&collider));
        // A new collider in place of the old: Rapier keeps the old one's
        // contacts while the pose barely moves, whatever its shape.
        self.world.remove_collider(handle);
        let body_handle = self.bodies[i].handle;
        self.bodies[i].colliders = vec![self.world.insert_collider(collider, Some(body_handle))];
        if let Some(b) = self.world.bodies.get_mut(body_handle) {
            b.recompute_mass_properties_from_colliders(&self.world.colliders);
            // A body at rest is asleep: its new shape has to push.
            b.wake_up(true);
        }
        Ok(())
    }

    /// Sets the kinematic targets for one substep of the step to `frame`.
    fn drive_kinematics(&mut self, frame: i32, substep: u32) {
        let t = (substep + 1) as f32 / self.substeps as f32;
        for slot in &self.bodies {
            let Some(track) = &slot.track else { continue };
            let (Some(from), Some(to)) = (track.pose_at(frame - 1), track.pose_at(frame)) else {
                continue;
            };
            let mut target = rapier_pose(interpolate(from, to, t));
            if let Some(body) = self.world.bodies.get_mut(slot.handle) {
                // q and -q are the same turn, but Rapier reads the body's
                // speed from the quaternion between where it is and where
                // it goes next: on the far sign that is nearly a whole
                // turn in one substep, which flung whatever touched it at
                // tens of m/s (#866). Keep the target on the near sign.
                if body.position().rotation.dot(target.rotation) < 0.0 {
                    target.rotation = -target.rotation;
                }
                body.set_next_kinematic_position(target);
            }
        }
    }

    /// Changes the velocity of every body a force or goal reaches, for one
    /// substep of the step to `frame` (forces.rs).
    fn apply_forces(&mut self, frame: i32, substep: u32) {
        if self.field.is_empty() {
            return;
        }
        let h = self.world.integration_parameters.dt;
        let mut slots = Vec::new();
        let mut probes = Vec::new();
        for slot in &self.bodies {
            let Some(body) = self.world.bodies.get(slot.handle) else {
                continue;
            };
            // A compound is pushed once, as its lowest piece.
            if !body.is_dynamic() || body.user_data != u128::from(slot.id.0) {
                continue;
            }
            let q = body.position().rotation;
            slots.push(slot.handle);
            probes.push(Probe {
                id: slot.id,
                com: array(body.center_of_mass()),
                origin: array(body.position().translation),
                rotation: [q.x, q.y, q.z, q.w],
                linear: array(body.linvel()),
                angular: array(body.angvel()),
                mass: body.mass().max(f32::MIN_POSITIVE),
            });
        }
        let t = (substep + 1) as f32 / self.substeps as f32;
        self.pushed = self.piece_pushes(frame, t, h);
        let pushes = self.field.pushes(&probes, frame, t, h);
        for (handle, push) in slots.into_iter().zip(pushes) {
            let Some(body) = self.world.bodies.get_mut(handle) else {
                continue;
            };
            if push.is_zero() || (body.is_sleeping() && push.strength(h) < WAKE_ACCELERATION) {
                continue;
            }
            let linvel = body.linvel() + vector(push.linear);
            let angvel = body.angvel() + vector(push.angular);
            body.set_linvel(linvel, true);
            body.set_angvel(angvel, true);
            if push.torque != [0.0; 3] {
                body.apply_torque_impulse(vector(push.torque), true);
            }
        }
    }

    /// Gives the bodies a liquid lifts their lift for one substep.
    fn apply_lifts(&mut self) {
        let h = self.world.integration_parameters.dt;
        for &(handle, force, torque) in &self.lifts {
            if let Some(body) = self.world.bodies.get_mut(handle) {
                body.apply_impulse(force * h, true);
                body.apply_torque_impulse(torque * h, true);
            }
        }
    }

    /// Moves coupled joints on together for the coming substep
    /// (joint_couple.rs).
    fn apply_couplings(&mut self) {
        if self.couplings.is_empty() {
            return;
        }
        let h = self.world.integration_parameters.dt;
        let ids = self.couplings.bodies();
        let slots: Vec<Option<usize>> = (ids.iter())
            .map(|&id| self.bodies.binary_search_by_key(&id, |s| s.id).ok())
            .collect();
        let seen: Vec<_> = (slots.iter())
            .map(|slot| {
                let slot = &self.bodies[(*slot)?];
                let body = self.world.bodies.get(slot.handle)?;
                let piece = *body.position() * rapier_pose(slot.local);
                let mass = body.mass();
                let free = body.is_dynamic() && mass.is_finite() && mass > 0.0;
                let turn = Matrix::from_quat(body.position().rotation);
                let local = body
                    .mass_properties()
                    .local_mprops
                    .reconstruct_inertia_matrix();
                let inv_inertia = if free && local.determinant() > 0.0 {
                    turn * local.inverse() * turn.transpose()
                } else {
                    Matrix::ZERO
                };
                Some(crate::joint_couple::CoupledBody {
                    origin: piece.translation,
                    rotation: piece.rotation,
                    com: body.center_of_mass(),
                    linear: body.linvel(),
                    angular: body.angvel(),
                    inv_mass: if free { 1.0 / mass } else { 0.0 },
                    inv_inertia,
                })
            })
            .collect();
        let changes = self.couplings.velocity_changes(&seen, h);
        for (slot, (dv, dw)) in slots.into_iter().zip(changes) {
            let Some(slot) = slot else {
                continue;
            };
            let handle = self.bodies[slot].handle;
            let Some(body) = self.world.bodies.get_mut(handle) else {
                continue;
            };
            if !body.is_dynamic() || (dv == Vector::ZERO && dw == Vector::ZERO) {
                continue;
            }
            let (v, w) = (body.linvel() + dv, body.angvel() + dw);
            body.set_linvel(v, true);
            body.set_angvel(w, true);
        }
    }

    /// Every piece's own force-field impulse, N·s (a compound is pushed
    /// as a whole, so the bonds carry what its pieces' pushes differ by);
    /// empty when no bond holds.
    fn piece_pushes(&self, frame: i32, t: f32, h: f32) -> Vec<Vec3> {
        if !self.alive.iter().any(|&a| a) {
            return Vec::new();
        }
        let mut probes = Vec::with_capacity(self.bodies.len());
        let mut masses = Vec::with_capacity(self.bodies.len());
        for slot in &self.bodies {
            let Some(body) = self.world.bodies.get(slot.handle) else {
                return Vec::new();
            };
            let mass: f32 = (slot.colliders.iter())
                .filter_map(|&c| self.world.colliders.get(c))
                .map(|c| c.mass())
                .sum();
            let pose = *body.position() * rapier_pose(slot.local);
            let com = pose * vector(slot.com);
            let q = pose.rotation;
            probes.push(Probe {
                id: slot.id,
                com: array(com),
                origin: array(pose.translation),
                rotation: [q.x, q.y, q.z, q.w],
                linear: array(body.linvel()),
                angular: array(body.angvel()),
                mass: mass.max(f32::MIN_POSITIVE),
            });
            masses.push(mass);
        }
        (self.field.pushes(&probes, frame, t, h).iter())
            .zip(masses)
            .map(|(p, m)| p.linear.map(|v| v * m))
            .collect()
    }

    /// How fast the origin of an animated body went in the step to `frame`.
    /// What meets a body turns it about its origin (`FrameState`'s pose),
    /// but Rapier's own velocity is its centre of mass's: a tipping bucket
    /// whose origin is on its floor swept past the liquid in it.
    fn tracked_velocity(&self, track: &KinematicTrack, frame: i32) -> Vector {
        let seconds = self.clock.step_seconds(frame) as f32;
        match (track.pose_at(frame - 1), track.pose_at(frame)) {
            (Some(from), Some(to)) if seconds > 0.0 => {
                (vector(to.position) - vector(from.position)) / seconds
            }
            _ => Vector::ZERO,
        }
    }

    fn frame_state(&self, frame: i32) -> FrameState {
        let bodies = self
            .bodies
            .iter()
            .filter_map(|slot| {
                let body = self.world.bodies.get(slot.handle)?;
                let pose = *body.position() * rapier_pose(slot.local);
                // A piece of a compound moves as its own centre of mass does.
                let com = pose.transform_point(vector(slot.com));
                let linear = match &slot.track {
                    Some(track) => self.tracked_velocity(track, frame),
                    None => body.linvel() + body.angvel().cross(com - body.center_of_mass()),
                };
                Some(BodyState {
                    id: slot.id,
                    pose: our_pose(&pose),
                    velocity: Velocity {
                        linear: array(linear),
                        angular: array(body.angvel()),
                    },
                    asleep: body.is_sleeping(),
                })
            })
            .collect();
        FrameState {
            frame,
            bodies,
            broken: self.broken(),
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

    /// The deepest point of every touching pair, sorted by body pair.
    fn contacts(&self) -> Vec<Contact> {
        let mut contacts = Vec::new();
        for pair in self.world.contact_pairs() {
            if !matches!(pair.contacts, PairContacts::Rigid(_)) || !pair.has_any_active_contact() {
                continue;
            }
            let (Some(c1), Some(c2)) = (
                self.world.colliders.get(pair.collider1),
                self.world.colliders.get(pair.collider2),
            ) else {
                continue;
            };
            // Every collider carries its body's id (a compound's pieces too).
            let (b1, b2) = (BodyId(c1.user_data as u64), BodyId(c2.user_data as u64));
            let Some((manifold, contact)) = pair.find_deepest_contact() else {
                continue;
            };
            let point = c1.position().transform_point(contact.local_p1);
            let mut normal = array(manifold.data.normal);
            let mut bodies = [b1, b2];
            if b2 < b1 {
                bodies.swap(0, 1);
                normal = normal.map(|n| -n);
            }
            contacts.push(Contact {
                bodies,
                point: array(point),
                normal,
                impulse: pair.total_impulse_magnitude(),
            });
        }
        contacts.sort_by_key(|c| c.bodies);
        contacts
    }

    /// Every point where two colliders touch.
    fn meetings(&self) -> Vec<Meeting> {
        let mut out = Vec::new();
        for pair in self.world.contact_pairs() {
            if !matches!(pair.contacts, PairContacts::Rigid(_)) || !pair.has_any_active_contact() {
                continue;
            }
            let (Some(c1), Some(c2)) = (
                self.world.colliders.get(pair.collider1),
                self.world.colliders.get(pair.collider2),
            ) else {
                continue;
            };
            for manifold in pair.manifolds() {
                out.extend(manifold.points.iter().map(|p| Meeting {
                    bodies: [BodyId(c1.user_data as u64), BodyId(c2.user_data as u64)],
                    points: [
                        c1.position().transform_point(p.local_p1),
                        c2.position().transform_point(p.local_p2),
                    ],
                    normal: manifold.data.normal,
                    force: p.data.impulse / self.world.integration_parameters.dt,
                    friction: 0.5 * (c1.friction() + c2.friction()),
                }));
            }
        }
        out.sort_by_key(|m| m.bodies);
        out
    }

    /// Broken joints and bonds, in id order.
    fn broken(&self) -> Vec<crate::constraint::ConstraintId> {
        let mut ids = broken(&self.world, &self.joints);
        let bonds = self.bonds.iter().zip(&self.alive).filter(|(_, a)| !**a);
        ids.extend(bonds.map(|(b, _)| b.id));
        ids.sort();
        ids
    }

    /// The state of the bonds, for a snapshot.
    fn bond_state(&self) -> BondState {
        BondState {
            pieces: self
                .bodies
                .iter()
                .map(|s| (s.handle, s.local, s.colliders.clone()))
                .collect(),
            alive: self.alive.clone(),
            joints: (self.joints.iter())
                .map(|j| (j.handle, j.body, j.anchor))
                .collect(),
        }
    }
}

impl RapierSolver {
    /// Whether a bond that can break still holds.
    fn bonds_hold(&self) -> bool {
        (self.bonds.iter().zip(&self.alive)).any(|(b, &a)| a && b.break_force.is_finite())
    }

    /// What breaking bonds needs to know of the pieces after a substep
    /// that started as `before`.
    fn piece_load(&self, before: Vec<crate::rapier_bonds::Motion>) -> PieceLoad {
        let masses = (self.bodies.iter())
            .map(|slot| {
                (slot.colliders.iter())
                    .filter_map(|&c| self.world.colliders.get(c))
                    .map(|c| c.mass())
                    .sum()
            })
            .collect();
        let mut anchored = vec![false; self.bodies.len()];
        let index = |id| {
            self.bodies
                .binary_search_by_key(&id, |s: &BodySlot| s.id)
                .ok()
        };
        let held = |id: Option<BodyId>| id.and_then(index).is_none_or(|i| !self.dynamic[i]);
        for joint in &self.joints {
            if self.world.impulse_joints.get(joint.handle).is_none() {
                continue;
            }
            for (piece, other) in [
                (Some(joint.body_a), joint.body_b),
                (joint.body_b, Some(joint.body_a)),
            ] {
                if let Some(i) = piece.and_then(index)
                    && self.dynamic[i]
                    && held(other)
                {
                    anchored[i] = true;
                }
            }
        }
        let mut pushed = self.pushed.clone();
        pushed.resize(self.bodies.len(), [0.0; 3]);
        PieceLoad {
            masses,
            pushed,
            anchored,
            before,
        }
    }

    /// One substep of a world whose bonds can break. When a hit
    /// overloads bonds, only the worst of them ([`FIRST_BREAK_SHARE`])
    /// break, and the substep is taken again from its start with them
    /// broken, up to [`MAX_RESTEPS`] times: the pieces that came loose
    /// take the hit, and only what they pass on loads the rest. Taken
    /// once, a hit stopped against the whole rigid compound broke bonds
    /// far from it and bounced off a wall it should go through.
    fn step_breaking(&mut self, frame: i32, substep: u32) {
        let start = self.rewind_point();
        for attempt in 0..=MAX_RESTEPS {
            let before = motions_before(&self.world, &self.bodies);
            self.world.step();
            let load = self.piece_load(before);
            let over = overloaded(&self.world, &self.bodies, &self.bonds, &self.alive, &load);
            let last = attempt == MAX_RESTEPS;
            // Joints break only by the substep that stays: one taken again
            // may no longer load them.
            if over.is_empty() || last {
                break_overloaded(&mut self.world, &self.joints);
            }
            if over.is_empty() {
                return;
            }
            let worst = over.iter().map(|&(_, r)| r).fold(0.0, f32::max);
            let which = (over.iter())
                .filter(|&&(_, r)| last || r >= FIRST_BREAK_SHARE * worst)
                .map(|&(k, _)| k);
            if !last {
                self.rewind(&start);
            }
            let (world, bodies) = (&mut self.world, &mut self.bodies);
            break_bonds(world, bodies, &self.bonds, &mut self.alive, which);
            let bodies = &self.bodies;
            rehang_joints(&mut self.world, &mut self.joints, |id| {
                let i = bodies.binary_search_by_key(&id, |s| s.id).ok()?;
                Some(bodies[i].handle)
            });
            if last {
                return;
            }
            self.drive_kinematics(frame, substep);
        }
    }

    /// Every body's pose and velocity, to take a substep again from.
    fn rewind_point(&self) -> Vec<(RigidBodyHandle, RPose, Vector, Vector)> {
        (self.world.bodies.iter())
            .map(|(h, b)| (h, *b.position(), b.linvel(), b.angvel()))
            .collect()
    }

    /// Puts every body back where [`Self::rewind_point`] found it.
    fn rewind(&mut self, start: &[(RigidBodyHandle, RPose, Vector, Vector)]) {
        for &(handle, pose, linear, angular) in start {
            if let Some(body) = self.world.bodies.get_mut(handle) {
                body.set_position(pose, false);
                body.set_linvel(linear, false);
                body.set_angvel(angular, false);
            }
        }
    }

    /// The substeps the next step to `frame` would take.
    #[cfg(test)]
    pub(crate) fn frame_substeps(&self, frame: i32) -> u32 {
        let seconds = self.clock.step_seconds(frame) as f32;
        let held = self.substeps * mass_ratio_factor(&self.world, &self.joints);
        fast_body_substeps(&self.world, &self.bodies, seconds, held)
    }

    /// Steps `self.substeps` substeps of the current step length to `frame`.
    fn step_substeps(&mut self, frame: i32) -> Result<SolvedFrame> {
        // Rapier keeps a pair's contacts while the pair has moved less than
        // its recycle distance (5 cm at its default scale). A pair whose
        // first contacts came out empty (a vertex exactly on a face, as a
        // round body placed exactly on the floor starts) so kept none for
        // that whole way: the body sank in, or fell through a thin floor.
        // The first frame works its contacts out afresh every substep.
        self.world.integration_parameters.contact_recycling = frame > self.frame_start + 1;
        for substep in 0..self.substeps {
            self.drive_kinematics(frame, substep);
            self.apply_forces(frame, substep);
            self.apply_lifts();
            self.apply_couplings();
            if self.bonds_hold() {
                self.step_breaking(frame, substep);
            } else {
                self.world.step();
                break_overloaded(&mut self.world, &self.joints);
            }
        }
        Ok(self.current(frame))
    }
}

/// How often a substep is taken again after bonds break (rapier_solver
/// `step_breaking`); the last time, every overloaded bond breaks.
const MAX_RESTEPS: u32 = 16;
/// Each time, the bonds loaded at least this share as far past their
/// break force as the worst one break.
const FIRST_BREAK_SHARE: f32 = 0.5;

/// The most substeps a frame may take for fast bodies, as a multiple of
/// the setup's substeps: past it a fast body may still step through.
const MAX_FAST_SUBSTEP_FACTOR: u32 = 64;
/// A body is fast when it moves more than this share of its thinnest
/// extent (half size, as Parry gives it) in a substep: Rapier's own test.
const FAST_BODY_SHARE: f32 = 0.5;
/// Two moving bodies may close in on each other at most this share of
/// their thinnest half sizes together in one substep: short of their
/// middles passing (1), with some room. At Rapier's 0.5 a 5 cm piece
/// falling at 1.6 m/s onto still rollers (a mesh, no thickness) already
/// took more substeps, and the extra substeps cracked the bonds of a
/// block the rollers should hold.
const CLOSING_SHARE: f32 = 0.75;

/// The substeps for a frame of `frame_seconds`: the setup's `set`, or
/// more when two moving bodies (dynamic or kinematic) whose paths meet in
/// the frame would close in on each other in a substep further than half
/// their thinnest half sizes together. A mesh counts as no thickness, so
/// a fast body near a moving mesh is held to its own half size.
///
/// Rapier's own continuous collision detection sweeps a fast body against
/// the fixed bodies, and a body marked as a bullet also against moving
/// ones, but never a bullet against another bullet: two kernels flying at
/// each other would still pass through each other. Shorter substeps catch
/// that, and they are only taken in a frame where it can happen, so slow
/// scenes step exactly as before. Worked out from the bodies at the
/// frame's start, so a resumed run takes the same substeps as a straight
/// one. Gravity's gain over the frame is left out: counting it, bodies
/// resting on a support (still, but pulled down) passed for fast, and a
/// still pile took extra substeps that cracked its bonds.
fn fast_body_substeps(
    world: &PhysicsWorld,
    bodies: &[BodySlot],
    frame_seconds: f32,
    set: u32,
) -> u32 {
    // Each moving body: its handle, its swept box over the frame, its
    // fastest point's speed and its thinnest extent.
    let mut moving = Vec::new();
    for slot in bodies {
        let Some(body) = world.bodies.get(slot.handle) else {
            continue;
        };
        if body.is_fixed() || body.is_sleeping() {
            continue;
        }
        // A compound's pieces share one body: count it once.
        if moving.iter().any(|m: &Moving| m.handle == slot.handle) {
            continue;
        }
        let extent = body.mass_properties().max_extent();
        let spin = body.angvel().length() * extent;
        let speed = body.linvel().length() + spin;
        let mut thickness = f32::MAX;
        let mut swept: Option<Aabb> = None;
        for &c in body.colliders() {
            let Some(collider) = world.colliders.get(c) else {
                continue;
            };
            thickness = thickness.min(collider.shape().ccd_thickness());
            let aabb = collider.compute_aabb();
            swept = Some(swept.map_or(aabb, |s| s.merged(&aabb)));
        }
        let Some(swept) = swept else { continue };
        moving.push(Moving {
            handle: slot.handle,
            swept: swept.loosened(speed * frame_seconds),
            speed,
            linvel: body.linvel(),
            spin,
            thickness,
        });
    }
    // Only a body that is fast on its own (Rapier's test) can need more: pairs of slow
    // bodies are never looked at, so many resting bodies cost little.
    let step = frame_seconds / set as f32;
    let fast = moving
        .iter()
        .enumerate()
        .filter(|(_, m)| m.speed * step > FAST_BODY_SHARE * m.thickness);
    let mut needed = set;
    for (i, a) in fast {
        for (j, b) in moving.iter().enumerate() {
            if i == j {
                continue;
            }
            // How fast they can close in: their relative velocity and both
            // spins. (Not their speeds added up: the pieces of a bonded
            // block falling together aren't closing in at all.)
            let closing = ((a.linvel - b.linvel).length() + a.spin + b.spin) * frame_seconds;
            // Most of the thinnest half size of each, together: further
            // than their sum in one substep and the two may be found past
            // each other's middles, or not overlapping at all.
            let depth = CLOSING_SHARE * (a.thickness + b.thickness);
            if depth <= 0.0 || closing <= depth * set as f32 || !a.swept.intersects(&b.swept) {
                continue;
            }
            let want = (closing / depth).ceil();
            needed = needed.max(want.min(u32::MAX as f32) as u32);
        }
    }
    needed.min(set.saturating_mul(MAX_FAST_SUBSTEP_FACTOR))
}

/// A mesh collider left at margin 0 keeps bodies this share of the
/// thinnest dynamic shape's half size off its triangles.
const MESH_SKIN_SHARE: f32 = 1.5;

/// The automatic margin of a mesh is at most this, m: what a body rests
/// above a mesh floor with nothing on it.
const MAX_MESH_SKIN: f32 = 0.004;

/// Gives every mesh collider left at margin 0 a margin: one and a half
/// times the half size of the thinnest dynamic shape in the scene, at
/// most [`MAX_MESH_SKIN`].
///
/// A mesh has no thickness. A body pressed into it past its own middle
/// (a small stone under a pile on a drum's wall) finds the far side
/// nearer, and the contact pushes it on through. In a drum of 400 stones
/// from 1 to 6 cm turning at 20 rpm, 15 small ones went through the
/// wall in 2 s, at any substep or iteration count. Rapier's contact skin
/// keeps bodies the margin off the triangles, so a body has to sink in
/// more than its whole half size again before it can cross: none
/// crossed in 6 s. Four 1 cm pebbles under a 35 kg plate went
/// through a mesh floor within a second; now they rest 2 mm above it.
/// A body rests up to the margin above a mesh (less under load), so the
/// margin stays small: under the smallest body's size, and 4 mm at most.
/// A margin set on the collider is kept as it is.
fn thicken_meshes(world: &mut PhysicsWorld) {
    let dynamic = |c: &Collider| {
        c.parent()
            .and_then(|b| world.bodies.get(b))
            .is_some_and(|b| b.is_dynamic())
    };
    let thinnest = (world.colliders.iter())
        .filter(|(_, c)| dynamic(c) && c.shape().as_composite_shape().is_none())
        .map(|(_, c)| c.shape().ccd_thickness())
        .fold(f32::MAX, f32::min);
    if thinnest == f32::MAX {
        return;
    }
    let skin = (MESH_SKIN_SHARE * thinnest).min(MAX_MESH_SKIN);
    for (_, collider) in world.colliders.iter_mut() {
        if collider.shape().as_trimesh().is_some() && collider.contact_skin() == 0.0 {
            collider.set_contact_skin(skin);
        }
    }
}

/// One moving body, for [`fast_body_substeps`].
struct Moving {
    handle: RigidBodyHandle,
    swept: Aabb,
    speed: f32,
    linvel: Vector,
    /// Its fastest point's speed from turning.
    spin: f32,
    thickness: f32,
}

impl Solver for RapierSolver {
    fn name(&self) -> &'static str {
        "rapier"
    }

    fn step_frame(&mut self, frame: i32) -> Result<SolvedFrame> {
        let frame_seconds = self.clock.step_seconds(frame);
        let set = self.substeps;
        // For this frame only: more substeps for joints between very
        // different masses (rapier_joints.rs `mass_ratio_factor`), and when
        // fast bodies would otherwise step through each other
        // (`fast_body_substeps`).
        let held = set * mass_ratio_factor(&self.world, &self.joints);
        self.substeps = fast_body_substeps(&self.world, &self.bodies, frame_seconds as f32, held);
        self.world.integration_parameters.dt = (frame_seconds / f64::from(self.substeps)) as f32;
        let stepped = self.step_substeps(frame);
        self.substeps = set;
        stepped
    }

    fn movers(&self) -> Vec<Mover> {
        let mut movers: Vec<(RigidBodyHandle, Mover)> = Vec::new();
        let mut at = std::collections::HashMap::new();
        for slot in &self.bodies {
            if let Some(&i) = at.get(&slot.handle) {
                let (_, mover): &mut (_, Mover) = &mut movers[i];
                mover.members.push(slot.id);
                continue;
            }
            let Some(body) = self.world.bodies.get(slot.handle) else {
                continue;
            };
            let mass = body.mass();
            if !body.is_dynamic() || !(mass.is_finite() && mass > 0.0) {
                continue;
            }
            let turn = Matrix::from_quat(body.position().rotation);
            let local = body
                .mass_properties()
                .local_mprops
                .reconstruct_inertia_matrix();
            let com = body.center_of_mass();
            let piece = *body.position() * rapier_pose(slot.local);
            at.insert(slot.handle, movers.len());
            let mover = Mover {
                members: vec![slot.id],
                mass,
                com,
                arm: piece.transform_point(vector(slot.com)) - com,
                inertia: turn * local * turn.transpose(),
                linear: body.linvel(),
                angular: body.angvel(),
                asleep: body.is_sleeping(),
                // Rapier moves bodies in small steps, one per iteration.
                supports: Vec::new(),
                steps: self.substeps
                    * self.world.integration_parameters.num_solver_iterations as u32,
            };
            movers.push((slot.handle, mover));
        }
        let mut movers: Vec<Mover> = movers.into_iter().map(|(_, m)| m).collect();
        find_supports(&mut movers, self.meetings().into_iter());
        movers
    }

    fn push(&mut self, pushes: &[Pushed]) {
        for p in pushes {
            let Ok(i) = self.bodies.binary_search_by_key(&p.body, |s| s.id) else {
                continue;
            };
            let Some(body) = self.world.bodies.get_mut(self.bodies[i].handle) else {
                continue;
            };
            let pose = p.moved(body.center_of_mass(), *body.position());
            let (linear, angular) = (body.linvel() + p.linear, body.angvel() + p.angular);
            body.set_position(pose, true);
            body.set_linvel(linear, true);
            body.set_angvel(angular, true);
        }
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
        for slot in &self.bodies {
            let Some(body) = self.world.bodies.get(slot.handle) else {
                continue;
            };
            // As the forces see bodies: a compound as its lowest piece.
            if !body.is_dynamic() || body.user_data != u128::from(slot.id.0) {
                continue;
            }
            let com = body.center_of_mass();
            // How far the body reaches from its centre of mass.
            let reach = (body.colliders().iter())
                .filter_map(|&h| self.world.colliders.get(h))
                .map(|c| {
                    let aabb = c.compute_aabb();
                    aabb.half_extents().length() + (aabb.center() - com).length()
                })
                .fold(0.0f32, f32::max);
            for &(force, domain) in &flows {
                if let Some(a) = air(domain, array(com), reach) {
                    table.push(((force, slot.id), a));
                }
            }
        }
        self.field.set_body_air(table);
    }

    fn read_lift(&mut self, lifts: &[(BodyId, Vec3, Vec3)]) {
        self.lifts = (lifts.iter())
            .filter_map(|&(id, force, torque)| {
                let i = self.bodies.binary_search_by_key(&id, |s| s.id).ok()?;
                let handle = self.bodies[i].handle;
                let dynamic = self.world.bodies.get(handle)?.is_dynamic();
                dynamic.then(|| (handle, vector(force), vector(torque)))
            })
            .collect();
    }

    fn snapshot(&self) -> Result<Vec<u8>> {
        let mut bytes = postcard::to_stdvec(&(&self.world, self.bond_state()))
            .map_err(|e| PhysicsError::Solver(format!("snapshot: {e}")))?;
        self.couplings.seal(&mut bytes)?;
        Ok(bytes)
    }

    fn reshape(&mut self, body: BodyId, points: &[Vec3]) -> Result<()> {
        self.reshape_body(body, points)
    }

    fn set_constraint(
        &mut self,
        desc: &crate::constraint::ConstraintDesc,
        enabled: bool,
        wake: bool,
    ) {
        let Ok(i) = self.joints.binary_search_by_key(&desc.id, |s| s.id) else {
            return;
        };
        crate::rapier_joints::reset_joint(
            &mut self.world,
            &mut self.joints[i],
            desc,
            enabled,
            wake,
        );
    }

    fn set_force_values(&mut self, ids: &[BodyId], values: &crate::values::Values) {
        self.field.set_body_values(ids, values);
    }

    fn set_active(&mut self, body: BodyId, active: bool) {
        let Ok(i) = self.bodies.binary_search_by_key(&body, |s| s.id) else {
            return;
        };
        let handle = self.bodies[i].handle;
        let Some(b) = self.world.bodies.get_mut(handle) else {
            return;
        };
        let held = !b.is_dynamic();
        if !self.dynamic[i] || held != active {
            return;
        }
        if active {
            b.set_body_type(rapier3d::prelude::RigidBodyType::Dynamic, true);
        } else {
            let at = *b.position();
            b.set_body_type(
                rapier3d::prelude::RigidBodyType::KinematicPositionBased,
                true,
            );
            b.set_linvel(Vector::ZERO, false);
            b.set_angvel(Vector::ZERO, false);
            b.set_next_kinematic_position(at);
        }
    }

    fn restore(&mut self, snapshot: &[u8]) -> Result<()> {
        let mut couplings = self.couplings.clone();
        let snapshot = couplings.unseal(snapshot)?;
        let (world, bonds): (PhysicsWorld, BondState) = postcard::from_bytes(snapshot)
            .map_err(|e| PhysicsError::Solver(format!("restore: {e}")))?;
        let other = || {
            Err(PhysicsError::Solver(
                "restore: the snapshot is of other bodies".into(),
            ))
        };
        if bonds.pieces.len() != self.bodies.len()
            || bonds.alive.len() != self.bonds.len()
            || bonds.joints.len() != self.joints.len()
        {
            return other();
        }
        // Every piece's colliders carry its id; every body is there.
        let same_bodies = self.bodies.iter().zip(&bonds.pieces).all(|(slot, piece)| {
            world.bodies.contains(piece.0)
                && piece.2.iter().all(|&c| {
                    world
                        .colliders
                        .get(c)
                        .is_some_and(|c| c.user_data == u128::from(slot.id.0))
                })
        });
        let same_anchor = self.anchor.is_none_or(|a| {
            world
                .bodies
                .get(a)
                .is_some_and(|b| b.user_data == WORLD_ANCHOR)
        });
        let mut handles: Vec<RigidBodyHandle> = bonds.pieces.iter().map(|p| p.0).collect();
        handles.sort_by_key(|h| h.into_raw_parts());
        handles.dedup();
        let count = handles.len() + usize::from(self.anchor.is_some());
        if !same_bodies || !same_anchor || world.bodies.len() != count {
            return other();
        }
        for (slot, (handle, local, colliders)) in self.bodies.iter_mut().zip(bonds.pieces) {
            slot.handle = handle;
            slot.local = local;
            slot.colliders = colliders;
        }
        self.alive = bonds.alive;
        // A reshaped body's collider is the one of the snapshot: its centre
        // of mass goes with it (a body of its own: the collider sits at its
        // offset, as when it was built).
        let reshaped = |s: &&mut BodySlot| self.reshaping.contains(&s.id);
        for slot in self.bodies.iter_mut().filter(reshaped) {
            let own: Vec<Collider> = (slot.colliders.iter())
                .filter_map(|&c| world.colliders.get(c).cloned())
                .collect();
            slot.com = piece_com(&own);
        }
        // A joint may hang on another body than at the start (it followed
        // its piece off a compound).
        for (slot, (handle, body, anchor)) in self.joints.iter_mut().zip(bonds.joints) {
            slot.handle = handle;
            slot.body = body;
            slot.anchor = anchor;
        }
        self.world = world;
        self.couplings = couplings;
        Ok(())
    }
}

/// A body's centre of mass in its own frame, from its colliders (each at
/// its offset); the origin when they have no mass.
fn piece_com(colliders: &[Collider]) -> Vec3 {
    let mut mass = 0.0;
    let mut sum = Vector::ZERO;
    for c in colliders {
        let props = c.mass_properties();
        let m = props.mass();
        mass += m;
        sum += c.position().transform_point(props.local_com) * m;
    }
    if mass > 0.0 {
        array(sum / mass)
    } else {
        [0.0; 3]
    }
}

fn body_builder(desc: &BodyDesc) -> RigidBodyBuilder {
    let builder = match desc.kind {
        BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
        BodyKind::Kinematic => RigidBodyBuilder::kinematic_position_based(),
        BodyKind::Static => RigidBodyBuilder::fixed(),
    };
    let builder = builder
        .pose(rapier_pose(desc.start_pose))
        .user_data(u128::from(desc.id.0))
        .can_sleep(desc.may_sleep)
        .linear_damping(desc.linear_damping.max(0.0))
        .angular_damping(desc.angular_damping.max(0.0))
        .gravity_scale(desc.gravity_scale);
    if desc.kind == BodyKind::Dynamic {
        builder
            .linvel(vector(desc.start_velocity.linear))
            .angvel(vector(desc.start_velocity.angular))
    } else {
        builder
    }
}

/// Smaller than this a hull or decomposition counts as flat, m³.
pub(crate) const MIN_VOLUME: f32 = 1.0e-9;

/// One collider with its shape and material; its mass comes after.
fn build_collider(desc: &ColliderDesc, shapes: &mut ShapeCache) -> Result<Collider> {
    let no_volume = || {
        PhysicsError::InvalidSetup(format!(
            "a collider of body {} has no volume (its points lie in a plane or a line)",
            desc.body.0
        ))
    };
    let shape = shapes
        .get_or_build(&desc.shape, || shared_shape(&desc.shape))
        .ok_or_else(no_volume)?;
    let builder = ColliderBuilder::new(shape);
    let groups = InteractionGroups::new(
        Group::from_bits_retain(desc.group.member),
        Group::from_bits_retain(desc.group.filter),
        InteractionTestMode::And,
    );
    // Rapier keeps a pair's contacts while the two have moved less than
    // its recycle distance (5 cm). A mesh is many triangles: in those 5 cm
    // a body reaches triangles the kept contacts don't hold, so it fell
    // through a turning drum (359 of 400 stones in a second). Pairs with
    // hooks are never recycled; the hook itself does nothing.
    let builder = if desc.shape.is_composite() {
        builder.active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS)
    } else {
        builder
    };
    let collider = builder
        .position(rapier_pose(desc.offset))
        .friction(desc.friction)
        .restitution(desc.restitution)
        .contact_skin(desc.margin)
        .collision_groups(groups)
        .build();
    // Parry builds flat hulls too; as a body they'd have no mass.
    let needs_volume = !desc.shape.needs_unmoved_body();
    if needs_volume && collider.volume() <= MIN_VOLUME {
        return Err(no_volume());
    }
    Ok(collider)
}

/// `None` when a hull or mesh can't be built from the points.
pub(crate) fn shared_shape(shape: &ColliderShape) -> Option<SharedShape> {
    let vectors = |points: &[Vec3]| points.iter().map(|&p| vector(p)).collect::<Vec<_>>();
    match shape {
        ColliderShape::Box { half_extents: h } => Some(SharedShape::cuboid(h[0], h[1], h[2])),
        ColliderShape::Sphere { radius } => Some(SharedShape::ball(*radius)),
        ColliderShape::Capsule {
            half_height,
            radius,
        } => Some(SharedShape::capsule_y(*half_height, *radius)),
        ColliderShape::ConvexHull { points } => SharedShape::convex_hull(&vectors(points)),
        ColliderShape::TriMesh { points, triangles } => {
            SharedShape::trimesh(vectors(points), triangles.clone()).ok()
        }
        ColliderShape::ConvexDecomposition { points, triangles } => Some(
            SharedShape::convex_decomposition(&vectors(points), triangles),
        ),
    }
}

/// Density on every collider, or the body's mass shared by volume.
fn set_masses(colliders: &mut [Collider], mass: MassSpec) {
    match mass {
        MassSpec::Density(density) => colliders.iter_mut().for_each(|c| c.set_density(density)),
        MassSpec::Mass(total) => {
            let volume: f32 = colliders.iter().map(Collider::volume).sum();
            let count = colliders.len() as f32;
            for c in colliders.iter_mut() {
                // A body of flat shapes only (no volume) shares evenly.
                let share = if volume > 0.0 {
                    c.volume() / volume
                } else {
                    1.0 / count
                };
                c.set_mass(total * share);
            }
        }
    }
}

/// Linear between two poses for the position, shortest arc for the rotation.
fn interpolate(from: Pose, to: Pose, t: f32) -> Pose {
    let a = rapier_pose(from);
    let b = rapier_pose(to);
    our_pose(&RPose::from_parts(
        a.translation.lerp(b.translation, t),
        a.rotation.slerp(b.rotation, t),
    ))
}

fn vector(v: Vec3) -> Vector {
    Vector::new(v[0], v[1], v[2])
}

fn array(v: Vector) -> Vec3 {
    [v.x, v.y, v.z]
}

pub(crate) fn rapier_pose(pose: Pose) -> RPose {
    let [x, y, z, w] = pose.rotation;
    RPose::from_parts(
        vector(pose.position),
        Rotation::from_xyzw(x, y, z, w).normalize(),
    )
}

fn our_pose(pose: &RPose) -> Pose {
    let q = pose.rotation;
    Pose {
        position: array(pose.translation),
        rotation: [q.x, q.y, q.z, q.w],
    }
}
