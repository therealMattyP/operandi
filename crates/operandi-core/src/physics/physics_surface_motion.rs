//! Motion blur for Particle Surfaces (physics_motion.rs). On a scene moved
//! off the frame its simulation shows, a surface is the shown frame's
//! surface (built from the particles as that frame shows them, so the one
//! already cached) with each of its points moved at the velocity of the
//! particles around it. Every sample across the shutter then has the same
//! polygons and Cycles blurs the surface; built again from the moved
//! particles, each sample would have other polygons and nothing would blur.
//!
//! A point's velocity is the weighted mean of its particles'
//! (`physics_surface_near.rs`). *Provisional* (PHYS-Q45).

use glam::DVec3;

use crate::physics::physics_surface_near::{NearPoints, reach};
use crate::physics_motion::Moved;
use crate::{Mesh, MeshSlot, Result, Scene};

/// Surface `id` on a scene moved as `moved` says: `None` when it isn't an
/// enabled surface with a source, as `Scene::particle_surface_mesh`.
pub(crate) fn moved_slot(scene: &Scene, id: u64, moved: &Moved) -> Option<Result<MeshSlot>> {
    let job = scene.particle_surface_job(id, &moved.points)?;
    let slot = match job.and_then(|j| j.run()) {
        Ok(slot) => slot,
        Err(e) => return Some(Err(e)),
    };
    Some(Ok(moved_surface(scene, id, moved, &slot).unwrap_or(slot)))
}

/// The shown frame's surface `slot` moved as far as `moved` says; `None`
/// where it stays (its source isn't simulated, or has no velocities).
fn moved_surface(scene: &Scene, id: u64, moved: &Moved, slot: &MeshSlot) -> Option<MeshSlot> {
    let s = scene.item(id)?.particle_surface()?;
    let source = s.source?;
    let data = &moved.points.get(source)?.data;
    let seconds = scene.physics_motion.parts()?.seconds.get(&source)? * moved.frames;
    if data.is_empty() || data.velocities.len() != data.len() {
        return None;
    }
    let sizes: &[f64] = if s.use_sizes { &data.sizes } else { &[] };
    let near = NearPoints::new(&data.positions, reach(s, sizes));
    let velocity = |at: DVec3| near.blend(at, |n| data.velocities[n]);
    let world = scene.world_matrix(id).ok()?;
    let local = world.inverse();
    let mesh: &Mesh = slot;
    let vertices = (mesh.vertices.iter())
        .map(|p| {
            let at = world.transform_point3(*p);
            local.transform_point3(at + velocity(at) * seconds)
        })
        .collect();
    Some(
        Mesh {
            vertices,
            ..Mesh::clone(mesh)
        }
        .into(),
    )
}
