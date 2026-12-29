//! Boxes on top (NG-76b): the boxes a drag moves are drawn above the rest
//! of the page, with their ports and the wires that end on them, and take
//! the pointer first. They stay there after the drop, until the next drag.
//! Selected boxes are on top instead, for as long as they are selected
//! (NG-76c).
//! A frame and a note stay behind; what a frame carries comes up. Kept in
//! `CanvasState`: never saved, never an undo step.
use super::gesture::CanvasState;
use super::model::{BoxId, CanvasBox, CanvasModel, Display, Wire};
use std::collections::BTreeSet;

/// Whether a box can come up: a frame and a note stay behind.
fn comes_up(b: &CanvasBox) -> bool {
    !matches!(b.display, Display::Frame | Display::Note)
}

impl CanvasState {
    /// The boxes drawn and hit above the others now: the selected ones and
    /// those being dragged, else the last dragged.
    pub(super) fn on_top(&self, model: &CanvasModel) -> BTreeSet<BoxId> {
        let selected = model.boxes.iter().filter(|b| b.selected && comes_up(b));
        let mut up: BTreeSet<BoxId> = selected.map(|b| b.id.clone()).collect();
        if up.is_empty() || self.dragged_box().is_some() {
            up.extend(self.lifted.iter().cloned());
        }
        up
    }

    /// Lifts the boxes the current drag moves, instead of the last drag's.
    /// Between drags the last ones stay up.
    pub(super) fn lift_dragged(&mut self, model: &CanvasModel) {
        let Some(id) = self.dragged_box() else {
            return;
        };
        let moved = self.followers();
        self.lifted = std::iter::once(id)
            .chain(moved.into_iter().map(|(id, _)| id))
            .filter(|id| {
                model
                    .index_of(id)
                    .is_some_and(|i| comes_up(&model.boxes[i]))
            })
            .collect();
    }
}

/// `model` with the `lifted` boxes last, so they are drawn over the others
/// and win hits over them; `None` when it is already so.
pub(super) fn lifted_last(model: &CanvasModel, lifted: &BTreeSet<BoxId>) -> Option<CanvasModel> {
    let up = |i: &usize| lifted.contains(&model.boxes[*i].id);
    let first = (0..model.boxes.len()).find(up)?;
    if (first..model.boxes.len()).all(|i| up(&i)) {
        return None;
    }
    let mut m = model.clone();
    // A stable sort: each part keeps its own order.
    m.boxes.sort_by_key(|b| lifted.contains(&b.id));
    Some(m)
}

/// Whether wire `w` comes up with the `lifted` boxes: it ends on one.
pub(super) fn wire_lifted(w: &Wire, lifted: &BTreeSet<BoxId>) -> bool {
    lifted.contains(&w.from.node) || lifted.contains(&w.to.node)
}
