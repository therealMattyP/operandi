//! Constraints on the Rapier solver (stage 2): each one is a Rapier
//! impulse joint with its frame set on both bodies. A joint to the world
//! hangs on one fixed body without colliders that only joints use.
//!
//! Rapier has no break force of its own: after every substep the joint's
//! impulses (one per held axis) are turned into a force and a torque, and
//! a joint past its limits is taken out of the world for good. The world
//! is the whole snapshot, so which joints are broken restores with it.

use rapier3d::math::Vector;
use rapier3d::prelude::{
    GenericJoint, GenericJointBuilder, ImpulseJointHandle, JointAxesMask, JointAxis, MotorModel,
    PhysicsWorld, RigidBodyBuilder, RigidBodyHandle,
};

use crate::constraint::{ConstraintDesc, ConstraintId, ConstraintKind, Motor};
use crate::joint_axes::{AXIS_COUNT, AxisDrive, JointAxes, all_locked};
use crate::rapier_solver::rapier_pose;
use crate::setup::{BodyId, Pose};

/// The world anchor's `user_data`: no body id is this.
pub(crate) const WORLD_ANCHOR: u128 = u128::MAX;

/// A motor holds its speed this hard (N·s/m or N·m·s/rad); its
/// `max_force` is what really limits it.
const MOTOR_DAMPING: f32 = 1.0e6;

/// One constraint as the Rapier solver keeps it.
#[derive(Clone, Debug)]
pub(crate) struct JointSlot {
    pub id: ConstraintId,
    /// The bodies the constraint names: a joint follows a piece that
    /// breaks off its compound onto a body of its own ([`rehang_joints`]).
    pub body_a: BodyId,
    pub body_b: Option<BodyId>,
    pub handle: ImpulseJointHandle,
    /// Body A (Rapier's second body) and the joint's anchor on it.
    pub body: RigidBodyHandle,
    pub anchor: Vector,
    /// Force (N) and torque (N·m) past which it breaks.
    pub break_force: f32,
    pub break_torque: f32,
    /// A fixed joint or a bond: it holds all six axes, and shares its
    /// load with the others like it on the same two bodies.
    pub locked: bool,
}

/// Adds every constraint to `world`; `body` finds a body's handle and
/// start pose. Returns the slots in constraint order and the world
/// anchor, if a constraint needed one.
pub(crate) fn insert_joints(
    world: &mut PhysicsWorld,
    constraints: &[ConstraintDesc],
    body: impl Fn(BodyId) -> Option<(RigidBodyHandle, Pose)>,
) -> (Vec<JointSlot>, Option<RigidBodyHandle>) {
    let mut anchor = None;
    let mut slots = Vec::with_capacity(constraints.len());
    for c in constraints {
        // Validated: body A is in the setup, and so is B when named.
        let Some((handle_a, pose_a)) = body(c.body_a) else {
            continue;
        };
        let (handle_b, pose_b) = match c.body_b.and_then(&body) {
            Some(b) => b,
            None => {
                let handle = *anchor.get_or_insert_with(|| {
                    world.insert_body(RigidBodyBuilder::fixed().user_data(WORLD_ANCHOR))
                });
                (handle, Pose::IDENTITY)
            }
        };
        // Rapier moves its second body against its first: A against B.
        let joint = generic_joint(c, pose_a, pose_b);
        let handle = world.insert_impulse_joint(handle_b, handle_a, joint);
        let (break_force, break_torque) = c.break_limits();
        let anchor = rapier_pose(pose_a).inverse() * rapier_pose(c.frame);
        slots.push(JointSlot {
            id: c.id,
            body_a: c.body_a,
            body_b: c.body_b,
            handle,
            body: handle_a,
            anchor: anchor.translation,
            break_force,
            break_torque,
            locked: holds_all(&c.kind),
        });
    }
    (slots, anchor)
}

/// Whether a joint of `kind` holds all six axes.
fn holds_all(kind: &ConstraintKind) -> bool {
    match kind {
        ConstraintKind::Fixed | ConstraintKind::Bond => true,
        ConstraintKind::Custom { axes } => all_locked(axes),
        _ => false,
    }
}

/// Gives the joint of `slot` the settings of `desc` (its frames stay)
/// and turns it on or off; `wake` wakes its bodies when anything changed.
/// A broken joint stays broken.
pub(crate) fn reset_joint(
    world: &mut PhysicsWorld,
    slot: &mut JointSlot,
    desc: &ConstraintDesc,
    enabled: bool,
    wake: bool,
) {
    let Some(joint) = world.impulse_joints.get_mut(slot.handle, false) else {
        return;
    };
    let old = joint.data;
    let mut new = generic_joint(desc, Pose::IDENTITY, Pose::IDENTITY);
    new.local_frame1 = old.local_frame1;
    new.local_frame2 = old.local_frame2;
    new.contacts_enabled = old.contacts_enabled;
    new.user_data = old.user_data;
    new.set_enabled(enabled);
    if new == old {
        return;
    }
    joint.data = new;
    let bodies = [joint.body1(), joint.body2()];
    slot.locked = holds_all(&desc.kind);
    if wake {
        for handle in bodies {
            if let Some(body) = world.bodies.get_mut(handle) {
                body.wake_up(true);
            }
        }
    }
}

/// The Rapier joint for `c` between bodies that start at `pose_a` and
/// `pose_b` (the world anchor's is the identity).
fn generic_joint(c: &ConstraintDesc, pose_a: Pose, pose_b: Pose) -> GenericJoint {
    let frame = rapier_pose(c.frame);
    let local_a = rapier_pose(pose_a).inverse() * frame;
    let mut local_b = rapier_pose(pose_b).inverse() * frame;
    // Body B (or the world) is Rapier's first body, A its second.
    let builder = match c.kind {
        ConstraintKind::Fixed | ConstraintKind::Bond => {
            GenericJointBuilder::new(JointAxesMask::LOCKED_FIXED_AXES)
        }
        ConstraintKind::Ball => GenericJointBuilder::new(JointAxesMask::LOCKED_SPHERICAL_AXES),
        ConstraintKind::Hinge { limits, motor } => free_axis(
            GenericJointBuilder::new(JointAxesMask::LOCKED_REVOLUTE_AXES),
            JointAxis::AngX,
            limits,
            motor,
        ),
        ConstraintKind::Slider { limits, motor } => free_axis(
            GenericJointBuilder::new(JointAxesMask::LOCKED_PRISMATIC_AXES),
            JointAxis::LinX,
            limits,
            motor,
        ),
        ConstraintKind::Spring {
            anchor_b,
            rest_length,
            stiffness,
            damping,
        } => {
            let at_b = rapier_pose(Pose::at(anchor_b));
            local_b = rapier_pose(pose_b).inverse() * at_b;
            // Rapier's spring joint: the anchors' distance driven towards
            // the rest length by a force-based position motor.
            GenericJointBuilder::new(JointAxesMask::empty())
                .coupled_axes(JointAxesMask::LIN_AXES)
                .motor_position(JointAxis::LinX, rest_length, stiffness, damping)
                .motor_model(JointAxis::LinX, MotorModel::ForceBased)
        }
        ConstraintKind::Custom { axes } => custom_axes(&axes),
    };
    builder
        .local_frame1(local_b)
        .local_frame2(local_a)
        .contacts_enabled(c.collide_connected)
        .build()
}

/// A joint between dynamic bodies whose masses differ by more than this
/// starts to stretch in Rapier's solver at the usual substeps, and each
/// further this-fold difference needs the substeps doubled again.
const MASS_RATIO_STEP: f32 = 20.0;
/// At most this many doublings (8 × the substeps).
const MAX_MASS_RATIO_DOUBLINGS: u32 = 3;

/// How many times the setup's substeps a frame takes for the joints:
/// Rapier's solver doesn't converge on a chain of light links holding a
/// heavy weight, the chain stretches, and pulling it back together pushes
/// energy in (a 100 kg weight on 1 kg links swung 70 cm above where it
/// started). Shorter substeps hold it; measured on that chain, a ratio up
/// to 20 needs none, up to 400 twice the substeps, to 8000 four times.
/// Only joints with a body awake count.
pub(crate) fn mass_ratio_factor(world: &PhysicsWorld, slots: &[JointSlot]) -> u32 {
    let mut worst = 1.0f32;
    for slot in slots {
        let Some(joint) = world.impulse_joints.get(slot.handle) else {
            continue;
        };
        let (Some(a), Some(b)) = (
            world.bodies.get(joint.body1()),
            world.bodies.get(joint.body2()),
        ) else {
            continue;
        };
        if !a.is_dynamic() || !b.is_dynamic() || (a.is_sleeping() && b.is_sleeping()) {
            continue;
        }
        let (light, heavy) = (a.mass().min(b.mass()), a.mass().max(b.mass()));
        if light > 0.0 && heavy.is_finite() {
            worst = worst.max(heavy / light);
        }
    }
    if worst <= MASS_RATIO_STEP {
        return 1;
    }
    let doublings = (worst.ln() / MASS_RATIO_STEP.ln() - 1.0).ceil() as u32;
    1 << doublings.clamp(1, MAX_MASS_RATIO_DOUBLINGS)
}

/// The six axes in the order of `joint_axes.rs`.
const AXES: [(JointAxis, JointAxesMask); AXIS_COUNT] = [
    (JointAxis::LinX, JointAxesMask::LIN_X),
    (JointAxis::LinY, JointAxesMask::LIN_Y),
    (JointAxis::LinZ, JointAxesMask::LIN_Z),
    (JointAxis::AngX, JointAxesMask::ANG_X),
    (JointAxis::AngY, JointAxesMask::ANG_Y),
    (JointAxis::AngZ, JointAxesMask::ANG_Z),
];

/// A custom joint: locked axes in the mask, each other axis with its
/// limits and drive. A spring drive is Rapier's force-based position
/// motor, with no cap of its own.
fn custom_axes(axes: &JointAxes) -> GenericJointBuilder {
    let locked = (axes.iter().zip(AXES))
        .filter(|(a, _)| a.is_locked())
        .fold(JointAxesMask::empty(), |mask, (_, (_, bit))| mask | bit);
    let mut builder = GenericJointBuilder::new(locked);
    for (a, (axis, _)) in axes.iter().zip(AXES) {
        if a.is_locked() {
            continue;
        }
        let motor = match a.drive {
            Some(AxisDrive::Motor {
                velocity,
                max_force,
            }) => Some(Motor {
                velocity,
                max_force,
            }),
            _ => None,
        };
        builder = free_axis(builder, axis, a.limits(), motor);
        if let Some(AxisDrive::Spring {
            target,
            stiffness,
            damping,
        }) = a.drive
        {
            builder = builder
                .motor_model(axis, MotorModel::ForceBased)
                .motor_position(axis, target, stiffness, damping);
        }
    }
    builder
}

fn free_axis(
    mut builder: GenericJointBuilder,
    axis: JointAxis,
    limits: Option<[f32; 2]>,
    motor: Option<Motor>,
) -> GenericJointBuilder {
    if let Some(limits) = limits {
        builder = builder.limits(axis, limits);
    }
    if let Some(m) = motor {
        builder = builder
            .motor_model(axis, MotorModel::ForceBased)
            .motor_velocity(axis, m.velocity, MOTOR_DAMPING)
            .motor_max_force(axis, m.max_force);
    }
    builder
}

/// After a substep: takes out every joint whose force or torque went past
/// its limits. Rapier runs its solver iterations as small steps of their
/// own, and a joint's impulses are those of the last one.
///
/// Locked joints (fixed joints and bonds) on the same two bodies share
/// their load evenly: they hold the bodies together as one, and Rapier's
/// solver splits a load between such redundant joints any way it likes
/// (a wall's ten bonds to the ground: the last one carried the whole
/// wall's weight and the bonds broke one after another under it).
pub(crate) fn break_overloaded(world: &mut PhysicsWorld, slots: &[JointSlot]) {
    let loads = shared(world, slots, joint_loads(world, slots));
    for (slot, load) in slots.iter().zip(loads) {
        let Some((force, torque)) = load else {
            continue;
        };
        if force > slot.break_force || torque > slot.break_torque {
            world.remove_impulse_joint(slot.handle);
        }
    }
}

/// Each joint's force and torque from its impulses; `None` when it is
/// broken already, or can't break and shares with no other.
fn joint_loads(world: &PhysicsWorld, slots: &[JointSlot]) -> Vec<Option<(f32, f32)>> {
    let p = &world.integration_parameters;
    let dt = p.dt / p.num_solver_iterations.max(1) as f32;
    slots
        .iter()
        .map(|slot| {
            if !slot.locked && slot.break_force.is_infinite() && slot.break_torque.is_infinite() {
                return None;
            }
            let joint = world.impulse_joints.get(slot.handle)?;
            let i = joint.impulses;
            let (lin, ang) = (
                Vector::new(i[0], i[1], i[2]) / dt,
                Vector::new(i[3], i[4], i[5]) / dt,
            );
            let torque = match world.bodies.get(slot.body) {
                // Rapier pushes body A through its centre of mass: the
                // torque about the joint is that force's moment about the
                // anchor (in the joint's frame on B) plus what the turning
                // rows take.
                Some(a) => {
                    let frame = world
                        .bodies
                        .get(joint.body1())
                        .map_or(joint.data.local_frame1.rotation, |b| {
                            b.position().rotation * joint.data.local_frame1.rotation
                        });
                    let arm = a.center_of_mass() - a.position().transform_point(slot.anchor);
                    (frame * ang + arm.cross(frame * lin)).length()
                }
                None => ang.length(),
            };
            Some((lin.length(), torque))
        })
        .collect()
}

/// Gives every locked joint the mean load of the locked joints on its two
/// bodies.
fn shared(
    world: &PhysicsWorld,
    slots: &[JointSlot],
    mut loads: Vec<Option<(f32, f32)>>,
) -> Vec<Option<(f32, f32)>> {
    let pair = |slot: &JointSlot| {
        let joint = world.impulse_joints.get(slot.handle)?;
        let (a, b) = (joint.body1(), joint.body2());
        Some(if a.into_raw_parts() <= b.into_raw_parts() {
            (a, b)
        } else {
            (b, a)
        })
    };
    let mut groups: Vec<((RigidBodyHandle, RigidBodyHandle), Vec<usize>)> = Vec::new();
    for (k, slot) in slots.iter().enumerate() {
        if !slot.locked || loads[k].is_none() {
            continue;
        }
        let Some(key) = pair(slot) else { continue };
        match groups.iter_mut().find(|(g, _)| *g == key) {
            Some((_, members)) => members.push(k),
            None => groups.push((key, vec![k])),
        }
    }
    for (_, members) in groups.iter().filter(|(_, m)| m.len() > 1) {
        let n = members.len() as f32;
        let (mut force, mut torque) = (Vector::ZERO, 0.0);
        for &k in members {
            force += joint_force(world, &slots[k]);
            torque += loads[k].map_or(0.0, |l| l.1);
        }
        for &k in members {
            loads[k] = Some((force.length() / n, torque / n));
        }
    }
    loads
}

/// A joint's force in world axes, from its impulses.
fn joint_force(world: &PhysicsWorld, slot: &JointSlot) -> Vector {
    let p = &world.integration_parameters;
    let dt = p.dt / p.num_solver_iterations.max(1) as f32;
    let Some(joint) = world.impulse_joints.get(slot.handle) else {
        return Vector::ZERO;
    };
    let i = joint.impulses;
    let frame = world
        .bodies
        .get(joint.body1())
        .map_or(joint.data.local_frame1.rotation, |b| {
            b.position().rotation * joint.data.local_frame1.rotation
        });
    frame * Vector::new(i[0], i[1], i[2]) / dt
}

/// After bonds broke: a joint on a piece that moved onto a body of its
/// own moves with it, its frames carried into the new body, so a hinge on
/// a piece that breaks off still holds that piece (review of #862).
/// `handle_of` gives a body's handle now.
pub(crate) fn rehang_joints(
    world: &mut PhysicsWorld,
    slots: &mut [JointSlot],
    handle_of: impl Fn(BodyId) -> Option<RigidBodyHandle>,
) {
    for slot in slots {
        let Some(joint) = world.impulse_joints.get(slot.handle) else {
            continue; // broken
        };
        // Rapier's first body is B (or the world anchor), its second A.
        let (old_b, old_a) = (joint.body1(), joint.body2());
        let new_a = handle_of(slot.body_a).unwrap_or(old_a);
        let new_b = slot.body_b.and_then(&handle_of).unwrap_or(old_b);
        if (new_a, new_b) == (old_a, old_b) {
            continue;
        }
        // At the split both bodies are where the pieces were: a frame on
        // the old body is this one on the new.
        let carry = |from: RigidBodyHandle, to: RigidBodyHandle| {
            Some(world.bodies.get(to)?.position().inverse() * *world.bodies.get(from)?.position())
        };
        let (Some(into_a), Some(into_b)) = (carry(old_a, new_a), carry(old_b, new_b)) else {
            continue;
        };
        let mut data = joint.data;
        data.local_frame1 = into_b * data.local_frame1;
        data.local_frame2 = into_a * data.local_frame2;
        world.remove_impulse_joint(slot.handle);
        slot.handle = world.insert_impulse_joint(new_b, new_a, data);
        slot.anchor = into_a.transform_point(slot.anchor);
        slot.body = new_a;
    }
}

/// The constraints broken so far, in id order.
pub(crate) fn broken(world: &PhysicsWorld, slots: &[JointSlot]) -> Vec<ConstraintId> {
    slots
        .iter()
        .filter(|s| !world.impulse_joints.contains(s.handle))
        .map(|s| s.id)
        .collect()
}
