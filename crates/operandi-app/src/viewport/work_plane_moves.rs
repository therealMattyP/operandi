//! Moving the work plane by hand (Work Plane spec WP-29..33, WP-71): the
//! handlers behind the command lines and default keys (registered in
//! `commands/work_plane_commands.rs`) and the Rotate, Offset and Edit
//! dialogs (`work_plane_dialogs.rs`). The maths is in
//! `operandi_core::workplane_edit`; every change is one
//! `Command::Workplane`, so one undo step (Jason, 2026-12-06).
use super::*;
use operandi_core::workplane_edit as edit;

impl Operandi {
    /// The plane as it acts now: the fixed one, or the automatic one on
    /// the view's major plane.
    pub(crate) fn current_workplane(&self) -> operandi_core::Workplane {
        let view_plane = self.units_preferences.view_plane(self.camera.basis().3);
        let mut plane = edit::effective(&self.editor.scene.workplane, view_plane);
        plane.center = self.workplane_center();
        plane
    }
    /// Make `plane` the work plane (one undo step when it changes) and say
    /// `what` happened. A placed plane shows its grid; back to automatic
    /// hides it, so the Work Plane button turns fully off.
    pub(crate) fn set_workplane(&mut self, plane: operandi_core::Workplane, what: &str) {
        if plane != self.editor.scene.workplane && !self.run_ok(Command::Workplane(plane)) {
            return;
        }
        self.status = what.into();
        if self.editor.scene.workplane == operandi_core::Workplane::default() {
            self.hide_automatic_workplane();
        } else {
            self.show_workplane();
        }
        self.face_work_plane();
    }

    pub(crate) fn workplane_error(&mut self, message: &str) {
        self.status = message.into();
        self.last_failure = Some(message.into());
    }

    /// The surface point under the pointer and its normal facing the eye.
    fn surface_under_pointer(&self) -> Option<(DVec3, DVec3)> {
        if self.is_uv_view(self.active_view) {
            return None;
        }
        let r = self.nav_rect();
        let pointer = self
            .frame_ctx
            .as_ref()
            .map_or(self.nav_pointer, Context::pointer_hover_pos);
        let p = pointer.filter(|p| r.contains(*p))?;
        // WP-29 uses what the viewport shows, including Mesh Stack
        // results. The picked triangle does not need a Base Mesh index.
        let shown = self.editor.shown_display();
        let scene = shown.as_ref().unwrap_or(&self.editor.scene);
        self.surface_cache
            .get(scene, &self.subdivision_cache)
            .pick_point_normal(&self.camera, p, r)
    }
    /// `operandi.workPlane.alignToGeometry` (WP-29, Home): onto the
    /// surface under the pointer; nothing there does nothing.
    pub(crate) fn align_workplane_to_geometry(&mut self) {
        let fitted = self
            .surface_under_pointer()
            .and_then(|(p, n)| edit::on_surface(&self.current_workplane(), p, n));
        match fitted {
            Some(plane) => self.set_workplane(plane, "Work plane aligned to the surface"),
            None => self.status = "Align Work Plane to Geometry: point at a surface".into(),
        }
    }
    /// `operandi.workPlane.offsetToSurface` (WP-88, Alt+O): an unturned plane
    /// facing the view, as high as the surface point under the pointer.
    pub(crate) fn offset_workplane_to_surface(&mut self) {
        match self.surface_under_pointer() {
            Some((point, _)) => {
                let plane = edit::unturned_at(point, self.camera.basis().3);
                self.set_workplane(plane, "Work plane moved to the surface");
            }
            None => self.status = "Offset Work Plane to Surface: point at a surface".into(),
        }
    }
    /// `operandi.workPlane.alignToView` (WP-29b, Ctrl+Home): facing the
    /// view through the point it orbits (provisional, WP-Q6).
    pub(crate) fn align_workplane_to_view(&mut self) {
        let (_, _, up, forward) = self.camera.basis();
        if let Some(plane) = edit::facing_view(forward, up, self.camera.target) {
            self.set_workplane(plane, "Work plane faces the view");
        }
    }
    /// `operandi.workPlane.rotate` (WP-30).
    pub(crate) fn rotate_workplane(&mut self, axis: usize, degrees: f64) {
        let plane = edit::rotated(&self.current_workplane(), axis, degrees);
        let name = ["X", "Y", "Z"][axis.min(2)];
        self.set_workplane(
            plane,
            &format!("Work plane turned {degrees}° about its {name}"),
        );
    }
    /// `operandi.workPlane.offset` (WP-31).
    pub(crate) fn offset_workplane(&mut self, axis: usize, metres: f64) {
        let plane = edit::offset(&self.current_workplane(), axis, metres);
        let name = ["X", "Y", "Z"][axis.min(2)];
        self.set_workplane(
            plane,
            &format!("Work plane moved {metres} m along its {name}"),
        );
    }
    /// `operandi.workPlane.walk` (WP-33, Page Up / Down): one grid step
    /// along the normal (provisional, WP-Q8: the view's grid spacing).
    pub(crate) fn walk_workplane(&mut self, out: bool) {
        let current = self.current_workplane();
        let step = crate::grid::spacing_along(
            &self.camera,
            self.nav_rect(),
            current.normal(),
            current.center,
        );
        let plane = edit::walked(&current, if out { step } else { -step });
        let way = if out { "out" } else { "in" };
        self.set_workplane(plane, &format!("Work plane walked {way} {step} m"));
    }
    /// `operandi.workPlane.edit` (WP-32): the typed centre (metres) and
    /// angles (degrees, Y then X then Z); all zero is automatic (WP-14).
    pub(crate) fn edit_workplane(&mut self, center: DVec3, degrees: DVec3) {
        match edit::from_edit_values(center, degrees) {
            Some(plane) => self.set_workplane(plane, "Work plane set"),
            None => self.workplane_error("Work plane: the values must be finite numbers"),
        }
    }
}
