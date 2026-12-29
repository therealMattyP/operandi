//! The placement press's view side (AC rewrite step 7): the one rule the
//! left press (`place_center_press`, `begin_center_drag`) and the right
//! press (UIC-320, `right_press_center.rs`) both place a centre by. The
//! rule itself is core's `center_placement.rs`; this hands it the view.
//!
//! - RBQ-1: in a view without perspective the centre keeps the
//!   selection's depth, not its own (`press_depth_from`).
//! - RBQ-2: in a Perspective view Automatic's main axis becomes the axis
//!   of the handle that points most along the view (`press_main_axis`).
//! - RBQ-3: Automatic's and None's centre is stored on a 5 mm step unless
//!   a snap put it somewhere; Screen's is exact (`stored_center`).
use super::*;
use operandi_core::{ACTION_AXIS_NAMES, PressPlane, PressView};

impl Operandi {
    /// The view as a press at `pos` sees it.
    fn press_view(&self, pos: Pos2, r: Rect) -> PressView {
        let (origin, direction) = self.camera.ray(pos, r);
        PressView {
            origin,
            direction,
            forward: self.camera.basis().3,
            orthographic: self.camera.view != View::Perspective,
        }
    }

    /// The work plane this view draws on (XZ, YZ or XY through the work
    /// plane's centre).
    fn press_plane(&self) -> PressPlane {
        // The world axis square to each plane.
        let normal = [1, 0, 2][self.actual_plane().min(2) as usize];
        PressPlane {
            normal,
            height: self.workplane_center()[normal],
        }
    }

    /// RBQ-1: the centre a press at `pos` keeps its depth from: the
    /// selection's own centre in a view without perspective, the centre
    /// as it is now (with what the tool has moved it by) in a Perspective
    /// view.
    pub(super) fn press_depth_from(&self, pos: Pos2, r: Rect) -> DVec3 {
        let current = self.transform_handle_center();
        match self.editor.selection_centre() {
            Some(selection) => self.press_view(pos, r).depth_from(selection, current),
            None => current,
        }
    }

    /// Where a press at `pos` puts the tool's centre, before any snap or
    /// step: on the work plane this view draws on, taking the two
    /// coordinates in the plane from the hit and the third from `center`
    /// (`press_depth_from`). `None` when the press meets neither the plane
    /// nor the view plane at the centre's depth.
    pub(crate) fn center_press_point(&self, center: DVec3, pos: Pos2, r: Rect) -> Option<DVec3> {
        if let Some(turned) = self.camera.turned() {
            // The same rule along the work plane's axes, from its centre.
            let view = self.press_view(pos, r);
            let view = PressView {
                origin: turned.numbers_of(view.origin),
                direction: turned.axes.transpose() * view.direction,
                forward: turned.axes.transpose() * view.forward,
                ..view
            };
            let plane = PressPlane {
                height: 0.,
                ..self.press_plane()
            };
            let point = view.point(plane, turned.numbers_of(center))?;
            return Some(turned.to_world(point));
        }
        self.press_view(pos, r).point(self.press_plane(), center)
    }

    /// RBQ-3: the centre to store for a press that landed at `point`,
    /// with `snap` the snap target it found, if any.
    pub(super) fn stored_center(&self, point: DVec3, snap: Option<DVec3>) -> DVec3 {
        self.editor.action_context.stored_press(point, snap)
    }

    /// RBQ-2: after a press at `pos` placed Automatic's centre in a
    /// Perspective view, its main axis becomes the handle axis that
    /// points most along the view; the status line names it. Nothing in
    /// other views or under other Action Centers.
    pub(super) fn press_main_axis(&mut self, pos: Pos2, r: Rect) {
        if !self.editor.action_context.has_main_axis() {
            return;
        }
        let Some(frame) = self.transform_handle_frame() else {
            return;
        };
        let Some(axis) = self.press_view(pos, r).main_axis(frame.basis) else {
            return;
        };
        if self.run_ok(Command::SetActionMainAxis(axis as u8)) {
            self.placed_status();
        }
    }

    /// The status line after a centre was placed or dragged: it names
    /// Automatic's main axis while the press has set one (RBQ-2).
    pub(super) fn placed_status(&mut self) {
        if let Some(axis) = self.editor.main_axis() {
            self.status = format!("Center placed; main axis {}", ACTION_AXIS_NAMES[axis]);
        }
    }
}
