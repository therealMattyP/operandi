//! The plane and centre a newly placed point lands on: the work plane, moved
//! by Locked Plane Offset, and the depth a view without perspective keeps.
use super::*;

impl Operandi {
    /// `operandi.workPlane.alignToSelection` (WP-11, WP-20..28; issue
    /// #142): fix the work plane onto the selection, turned to face it
    /// (`workplane_fit`). With nothing selected it still fixes a plane
    /// (WP-13, WP-27).
    pub(crate) fn align_workplane_to_selection(&mut self) {
        let view_plane = self.units_preferences.view_plane(self.camera.basis().3);
        let plane = operandi_core::workplane_fit::fit_workplane(&self.editor.scene, view_plane);
        self.set_workplane(plane, "Work plane aligned to the selection");
    }
    /// `operandi.workPlane.reset` (WP-40): back to the automatic plane
    /// through the origin, as Work Plane Settings > Reset Work Plane.
    pub(crate) fn reset_workplane(&mut self) {
        self.set_workplane(
            operandi_core::Workplane::default(),
            "Work plane back to automatic",
        );
    }
    /// The top bar's Work Plane button (WP-10..12): grey (automatic) aligns
    /// the plane to the selection and shows its grid, lit (fixed) resets it
    /// and hides the grid.
    pub(crate) fn toggle_workplane(&mut self) {
        if self.editor.scene.workplane.fixed {
            self.execute("operandi.workPlane.reset");
        } else {
            self.execute(operandi_core::workplane_fit::ALIGN_TO_SELECTION);
        }
    }
    /// Toggle Work Plane Display (SC-073): shows the work plane's grid in
    /// this view, or hides it here when the view draws it. Other views keep
    /// theirs, and the plane itself stays where it is.
    pub(crate) fn toggle_workplane_display(&mut self) {
        use crate::view::view_display::WorkPlaneShow;
        let plane = &self.editor.scene.workplane;
        let moved = plane.fixed || plane.center != DVec3::ZERO;
        let drawing = &mut self.display.settings.drawing;
        if drawing.work_plane_grid(moved) {
            drawing.work_plane = WorkPlaneShow::Never;
        } else {
            // Asked for by key, the automatic plane's grid draws too,
            // until the work plane is next turned off.
            drawing.work_plane = if moved {
                WorkPlaneShow::Active
            } else {
                WorkPlaneShow::Always
            };
        }
    }
    /// Turn on the work plane's grid in the current view.
    pub(crate) fn show_workplane(&mut self) {
        use crate::view::view_display::WorkPlaneShow;
        let drawing = &mut self.display.settings.drawing;
        if drawing.work_plane == WorkPlaneShow::Never {
            drawing.work_plane = WorkPlaneShow::Active;
        }
    }

    /// The automatic work plane draws no grid in any view (Jason,
    /// 2026-12-25: off means only the ground grid).
    pub(super) fn hide_automatic_workplane(&mut self) {
        use crate::view::view_display::WorkPlaneShow;
        let others = self.displays.values_mut().map(|d| &mut d.settings);
        for settings in others.chain([&mut self.display.settings]) {
            if settings.drawing.work_plane == WorkPlaneShow::Always {
                settings.drawing.work_plane = WorkPlaneShow::Active;
            }
        }
    }

    /// The plane this view draws on: 0 XZ, 1 YZ, 2 XY. In a flat view
    /// turned onto a fixed work plane that is counted in the work plane's
    /// axes (`Camera::plane_normal`): Top draws on the plane itself, Front
    /// on the one through its centre that faces the view (WP-98).
    pub(crate) fn actual_plane(&self) -> u8 {
        if let Some(turned) = self.camera.turned() {
            return self.camera.plane_faced(turned.axes);
        }
        self.world_plane()
    }
    /// `actual_plane` as the nearest of the world's own planes, for tools
    /// that start on one of those.
    pub(crate) fn world_plane(&self) -> u8 {
        if self.camera.turned().is_some() {
            return self.camera.plane_faced(glam::DMat3::IDENTITY);
        }
        if self.editor.scene.workplane.fixed {
            return self.editor.scene.workplane.plane;
        }
        self.units_preferences.view_plane(self.camera.basis().3)
    }
    /// The work plane's centre: the scene's, moved along the plane's normal
    /// by Locked Plane Offset while Lock Preferred Plane holds it.
    pub(crate) fn workplane_center(&self) -> DVec3 {
        let w = &self.editor.scene.workplane;
        let u = &self.units_preferences;
        if w.fixed || !u.lock_preferred {
            return w.center;
        }
        let normal = match u.preferred_plane {
            1 => DVec3::X,
            2 => DVec3::Z,
            _ => DVec3::Y,
        };
        w.center + normal * u.locked_offset
    }
    /// Where the plane for a newly placed point passes when it extends
    /// `from` (the current point of a sketch or curve). In a view without
    /// perspective (Top, Front, Left ... and free Orthographic) the plane
    /// goes through `from`, so the coordinate along the view's depth keeps
    /// the previous point's value and only the two in-view axes come from
    /// the pointer: a leg drawn in Front and continued in Left stays off
    /// the centre line. Perspective views, a fixed work plane, a locked
    /// preferred plane or no `from` keep the work plane's centre. Only the
    /// depth moves: the in-plane axes stay the work plane's, so Coordinate
    /// Rounding still steps from the grid's origin, not from `from`.
    pub(crate) fn placement_center(&self, from: Option<DVec3>) -> DVec3 {
        let mut center = self.workplane_center();
        let w = &self.editor.scene.workplane;
        if let Some(p) = from
            && self.camera.view != View::Perspective
            && !w.fixed
            && !self.units_preferences.lock_preferred
            && p.is_finite()
        {
            // The plane's normal axis: 0 XZ → Y, 1 YZ → X, 2 XY → Z.
            let depth = match self.actual_plane() {
                1 => 0,
                2 => 2,
                _ => 1,
            };
            center[depth] = p[depth];
        }
        center
    }
}
