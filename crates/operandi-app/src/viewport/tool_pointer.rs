//! When a view shows the tool pointer (spec MPT-08..10, MPT-17;
//! `mode_pointer.rs` draws it): with a tool on, in every mode, away from
//! what the tool can grab and between presses. The UV views' part is in
//! `uv_view/uv_pointer.rs`.
use super::*;

impl Operandi {
    /// Whether the tool that is on shows the tool pointer in 3D views
    /// (MPT-08). A tool working on UVs shows it in the UV views instead.
    pub(super) fn tool_pointer_shows(&self) -> bool {
        self.tool_on_in_3d() && !self.pointer_kept_plain() && !self.uv_tool_live()
    }

    /// A playblast or a picker has the view, so the pointer stays the arrow.
    pub(super) fn pointer_kept_plain(&self) -> bool {
        self.playblasting() || self.strip_pick.picking || self.editor.session.rig_clay
    }

    /// Whether a press at `at` would take a handle or a placed point rather
    /// than use the tool from empty space: the tests the presses make, so
    /// the arrow shows exactly where something answers (MPT-09, MPT-17).
    pub(super) fn on_a_tool_handle(&self, at: Pos2, r: Rect) -> bool {
        self.handle_hit(at, r).is_some()
            || self.center_grip_hit(at, r).is_some()
            || self.axis_handle_hit(at, r).is_some()
            || self.falloff_hit(at, r).is_some()
            || self.meshop_handle_hit(at, r).is_some()
            || self.tangent_hit(at, r).is_some()
            || self.item_handle_hit(at, r).is_some()
            || self.bend_hit(at, r).is_some()
            || self.bend_box_hit(at, r).is_some()
            || self.spiral_hit(at, r).is_some()
            || self.pen_hit(at, r).is_some()
            || self.tube_hit(at, r).is_some()
            || self.draw_point_hit(at, r)
    }

    /// MPT-10: the tool's own left press hides the pointer until the
    /// release, whether or not the mouse moves.
    pub(super) fn tool_press_hides_pointer(&self) -> bool {
        self.tool_pointer_shows()
            && self.navigation.as_ref().is_some_and(|g| {
                g.button == PointerButton::Primary
                    && !matches!(
                        g.kind,
                        input::GestureKind::Navigate(_)
                            | input::GestureKind::Select
                            | input::GestureKind::Lasso(..)
                    )
            })
    }
}
