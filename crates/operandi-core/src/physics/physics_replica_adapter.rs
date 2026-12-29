//! An Instancer's copies as rigid bodies (physics stage 5, the Dynamic
//! Replicator): part of the adapter (`physics_adapter.rs`). An Instancer
//! made Dynamic or Collider gives each of its copies a body of its own,
//! shaped like the mesh it copies at the copy's size; the solver's poses
//! come back through `Scene::physics_poses` under the copies' evaluated
//! ids, and `replicator::copies` shows them.
use std::collections::HashMap;

use operandi_physics as op;

use crate::physics_adapter::{SolverSetup, pose, push_body, shape_from_points};
use crate::physics_items::{BodyRole, ColliderChoice, PhysicsBody};
use crate::replicator;
use crate::{Item, Result, Scene};

/// At most this many copies of one Instancer become bodies; the rest
/// stay where their points put them.
pub const MAX_REPLICA_BODIES: usize = 50_000;
/// Smaller than this a copy's scale on some axis counts as zero.
const MIN_SCALE: f64 = 1.0e-9;

/// Adds a body for every copy Instancer `item` makes (at render density).
/// `scene` is the scene at the solver's start frame.
pub(crate) fn add_replicas(
    scene: &Scene,
    item: &Item,
    body: &PhysicsBody,
    out: &mut SolverSetup,
) -> Result<()> {
    if body.role == BodyRole::Kinematic {
        return Err("an Instancer's copies can be Dynamic or Collider, not Kinematic".into());
    }
    if matches!(
        body.shape,
        ColliderChoice::Mesh | ColliderChoice::Decomposition
    ) {
        return Err(
            "an Instancer's copies collide as Automatic, Box, Sphere, Capsule or Convex Hull shapes"
                .into(),
        );
    }
    let rep = item.replicator.as_deref().ok_or("it isn't an Instancer")?;
    if scene
        .item(rep.point_source)
        .is_some_and(|c| c.is_particles())
    {
        return Err("its Point Source is a Particles item, which the solver moves already".into());
    }
    let made = replicator::copies(scene, item.id, false);
    if made.is_empty() {
        return Err("it has no copies yet (pick a Point Source and a Prototype)".into());
    }
    let moves = body.role == BodyRole::Dynamic;
    // The corners of each copied mesh's hull, worked out once: every copy
    // of a mesh collides as those corners at its own size.
    let mut hulls: HashMap<u64, Vec<glam::DVec3>> = HashMap::new();
    let mut ids = Vec::with_capacity(made.len().min(MAX_REPLICA_BODIES));
    let mut unusable = 0usize;
    for copy in made.iter().take(MAX_REPLICA_BODIES) {
        let (scale, rotation, position) = copy.world.to_scale_rotation_translation();
        if !scale.is_finite() || scale.min_element() < MIN_SCALE || !rotation.is_finite() {
            unusable += 1;
            continue;
        }
        let corners = hulls.entry(copy.source).or_insert_with(|| {
            let points: Vec<op::Vec3> = scene
                .item(copy.source)
                .map(|m| {
                    m.mesh
                        .vertices
                        .iter()
                        .map(|p| p.as_vec3().to_array())
                        .collect()
                })
                .unwrap_or_default();
            op::fit::hull_points(&points)
                .into_iter()
                .map(|p| glam::Vec3::from_array(p).as_dvec3())
                .collect()
        });
        if corners.is_empty() {
            unusable += 1;
            continue;
        }
        let points: Vec<op::Vec3> = corners
            .iter()
            .map(|p| (*p * scale).as_vec3().to_array())
            .collect();
        let (shape, offset) = shape_from_points(body.shape, moves, points, Vec::new())?;
        let id = replicator::copy_id(item.id, copy.slot as usize);
        push_body(
            id,
            body,
            pose(position, rotation.normalize()),
            shape,
            offset,
            out,
        );
        out.scales.insert(id, scale);
        ids.push(id);
    }
    if made.len() > MAX_REPLICA_BODIES {
        out.problems.push(format!(
            "{}: only the first {MAX_REPLICA_BODIES} of its {} copies are simulated",
            item.name,
            made.len()
        ));
    }
    if unusable > 0 {
        out.problems.push(format!(
            "{}: {unusable} copies have no shape or a scale of 0 and aren't simulated",
            item.name
        ));
    }
    crate::physics_replica_links::add_links(scene, item, body, &ids, out)?;
    out.replicas.insert(item.id, ids);
    Ok(())
}
