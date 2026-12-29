//! The Mesh Stack ghost (BEHAVIOR-MESHOP-SELECTIONS v1.2 MSS-102..108,
//! GitHub #494): while the active mesh shows a level below its stack's
//! full result (a lower row picked, or Edit Base Mesh), the full result is
//! drawn over it in the Ghosted Mesh colour, as Preferences > Display >
//! Ghosted Mesh Drawing says. Wireframe goes with the view's edges
//! (`view_projected.rs`); Shade is a see-through fill drawn here over the
//! picture. The ghost is only drawn: picking never sees it (MSS-105).
use super::*;
use operandi_core::{Mesh, Shared};

/// MSS-103: the Shade ghost fills at most this many polygons a frame.
const GHOST_FACE_BUDGET: usize = 100_000;

impl Operandi {
    /// The active mesh and its stack's full result while the view shows a
    /// lower level of it (MSS-103/108), else `None`.
    pub(crate) fn stack_ghost_mesh(&self) -> Option<(u64, Shared<Mesh>)> {
        let item = self.editor.scene.selection.item?;
        if self.editor.scene.selection.mode == Mode::Item
            && !self
                .editor
                .picked_sel_row()
                .is_some_and(|(r, _)| r.item == item)
        {
            return None;
        }
        if self.gpu_memory.unloaded(item) || !self.editor.stack_ghosted(item) {
            return None;
        }
        Some((item, self.editor.stack_result(item)?.mesh))
    }

    /// Drawing Style Shade (MSS-104): the full result's polygons facing
    /// the eye as a see-through fill over the view (like Topology Mode's
    /// overlay, so it shows through what is in front of it).
    pub(super) fn draw_stack_ghost(&self, painter: &Painter, r: Rect) {
        use crate::viewport_preferences::GhostStyle;
        if self.viewport_preferences.ghost_style != GhostStyle::Shade {
            return;
        }
        let Some((item, result)) = self.stack_ghost_mesh() else {
            return;
        };
        let Ok(world) = self.editor.scene.world_matrix(item) else {
            return;
        };
        let color = crate::mesh_stack_ui::ghost_color(self.viewport_preferences.ghost_opacity);
        let mut mesh = egui::Mesh::default();
        for face in result.faces.iter().take(GHOST_FACE_BUDGET) {
            let points: Vec<_> = face
                .vertices
                .iter()
                .map(|&v| world.transform_point3(result.vertices[v as usize]))
                .collect();
            if points.len() < 3 || !self.faces_eye(&points) {
                continue;
            }
            let Some(screen) = points
                .iter()
                .map(|&p| self.camera.project(p, r).map(|(q, _)| q))
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let first = mesh.vertices.len() as u32;
            for q in &screen {
                mesh.colored_vertex(*q, color);
            }
            for k in 1..screen.len() as u32 - 1 {
                mesh.add_triangle(first, first + k, first + k + 1);
            }
        }
        if !mesh.is_empty() {
            painter.add(egui::Shape::mesh(mesh));
        }
    }

    /// Whether a polygon through world `points` faces the camera
    /// (Newell's normal against the eye), so a closed ghost isn't filled
    /// twice over.
    fn faces_eye(&self, points: &[glam::DVec3]) -> bool {
        let mut normal = glam::DVec3::ZERO;
        for (i, a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            normal += glam::DVec3::new(
                (a.y - b.y) * (a.z + b.z),
                (a.z - b.z) * (a.x + b.x),
                (a.x - b.x) * (a.y + b.y),
            );
        }
        let (eye, _, _, forward) = self.camera.basis();
        let toward = if self.camera.view == View::Perspective {
            points[0] - eye
        } else {
            forward
        };
        toward.dot(normal) < 0.
    }
}
