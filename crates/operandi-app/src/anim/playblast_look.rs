//! Which look a playblast records unselected meshes in (Jason 2026-12-29).
//!
//! New views draw inactive meshes in Wireframe so the one being worked on
//! stands out. A playblast is about the whole shot, so while it records
//! every mesh draws like the active ones, unless the user chose the
//! inactive meshes' look themselves. What's saved and shown in
//! Viewport Properties doesn't change.

use crate::*;

impl Operandi {
    /// Called for each 3D view before it draws, so a finished or cancelled
    /// playblast lets go of the look on its own.
    pub(crate) fn choose_playblast_look(&mut self) {
        self.display.settings.recording_one_look =
            self.playblasting() && !self.display.inactive_style_chosen(&self.viewport_presets());
    }
}
