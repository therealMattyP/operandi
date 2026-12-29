//! #145 (Leo, 2026-11-29): under the Automatic Action Center a press off
//! the transform tool's handle puts the centre where it lands (C-AUTO,
//! `place_center_press`), and dragging on moves only the centre: the
//! handle follows the pointer, snapped live to points, edges, polygons or
//! the grid when Snapping is on, and nothing in the scene moves. A press
//! on the handle still works the tool. *Provisional*: AC-RULES v6 has the
//! same press drag the tool; None and Screen keep that rule.
use super::*;

impl Operandi {
    /// The press that starts a centre drag with transform tool `tool` on:
    /// the centre goes where the press lands (snapped), as a plain click
    /// does. What was done before the press is kept as its own step.
    pub(super) fn begin_center_drag(
        &mut self,
        tool: Tool,
        pos: Pos2,
        r: Rect,
    ) -> input::GestureKind {
        // RBQ-1: the selection's depth in a view without perspective.
        let height_from = self.press_depth_from(pos, r);
        let Some(point) = self.center_press_point(height_from, pos, r) else {
            return input::GestureKind::Blocked;
        };
        self.keep_drags_before_press(tool);
        // One snap search for the whole drag, built at the press.
        self.snap_session = Default::default();
        if !self.move_dragged_center(point, pos, r) {
            self.end_center_drag();
            return input::GestureKind::Blocked;
        }
        // RBQ-2: the press, not the drag after it, sets the main axis.
        self.press_main_axis(pos, r);
        input::GestureKind::CenterDrag { height_from }
    }

    /// The pointer moved to `pos` during a centre drag.
    pub(super) fn center_drag_move(&mut self, height_from: DVec3, pos: Pos2, r: Rect) {
        if let Some(point) = self.center_press_point(height_from, pos, r) {
            self.move_dragged_center(point, pos, r);
        }
    }

    /// The release: the centre stays where it is; the snap search and its
    /// markers go.
    pub(super) fn end_center_drag(&mut self) {
        self.snap_session = Default::default();
        self.snap_marker = None;
        self.snap_reticle = None;
    }

    fn move_dragged_center(&mut self, point: DVec3, pos: Pos2, r: Rect) -> bool {
        // RBQ-3: a snap target wins; otherwise the 5 mm step.
        let snap = self.snap_dragged_center(point, pos, r);
        let point = self.stored_center(point, snap);
        let moved = self.run_ok(Command::SetActionCenter(point));
        if moved {
            self.placed_status();
        }
        moved
    }
}
