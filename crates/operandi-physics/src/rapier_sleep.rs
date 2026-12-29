//! Bodies that start asleep, put to sleep in a way Rapier keeps.
//!
//! Rapier 0.36 has two traps here, both of which let a body fall freely
//! through what it rests on (a frame of free fall, ~9 mm at 24 fps, drops
//! a small body through a thin floor for good):
//!
//! - A body that goes into the world asleep loses its first contacts: its
//!   pair with the floor starts while it is outside the solver, starting
//!   it wakes the body, and the solver never takes the pair up.
//! - Rapier puts whole islands to sleep: bodies linked by contacts (the
//!   predicted ones too, up to 2 cm apart at its default scale) and
//!   joints. A body put to sleep in an island that stays awake is left
//!   half asleep: gravity still moves it, its contacts no longer hold it.
//!
//! So every body goes in awake; one probe step, too short to move
//! anything, finds the contacts; every other body gets its pose and speed
//! back; and then each group of linked start-asleep bodies falls asleep,
//! unless the group is linked to a body that doesn't start asleep. Such a
//! body stays awake and comes to rest on its own (it touches something
//! that may move, so waiting for a hit means little). A setup with no
//! start-asleep body skips all of this, so its run stays exactly as it
//! was.

use std::collections::HashMap;

use rapier3d::math::Vector;
use rapier3d::prelude::{PhysicsWorld, RigidBodyHandle};

/// How long the contact probe step lasts, s: enough for Rapier to find
/// and solve the contacts, far too short to move anything that matters
/// (a body at 10 m/s would go 10 µm, and its pose is put back anyway).
const PROBE_SECONDS: f32 = 1.0e-6;

/// Puts `sleepers` to sleep with their contacts in place, as far as
/// Rapier can keep them asleep. Call it once, after every body, collider
/// and joint is in the world and before the first step.
pub(crate) fn start_asleep(world: &mut PhysicsWorld, sleepers: &[RigidBodyHandle]) {
    if sleepers.is_empty() {
        return;
    }
    probe(world, sleepers);
    for handle in keepable(world, sleepers) {
        if let Some(body) = world.bodies.get_mut(handle) {
            body.sleep();
        }
    }
}

/// Steps the world once for [`PROBE_SECONDS`] with gravity off, then puts
/// every body but the sleepers back where it was, at the speed it had.
/// (The sleepers are stopped by falling asleep; putting them back would
/// count as a move and wake them again.)
fn probe(world: &mut PhysicsWorld, sleepers: &[RigidBodyHandle]) {
    let saved: Vec<_> = (world.bodies.iter())
        .filter(|(handle, body)| !body.is_fixed() && !sleepers.contains(handle))
        .map(|(handle, body)| (handle, *body.position(), body.linvel(), body.angvel()))
        .collect();
    let (dt, gravity) = (world.integration_parameters.dt, world.gravity);
    world.integration_parameters.dt = PROBE_SECONDS;
    world.gravity = Vector::ZERO;
    world.step();
    world.integration_parameters.dt = dt;
    world.gravity = gravity;
    for (handle, pose, linear, angular) in saved {
        if let Some(body) = world.bodies.get_mut(handle) {
            body.set_position(pose, false);
            body.set_linvel(linear, false);
            body.set_angvel(angular, false);
        }
    }
}

/// The sleepers whose whole island is sleepers: the groups of bodies that
/// move (dynamic ones) linked by a contact Rapier keeps for its solver or
/// by a joint, as Rapier groups them for sleep.
fn keepable(world: &PhysicsWorld, sleepers: &[RigidBodyHandle]) -> Vec<RigidBodyHandle> {
    let moving: Vec<RigidBodyHandle> = (world.bodies.iter())
        .filter(|(_, body)| body.is_dynamic())
        .map(|(handle, _)| handle)
        .collect();
    let index: HashMap<RigidBodyHandle, usize> =
        moving.iter().enumerate().map(|(i, &h)| (h, i)).collect();
    let mut groups = Groups::new(moving.len());
    let mut link = |a: Option<RigidBodyHandle>, b: Option<RigidBodyHandle>| {
        if let (Some(a), Some(b)) = (a.and_then(|h| index.get(&h)), b.and_then(|h| index.get(&h))) {
            groups.join(*a, *b);
        }
    };
    let parent = |c| world.colliders.get(c).and_then(|c| c.parent());
    for pair in world.narrow_phase.contact_pairs() {
        if pair.has_any_active_contact() {
            link(parent(pair.collider1), parent(pair.collider2));
        }
    }
    for (_, joint) in world.impulse_joints.iter() {
        link(Some(joint.body1()), Some(joint.body2()));
    }
    let mut awake_group = vec![false; moving.len()];
    for (i, handle) in moving.iter().enumerate() {
        if !sleepers.contains(handle) {
            awake_group[groups.root(i)] = true;
        }
    }
    (sleepers.iter().copied())
        .filter(|h| index.get(h).is_some_and(|&i| !awake_group[groups.root(i)]))
        .collect()
}

/// Union-find over the moving bodies.
struct Groups(Vec<usize>);

impl Groups {
    fn new(count: usize) -> Groups {
        Groups((0..count).collect())
    }

    fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
    }
}
