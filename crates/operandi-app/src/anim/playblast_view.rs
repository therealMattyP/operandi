//! Which view a playblast records (#2867).
//!
//! The active one when it is a 3D view, else another 3D view on screen.
//! The job keeps to that view: which view is active doesn't change for it,
//! and activating another one meanwhile doesn't change what is recorded.

use crate::*;
use operandi_layout::Pane;

/// The status when no 3D view can be recorded.
const NO_VIEW: &str = "it needs a 3D view on screen in the main window";
/// The status when the recorded view goes away before the last frame.
const VIEW_GONE: &str = "stopped, the 3D view it was recording is no longer on screen";

impl Operandi {
    /// The view a playblast started now records. A `transparent` one reads
    /// the view's own picture, so its view may be in a floating window; any
    /// other is cut out of a picture of the main window.
    pub(super) fn playblast_view(&self, transparent: bool) -> std::result::Result<u32, String> {
        let is_3d = |view: u32| {
            self.views.view_pane(view) == Some(Pane::Viewport(view)) && !self.is_uv_view(view)
        };
        let in_main = |view: u32| self.views.window_of(Pane::Viewport(view)).is_none();
        let active = self.active_view;
        if is_3d(active) && (transparent || in_main(active)) {
            return Ok(active);
        }
        // `corner.areas` holds the main window's views drawn last frame:
        // not those in a hidden tab or behind a maximised one.
        let mut drawn = self.corner.areas.keys().copied();
        drawn
            .find(|&view| is_3d(view) && in_main(view))
            .ok_or_else(|| NO_VIEW.into())
    }

    /// Run `f` with `view`'s camera, display and rectangle as the active
    /// view's, then make the view that was active the active one again.
    pub(super) fn with_playblast_view<T>(
        &mut self,
        view: u32,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let active = self.active_view;
        self.activate_view(view);
        let result = f(self);
        self.activate_view(active);
        result
    }

    /// Where the recorded view is in the main window, and the camera
    /// frame's place in it when it looks through a camera.
    pub(super) fn playblast_rects(
        &mut self,
        view: u32,
    ) -> std::result::Result<(Rect, Option<Rect>), String> {
        if !self.corner.areas.contains_key(&view) || self.is_uv_view(view) {
            return Err(VIEW_GONE.into());
        }
        Ok(self.with_playblast_view(view, |a| {
            (a.viewport_rect, a.camera_view_picture(a.viewport_rect))
        }))
    }

    /// Put back the camera the recorded view had before the job.
    pub(super) fn restore_playblast_camera(&mut self, view: u32, camera: crate::camera::Camera) {
        if view == self.active_view {
            self.camera = camera;
        } else if let Some(saved) = self.cameras.get_mut(&view) {
            *saved = camera;
        }
    }
}
