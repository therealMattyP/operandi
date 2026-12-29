//! An Instancer's copies joined one to the next (physics building block
//! 5): part of the adapter (`physics_adapter.rs`). An Instancer made
//! Dynamic with a Link constraint (`PhysicsBody::link`) gets, between
//! each copy and the next in its Point Source's order, a constraint with
//! the Link item's settings: a chain of links along a curve, a tank's
//! track (closed), a string of beads, a rope bridge's planks.
//!
//! Each link sits halfway between the two copies' origins. The Link item
//! is a pattern, not a joint of its own: its turn says how the joint is
//! turned on the first copy of each pair (its X axis in the copy's axes
//! is a hinge's axle), and its type, limits, motor, spring, breaking and
//! Custom axes are every link's. A Spring link pulls the two copies to
//! the distance they start at. Every name is Operandi's own and
//! *provisional* (PHYS-Q61).
use glam::{DQuat, DVec3};
use operandi_physics as op;

use crate::physics_adapter::{SolverSetup, pose, solver_kind};
use crate::physics_constraints::ConstraintType;
use crate::physics_items::PhysicsBody;
use crate::{Item, Result, Scene};

/// Joins the copies of Instancer `item` (already bodies in `out`, in
/// `ids` order) with links made after `body.link`.
pub(crate) fn add_links(
    scene: &Scene,
    item: &Item,
    body: &PhysicsBody,
    ids: &[u64],
    out: &mut SolverSetup,
) -> Result<()> {
    let Some(link) = body.link else {
        return Ok(());
    };
    let template = scene
        .item(link)
        .and_then(|i| i.physics_constraint().map(|c| (i, c)));
    let Some((template_item, pattern)) = template else {
        return Err("its Link item isn't a Dynamics Constraint".into());
    };
    if ids.len() < 2 {
        return Ok(());
    }
    let turn = scene
        .world_matrix(template_item.id)
        .map(|m| m.to_scale_rotation_translation().1)
        .ok()
        .filter(|q| q.is_finite() && q.length() > 0.5)
        .map_or(DQuat::IDENTITY, DQuat::normalize);
    let start = |id: u64| {
        (out.setup.bodies.iter())
            .find(|b| b.id == op::BodyId(id))
            .map(|b| b.start_pose)
    };
    let pairs = ids.len() - 1 + usize::from(body.link_closed && ids.len() > 2);
    let mut links = Vec::with_capacity(pairs);
    for k in 0..pairs {
        let (a, b) = (ids[k], ids[(k + 1) % ids.len()]);
        let (Some(pa), Some(pb)) = (start(a), start(b)) else {
            continue;
        };
        let (at_a, at_b) = (dvec(pa.position), dvec(pb.position));
        let [x, y, z, w] = pa.rotation;
        let turn_a = DQuat::from_xyzw(f64::from(x), f64::from(y), f64::from(z), f64::from(w));
        let mut c = pattern.clone();
        if c.kind == ConstraintType::Spring {
            c.spring_end = at_b;
            c.rest_length = None;
        }
        let at = (at_a + at_b) * 0.5;
        links.push(op::ConstraintDesc {
            id: op::ConstraintId(crate::replicator::copy_id(item.id, k)),
            body_a: op::BodyId(a),
            body_b: Some(op::BodyId(b)),
            frame: pose(at, (turn_a.normalize() * turn).normalize()),
            kind: solver_kind(&c, at),
            break_force: c.break_force.map(|v| v as f32),
            break_torque: c.break_torque.map(|v| v as f32),
            collide_connected: c.collide,
            follows: None,
        });
    }
    out.setup.constraints.extend(links);
    Ok(())
}

fn dvec(v: op::Vec3) -> DVec3 {
    DVec3::new(f64::from(v[0]), f64::from(v[1]), f64::from(v[2]))
}

/// The constraint items that are some Instancer's Link pattern: they
/// join nothing themselves.
pub(crate) fn patterns(scene: &Scene) -> Vec<u64> {
    (scene.items.iter())
        .filter(|i| i.replicator.is_some())
        .filter_map(|i| i.physics_body().and_then(|b| b.link))
        .collect()
}
