//! The stage 0-1 rigid-body solver, on Rapier (Apache-2.0).
//!
//! Stage 0 shapes: box, sphere, capsule. Bodies: dynamic, kinematic (held
//! at its start pose, or following a [`KinematicTrack`] with the substeps
//! filled in), static. Rapier runs with `enhanced-determinism` and no
//! threads, bodies go in in `BodyId` order, and a snapshot is Rapier's whole
//! serialised world, so a restored run carries on exactly.

use rapier3d::math::{Matrix, Pose as RPose, Rotation, Vector};
use rapier3d::prelude::{
    Collider, ColliderBuilder, ColliderHandle, Group, InteractionGroups, InteractionTestMode,
    PairContacts, PhysicsWorld, RigidBodyBuilder, RigidBodyHandle, SharedShape,
};

use crate::error::{PhysicsError, Result};
use crate::forces::{ForceField, Probe, WAKE_ACCELERATION};
use crate::mpm_world::{Meeting, Mover, Pushed, find_supports};
use crate::rapier_bonds::{BondSlot, BondState, break_bonds, compounds, is_compound_bond};
use crate::rapier_joints::{
    JointSlot, WORLD_ANCHOR, break_overloaded, broken, insert_joints, rehang_joints,
};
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
    /// The fixed body joints to the world hang on, if any.
    anchor: Option<RigidBodyHandle>,
    /// Forces and goals (forces.rs).
    field: ForceField,
    substeps: u32,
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
        let alive = vec![true; bonds.len()];
        Ok(RapierSolver {
            world,
            bodies,
            joints,
            bonds,
            alive,
            anchor,
            field: ForceField::new(
                &setup.forces,
                &setup.goals,
                s.frame_rate.frame_seconds(),
                s.frame_start,
            ),
            substeps: s.substeps,
        })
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
                let linear = body.linvel() + body.angvel().cross(com - body.center_of_mass());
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

impl Solver for RapierSolver {
    fn name(&self) -> &'static str {
        "rapier"
    }

    fn step_frame(&mut self, frame: i32) -> Result<SolvedFrame> {
        for substep in 0..self.substeps {
            self.drive_kinematics(frame, substep);
            self.apply_forces(frame, substep);
            self.world.step();
            break_overloaded(&mut self.world, &self.joints);
            let split = break_bonds(
                &mut self.world,
                &mut self.bodies,
                &self.bonds,
                &mut self.alive,
            );
            if split {
                let bodies = &self.bodies;
                rehang_joints(&mut self.world, &mut self.joints, |id| {
                    let i = bodies.binary_search_by_key(&id, |s| s.id).ok()?;
                    Some(bodies[i].handle)
                });
            }
        }
        Ok(self.current(frame))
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

    fn snapshot(&self) -> Result<Vec<u8>> {
        postcard::to_stdvec(&(&self.world, self.bond_state()))
            .map_err(|e| PhysicsError::Solver(format!("snapshot: {e}")))
    }

    fn restore(&mut self, snapshot: &[u8]) -> Result<()> {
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
        // A joint may hang on another body than at the start (it followed
        // its piece off a compound).
        for (slot, (handle, body, anchor)) in self.joints.iter_mut().zip(bonds.joints) {
            slot.handle = handle;
            slot.body = body;
            slot.anchor = anchor;
        }
        self.world = world;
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
        .sleeping(desc.start_asleep && desc.kind == BodyKind::Dynamic);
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
