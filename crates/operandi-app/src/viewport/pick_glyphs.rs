//! Picking cameras, lights and locators by their viewport glyphs (#130):
//! in Item mode a click on the lines a camera, light, Group Locator or
//! other locator draws selects that item, as a click on a mesh does.
//!
//! The glyphs are the ones the view draws (`glyph_marks`, shared with
//! `draw_locators`), so only what shows can be picked: Show Cameras /
//! Show Lights / Show Locators and each item's Visible setting apply, and
//! the camera or light a view looks through isn't there. Glyphs draw over
//! the meshes, so a glyph under the pointer wins over a mesh behind it.
//! A kit item that draws itself picks the same way from its drawing's
//! lines, rings, polylines and points (item level only).
use super::*;
use crate::camera_light_ui::Mark;

/// How near (points) the pointer must be to a glyph's line to pick it.
pub(crate) const GLYPH_PICK_RADIUS: f32 = 6.;

impl Operandi {
    /// The camera, light or locator item whose glyph is nearest `p`
    /// within [`GLYPH_PICK_RADIUS`]; a filled part of a glyph (an arrow
    /// head) picks from inside it. Items that can't be picked in 3D views
    /// (Select No, CP-A01) are passed over.
    pub(crate) fn pick_glyph(&self, p: Pos2, r: Rect) -> Option<u64> {
        let projector = self.camera.projector(r);
        let project = |a: DVec3| projector.project(a).map(|(q, _)| q);
        let mut best: Option<(f32, bool, u64)> = None;
        let posed = std::cell::OnceCell::new();
        for item in &self.editor.scene.items {
            if !item.is_viewport_selectable() {
                continue;
            }
            // A kit item's own drawing picks the item from its lines.
            if let Some(d) = self.kit_item_drawing_distance(item, r, p) {
                if d <= GLYPH_PICK_RADIUS && best.is_none_or(|(n, ..)| d < n) {
                    best = Some((d, false, item.id));
                }
                continue;
            }
            let Some(marks) = self.glyph_marks_posed(item, r, &posed) else {
                continue;
            };
            let mut nearest = f32::INFINITY;
            for mark in &marks {
                let d = match mark {
                    Mark::Line([a, b]) | Mark::Dotted([a, b]) | Mark::Axis([a, b], _) => {
                        match (project(*a), project(*b)) {
                            (Some(a), Some(b)) => crate::input::segment_distance(p, a, b),
                            _ => continue,
                        }
                    }
                    // LS-07: a solid locator face picks from inside it.
                    Mark::Fill(points) | Mark::Solid { points, .. } => {
                        let Some(shape) = points
                            .iter()
                            .map(|&q| project(q))
                            .collect::<Option<Vec<_>>>()
                        else {
                            continue;
                        };
                        if inside(p, &shape) {
                            0.
                        } else {
                            continue;
                        }
                    }
                    // The render camera's marker picks its camera.
                    Mark::Dot(q) | Mark::RenderMarker(q) => match project(*q) {
                        Some(q) => q.distance(p),
                        None => continue,
                    },
                };
                nearest = nearest.min(d);
            }
            let mesh = item.is_mesh();
            // When origins coincide, keep the locator, camera or light
            // reachable over the mesh's origin marker.
            if nearest <= GLYPH_PICK_RADIUS
                && best.is_none_or(|(d, is_mesh, _)| {
                    nearest.total_cmp(&d).then(mesh.cmp(&is_mesh)).is_lt()
                })
            {
                best = Some((nearest, mesh, item.id));
            }
        }
        best.map(|(_, _, id)| id)
    }
}

/// Whether `p` is inside the screen polygon `shape` (even-odd).
fn inside(p: Pos2, shape: &[Pos2]) -> bool {
    let mut odd = false;
    for (i, a) in shape.iter().enumerate() {
        let b = shape[(i + 1) % shape.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            odd = !odd;
        }
    }
    odd
}
