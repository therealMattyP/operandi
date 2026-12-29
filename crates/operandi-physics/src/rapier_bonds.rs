//! Bonds on the Rapier solver (physics stage 8b): the pieces of a
//! shattered object move as one rigid compound until a hit breaks them
//! apart.
//!
//! Dynamic bodies joined by [`ConstraintKind::Bond`] constraints become one
//! Rapier body holding every piece's colliders; each piece keeps its frame
//! in that body (`BodySlot::local`). After every substep each piece's
//! outside impulse (contacts with other bodies, less what only holds up
//! the body's weight, and its force-field push) is set against its mass
//! times its velocity change; the bonds carry the difference, spread over
//! them as the least-squares flow of rapier_bond_stress.rs, into the joints
//! that hold the compound to the world. A bond whose load passes its break
//! force breaks for good, and the substep is taken again with it broken
//! (rapier_solver.rs `step_breaking`), so the pieces that came loose take
//! the hit instead of the whole compound. When a compound falls apart
//! into islands, every island but the one holding its lowest piece moves
//! to a new body that starts with the velocity its points had. This is a
//! provisional model of our own (PHYS-Q19).
//!
//! A bond to a static or kinematic body or to the world stays a fixed
//! joint (`rapier_joints.rs`), and breaks by its joint force.

use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::prelude::{
    ColliderHandle, ImpulseJointHandle, PhysicsWorld, RigidBodyBuilder, RigidBodyHandle,
};
use serde::{Deserialize, Serialize};

use crate::constraint::{ConstraintDesc, ConstraintId, ConstraintKind};
use crate::rapier_bond_stress::bond_impulses;
use crate::rapier_solver::{BodySlot, rapier_pose};
use crate::setup::{BodyKind, Pose, SimSetup, Vec3};

/// One bond inside a compound.
#[derive(Clone, Debug)]
pub(crate) struct BondSlot {
    pub id: ConstraintId,
    /// The two pieces, as indices into the solver's body slots.
    pub a: usize,
    pub b: usize,
    /// N; infinite when it never breaks.
    pub break_force: f32,
}

/// What of the bonds changes as the solver runs: it goes into snapshots.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct BondState {
    /// Each piece's body, frame in it and colliders, in body slot order.
    pub pieces: Vec<(RigidBodyHandle, Pose, Vec<ColliderHandle>)>,
    /// Per bond slot: still holding.
    pub alive: Vec<bool>,
    /// Per joint slot: its joint, body A and anchor on it (a joint follows
    /// a piece that breaks off; rapier_joints.rs `rehang_joints`).
    pub joints: Vec<(ImpulseJointHandle, RigidBodyHandle, Vector)>,
}

/// Whether the constraint becomes part of a compound rather than a joint.
pub(crate) fn is_compound_bond(c: &ConstraintDesc, setup: &SimSetup) -> bool {
    let dynamic = |id| {
        setup
            .bodies
            .binary_search_by_key(&id, |b| b.id)
            .is_ok_and(|i| setup.bodies[i].kind == BodyKind::Dynamic)
    };
    c.kind == ConstraintKind::Bond && dynamic(c.body_a) && c.body_b.is_some_and(dynamic)
}

/// The compound bonds of a normalised setup, and for every body the index
/// of the body whose Rapier body it shares: the lowest of its compound,
/// or itself.
pub(crate) fn compounds(setup: &SimSetup) -> (Vec<BondSlot>, Vec<usize>) {
    let index = |id| setup.bodies.binary_search_by_key(&id, |b| b.id).ok();
    let mut bonds = Vec::new();
    for c in &setup.constraints {
        if !is_compound_bond(c, setup) {
            continue;
        }
        let (Some(a), Some(b)) = (index(c.body_a), c.body_b.and_then(index)) else {
            continue;
        };
        bonds.push(BondSlot {
            id: c.id,
            a,
            b,
            break_force: c.break_limits().0,
        });
    }
    let alive = vec![true; bonds.len()];
    let roots = islands(setup.bodies.len(), &bonds, &alive);
    (bonds, roots)
}

/// For every piece, the lowest piece it is joined to by living bonds.
fn islands(count: usize, bonds: &[BondSlot], alive: &[bool]) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..count).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (bond, _) in bonds.iter().zip(alive).filter(|(_, alive)| **alive) {
        let (ra, rb) = (find(&mut parent, bond.a), find(&mut parent, bond.b));
        // The lower index wins, so every root is its island's lowest piece.
        let (lo, hi) = (ra.min(rb), ra.max(rb));
        parent[hi] = lo;
    }
    (0..count).map(|i| find(&mut parent, i)).collect()
}

/// How every Rapier body moved just before a substep, by body slot: what
/// [`overloaded`] measures each piece's velocity change from.
pub(crate) fn motions_before(world: &PhysicsWorld, slots: &[BodySlot]) -> Vec<Motion> {
    slots
        .iter()
        .map(|slot| {
            world
                .bodies
                .get(slot.handle)
                .map_or(Motion::STILL, |b| Motion {
                    linear: b.linvel(),
                    angular: b.angvel(),
                    com: b.center_of_mass(),
                })
        })
        .collect()
}

/// After a substep: the bonds that what the pieces' contacts and pushes
/// (`load`) did not move them by, as the compound moved, overloads
/// (rapier_bond_stress.rs), each with its load over its break force (past
/// 1), in bond order.
pub(crate) fn overloaded(
    world: &PhysicsWorld,
    slots: &[BodySlot],
    bonds: &[BondSlot],
    alive: &[bool],
    load: &PieceLoad,
) -> Vec<(usize, f32)> {
    let dt = world.integration_parameters.dt.max(f32::MIN_POSITIVE);
    let unbalanced = unbalanced(world, slots, load);
    // No bond carries more than all the pieces' unbalanced impulse
    // together (twice, for the share taken out on a free compound): below
    // the weakest bond's break force there is nothing to solve.
    let weakest = (bonds.iter().zip(alive))
        .filter(|(_, alive)| **alive)
        .map(|(b, _)| b.break_force)
        .fold(f32::INFINITY, f32::min);
    let most: f32 = unbalanced.iter().flatten().map(|v| v.abs()).sum();
    if 2.0 * most / dt <= weakest {
        return Vec::new();
    }
    let impulses = bond_impulses(&unbalanced, &load.masses, &load.anchored, bonds, alive);
    (bonds.iter().zip(alive).zip(impulses).enumerate())
        .filter(|(_, ((_, alive), _))| **alive)
        .map(|(k, ((bond, _), impulse))| (k, impulse / dt / bond.break_force))
        .filter(|&(_, ratio)| ratio > 1.0)
        .collect()
}

/// Breaks `which` bonds for good and splits the compounds that fell apart.
pub(crate) fn break_bonds(
    world: &mut PhysicsWorld,
    slots: &mut [BodySlot],
    bonds: &[BondSlot],
    alive: &mut [bool],
    which: impl IntoIterator<Item = usize>,
) {
    for k in which {
        alive[k] = false;
    }
    split(world, slots, bonds, alive);
}

/// What [`overloaded`] needs to know of each piece besides the world.
pub(crate) struct PieceLoad {
    /// Each piece's mass, kg.
    pub masses: Vec<f32>,
    /// Each piece's force-field impulse over the substep, N·s.
    pub pushed: Vec<Vec3>,
    /// Pieces a joint holds to the world or a body that isn't dynamic.
    pub anchored: Vec<bool>,
    /// [`motions_before`] the substep.
    pub before: Vec<Motion>,
}

/// Per piece: its outside impulse over the last substep (contacts with
/// other bodies, less the part that only holds up its body's weight, and
/// its force-field push) less its mass times its velocity change.
fn unbalanced(world: &PhysicsWorld, slots: &[BodySlot], load: &PieceLoad) -> Vec<Vec3> {
    let mut hits = contact_impulses(world, slots);
    for (hit, pushed) in hits.iter_mut().zip(&load.pushed) {
        for a in 0..3 {
            hit[a] += pushed[a];
        }
    }
    (slots.iter().enumerate())
        .map(|(i, slot)| {
            let (Some(body), Some(before)) = (world.bodies.get(slot.handle), load.before.get(i))
            else {
                return [0.0; 3];
            };
            let at = (*body.position() * rapier_pose(slot.local)) * Vector::from(slot.com);
            let now = body.linvel() + body.angvel().cross(at - body.center_of_mass());
            let then = before.linear + before.angular.cross(at - before.com);
            let change = (now - then) * load.masses[i];
            [0, 1, 2].map(|a| hits[i][a] - change[a])
        })
        .collect()
}

/// Each piece's contact impulse over the last substep (N·s), from bodies
/// other than its own compound, without the share that only holds up its
/// body's weight.
fn contact_impulses(world: &PhysicsWorld, slots: &[BodySlot]) -> Vec<Vec3> {
    let mut impulses = vec![[0.0; 3]; slots.len()];
    let mut sizes = vec![0.0f32; slots.len()];
    for pair in world.contact_pairs() {
        if !pair.has_any_active_contact() {
            continue;
        }
        let (Some(c1), Some(c2)) = (
            world.colliders.get(pair.collider1),
            world.colliders.get(pair.collider2),
        ) else {
            continue;
        };
        if c1.parent() == c2.parent() {
            continue;
        }
        // Rapier's impulse is the one on the first collider's body.
        let impulse = pair.total_impulse();
        for (c, sign) in [(c1, 1.0), (c2, -1.0)] {
            if let Ok(i) = slots.binary_search_by_key(&c.user_data, |s| u128::from(s.id.0)) {
                for a in 0..3 {
                    impulses[i][a] += sign * impulse[a];
                }
                sizes[i] += impulse.length();
            }
        }
    }
    let shares = without_weight(world, slots, &sizes);
    for (impulse, share) in impulses.iter_mut().zip(shares) {
        *impulse = impulse.map(|v| v * share);
    }
    impulses
}

/// Per piece, the share of its contact impulse to keep so a compound
/// resting on something isn't strained by its own weight: the share its
/// body's total contact impulse has past the body's weight over a substep.
fn without_weight(world: &PhysicsWorld, slots: &[BodySlot], sizes: &[f32]) -> Vec<f32> {
    let dt = world.integration_parameters.dt;
    let gravity = world.gravity.length();
    let mut totals: Vec<(RigidBodyHandle, f32)> = Vec::new();
    for (slot, &f) in slots.iter().zip(sizes) {
        match totals.iter_mut().find(|(h, _)| *h == slot.handle) {
            Some((_, total)) => *total += f,
            None => totals.push((slot.handle, f)),
        }
    }
    slots
        .iter()
        .map(|slot| {
            let Some(&(_, total)) = totals.iter().find(|(h, _)| *h == slot.handle) else {
                return 0.0;
            };
            let weight = world.bodies.get(slot.handle).map_or(0.0, |b| b.mass()) * gravity * dt;
            if total > 0.0 {
                ((total - weight) / total).max(0.0)
            } else {
                0.0
            }
        })
        .collect()
}

/// Moves every island but a body's first onto a body of its own.
fn split(world: &mut PhysicsWorld, slots: &mut [BodySlot], bonds: &[BondSlot], alive: &[bool]) {
    let roots = islands(slots.len(), bonds, alive);
    // Pieces in slot order: the first piece of each body keeps it.
    let mut keeper: Vec<(RigidBodyHandle, usize)> = Vec::new();
    let mut moving: Vec<(usize, Vec<usize>)> = Vec::new();
    for (i, slot) in slots.iter().enumerate() {
        let first = match keeper.iter().find(|(h, _)| *h == slot.handle) {
            Some(&(_, first)) => first,
            None => {
                keeper.push((slot.handle, i));
                i
            }
        };
        if roots[i] == roots[first] {
            continue;
        }
        match moving.iter_mut().find(|(root, _)| *root == roots[i]) {
            Some((_, members)) => members.push(i),
            None => moving.push((roots[i], vec![i])),
        }
    }
    if moving.is_empty() {
        return;
    }
    // Every body that loses pieces, as it moved before the split.
    let mut motions: Vec<(RigidBodyHandle, Motion)> = Vec::new();
    for (_, members) in &moving {
        let old = slots[members[0]].handle;
        if motions.iter().any(|(h, _)| *h == old) {
            continue;
        }
        if let Some(b) = world.bodies.get(old) {
            let motion = Motion {
                linear: b.linvel(),
                angular: b.angvel(),
                com: b.center_of_mass(),
            };
            motions.push((old, motion));
        }
    }
    let mut new_bodies = Vec::new();
    for (_, members) in &moving {
        let old = slots[members[0]].handle;
        let Some(&(_, motion)) = motions.iter().find(|(h, _)| *h == old) else {
            continue;
        };
        if let Some(new) = move_out(world, slots, members, motion) {
            new_bodies.push((new, motion));
        }
    }
    motions.extend(new_bodies);
    settle_velocities(world, &motions);
}

/// How a body moved and turned (before a split, or a substep).
#[derive(Clone, Copy)]
pub(crate) struct Motion {
    linear: Vector,
    angular: Vector,
    /// Its centre of mass, world space.
    com: Vector,
}

impl Motion {
    const STILL: Motion = Motion {
        linear: Vector::ZERO,
        angular: Vector::ZERO,
        com: Vector::ZERO,
    };
}

/// Puts `members` (pieces of one body) on a new body; returns it.
fn move_out(
    world: &mut PhysicsWorld,
    slots: &mut [BodySlot],
    members: &[usize],
    motion: Motion,
) -> Option<RigidBodyHandle> {
    let old = slots[members[0]].handle;
    let body = world.bodies.get(old)?;
    let reference = rapier_pose(slots[members[0]].local);
    let builder = RigidBodyBuilder::dynamic()
        .pose(*body.position() * reference)
        .user_data(u128::from(slots[members[0]].id.0))
        .can_sleep(body.activation().normalized_linear_threshold >= 0.0)
        .linvel(motion.linear)
        .angvel(motion.angular);
    let new = world.insert_body(builder);
    for &i in members {
        let old_local = rapier_pose(slots[i].local);
        let new_local = reference.inverse() * old_local;
        let handles = std::mem::take(&mut slots[i].colliders);
        for handle in handles {
            let Some(offset) = world
                .colliders
                .get(handle)
                .and_then(|c| c.position_wrt_parent().copied())
            else {
                continue;
            };
            let Some(mut collider) = world.remove_collider(handle) else {
                continue;
            };
            let at = new_local * (old_local.inverse() * offset);
            collider.set_position_wrt_parent(at);
            if collider.parent().is_none() {
                collider.set_position(at);
            }
            slots[i]
                .colliders
                .push(world.insert_collider(collider, Some(new)));
        }
        slots[i].handle = new;
        slots[i].local = our(new_local);
    }
    Some(new)
}

/// Recomputes the mass of every body a split touched and gives each the
/// velocity its new centre of mass had before (`motion` is the body the
/// pieces came from).
fn settle_velocities(world: &mut PhysicsWorld, bodies: &[(RigidBodyHandle, Motion)]) {
    let colliders = &world.colliders;
    for (handle, motion) in bodies {
        let Some(body) = world.bodies.get_mut(*handle) else {
            continue;
        };
        body.recompute_mass_properties_from_colliders(colliders);
        let arm = body.center_of_mass() - motion.com;
        body.set_linvel(motion.linear + motion.angular.cross(arm), true);
        body.set_angvel(motion.angular, true);
    }
}

fn our(pose: RPose) -> Pose {
    let q = pose.rotation;
    let t = pose.translation;
    Pose {
        position: [t.x, t.y, t.z],
        rotation: [q.x, q.y, q.z, q.w],
    }
}
