//! Copy from a simulated cloth (#2645): Cut and Copy in vertex, edge or
//! polygon mode take a cloth mesh's simulated shape at the current frame,
//! not its rest shape, so a draped cloth can be pasted into an empty mesh
//! item.
//! The selection still names the item's own points and polygons; only
//! their places change, and the polygons the simulation tore or burnt away
//! are left out, as Freeze Simulation leaves them out
//! (physics_cloth_commands.rs).

use std::collections::BTreeSet;

use crate::physics_cloth::{cut_faces, local_points};
use crate::{Editor, Item, Mesh, Scene};

impl Editor {
    /// [`shown_cloth`] of cloth `item` at the current frame. Like Freeze
    /// Simulation it reads the shown frame when the cache holds it, and
    /// otherwise simulates a copy of the scene up to the frame
    /// (physics_simulated_now.rs), so a Copy right after the frame changed,
    /// or before a reopened scene's cache is read, still gets the simulated
    /// shape. `None` for a mesh that isn't cloth, or when nothing simulated
    /// shows for it (a failed simulation included): Copy then takes the
    /// item's own mesh, as before.
    pub(crate) fn cloth_now(&self, item: &Item) -> Option<(Mesh, BTreeSet<usize>)> {
        if !item.is_cloth() {
            return None;
        }
        let shows = |s: &Scene| s.cloth_points.get(item.id).is_some();
        let simulated = self.physics_simulated_now(shows).ok()?;
        shown_cloth(&simulated, item)
    }
}

/// `item`'s mesh as the scene shows it now: its own mesh with the
/// simulated points (in the item's space), and the indices of its polygons
/// the simulation took out. `None` when nothing simulated shows for the
/// item (not cloth, not simulated at this frame, or edited since, like
/// `physics_cloth::with_cloth`).
pub(crate) fn shown_cloth(scene: &Scene, item: &Item) -> Option<(Mesh, BTreeSet<usize>)> {
    let points = scene.cloth_points.get(item.id)?;
    if points.len() != item.mesh.vertices.len() {
        return None;
    }
    let world = scene.world_matrix(item.id).ok()?;
    let mut mesh = (*item.mesh).clone();
    mesh.vertices = local_points(points, world);
    let gone = (scene.cloth_points.cut(item.id))
        .map(|cut| cut_faces(&mesh, cut))
        .unwrap_or_default();
    Some((mesh, gone))
}
