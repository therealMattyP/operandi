//! New shapes lie along the fixed work plane (#2306; measured rules WPT-10
//! to WPT-16). A shape's position and size are in the plane's own axes,
//! counted from the plane's centre, whether typed or drawn; only its points
//! are turned, never the item. With the automatic plane they are world
//! values, as `Scene::workplane_origin_frame` is then the world's frame.
use crate::{Mesh, Scene};
use glam::DMat4;

impl Scene {
    /// `mesh`, built in the work plane's axes, put where it belongs in the
    /// world. Unchanged with the automatic work plane.
    pub(crate) fn mesh_from_workplane(&self, mut mesh: Mesh) -> Mesh {
        let plane = self.workplane_origin_frame();
        if plane != DMat4::IDENTITY {
            for v in &mut mesh.vertices {
                *v = plane.transform_point3(*v);
            }
        }
        mesh
    }
}
