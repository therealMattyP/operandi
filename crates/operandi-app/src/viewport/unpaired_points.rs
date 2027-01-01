//! Symmetry's points without a mirror partner, as small squares
//! while a tool is live: the Symmetry Tool's, and the unpaired warning when a
//! tool starts (section 8).
//!
//! Many are drawn by the graphics card, from the list the falloff's dots use
//! (`falloff_marks_gpu.rs`), so a big mesh shows them all. As egui shapes they
//! stopped at the first 10,000.
use super::falloff_drag::MARKS_ON_CARD;
use super::falloff_marks_gpu::{FalloffMarksMemo, Look, Marks, MarksPaint};
use super::*;
use operandi_core::Item;
use std::sync::Arc;

/// A square's side, in points.
const SIDE: u8 = 6;
/// The most painted one by one where there is no graphics card to do it.
const PAINTED_POINTS: usize = 10_000;

/// The points and the card's lists as last made. Views share them.
#[derive(Default)]
pub(crate) struct UnpairedPointsMemo {
    points: std::cell::RefCell<Arc<[u32]>>,
    lists: FalloffMarksMemo,
}

impl UnpairedPointsMemo {
    /// `unpaired`'s points that are on a mesh of `count` points, as the same
    /// list until they change.
    fn points(&self, unpaired: &[u32], count: usize) -> Arc<[u32]> {
        let mut kept = self.points.borrow_mut();
        let on_mesh = |v: &u32| (*v as usize) < count;
        if !kept.iter().eq(unpaired.iter().filter(|v| on_mesh(v))) {
            *kept = unpaired.iter().copied().filter(on_mesh).collect();
        }
        kept.clone()
    }
}

impl Operandi {
    /// The unpaired points of the active mesh, or nothing (and nothing kept)
    /// when they don't show.
    pub(super) fn draw_unpaired_points(&self, painter: &Painter, r: Rect) {
        let unpaired = &self.editor.symmetry_unpaired;
        let shows = self.editor.session.live.is_some()
            && self.viewport_preferences.show_asymmetries
            && !unpaired.is_empty();
        let Some(item) = self.editor.scene.active().filter(|_| shows) else {
            let memo = &self.unpaired_points_memo;
            memo.lists.release(self.viewport_gpu.as_ref());
            if !memo.points.borrow().is_empty() {
                memo.points.take();
            }
            return;
        };
        let card = (unpaired.len() >= MARKS_ON_CARD).then(|| self.unpaired_paint(r, item));
        if let Some(paint) = card.flatten() {
            painter.add(egui_wgpu::Callback::new_paint_callback(r, paint));
        } else {
            self.paint_unpaired_points(painter, r, item);
        }
    }

    /// `draw_unpaired_points` for the graphics card; `None` without one.
    fn unpaired_paint(&self, r: Rect, item: &Item) -> Option<MarksPaint> {
        let format = self.viewport_gpu.as_ref()?.state.target_format;
        let memo = &self.unpaired_points_memo;
        let points = memo.points(&self.editor.symmetry_unpaired, item.mesh.vertices.len());
        let marks = Marks::Points(&points);
        Some(MarksPaint {
            view: self.drawing_view,
            look: Look::Squares(palette::selection(), SIDE),
            projector: self.camera.projector(r),
            world: self.editor.scene.world_matrix(item.id).ok()?,
            format,
            lists: (memo.lists).lists(item.mesh.shared(), None, marks),
        })
    }

    /// `draw_unpaired_points` as shapes, one by one.
    fn paint_unpaired_points(&self, painter: &Painter, r: Rect, item: &Item) {
        let Ok(world) = self.editor.scene.world_matrix(item.id) else {
            return;
        };
        let colour = palette::selection();
        for &v in self.editor.symmetry_unpaired.iter().take(PAINTED_POINTS) {
            let p = item.mesh.vertices.get(v as usize);
            let at = p.and_then(|&p| self.camera.project(world.transform_point3(p), r));
            if let Some((q, _)) = at {
                let square = Rect::from_center_size(q, Vec2::splat(f32::from(SIDE)));
                painter.rect_filled(square, 0., colour);
            }
        }
    }
}

#[cfg(test)]
#[path = "unpaired_points_tests.rs"]
mod tests;
