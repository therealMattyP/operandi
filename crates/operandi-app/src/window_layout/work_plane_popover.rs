//! Work Plane Settings, a pinnable popover (Jason, 2026-12-25;
//! `option_popovers.rs` opens, pins and closes it). A short list: the
//! reference's entries in its order and with its names (GS-20/21), then
//! Work Plane Opacity, which is ours (Jason, 2026-12-25). Rotate,
//! Offset and Edit open dialogs (`viewport/work_plane_dialogs.rs`). Ground X/Z
//! Axes and Actual Plane Badge are in Viewport Properties > Visibility.
use crate::*;

impl Operandi {
    pub(crate) fn work_plane_popover_rows(&mut self, ui: &mut Ui) {
        self.work_plane_command_rows(ui);
        self.work_plane_change_rows(ui);
        self.work_plane_tool_row(ui);
        self.align_to_screen_row(ui);
        ui.separator();
        crate::form::rows::check(ui, "Draw Axes", &mut self.axes)
            .on_hover_text("Draw the work plane's own axes");
        ui.separator();
        self.work_plane_bookmark_rows(ui);
        // GS-22: the same page as Preferences > Input > Grid and Work Plane.
        if crate::form::rows::button(ui, "Grid and Work Plane Settings")
            .on_hover_text("Open Preferences at Input > Grid and Work Plane")
            .clicked()
        {
            self.open_preferences_page(crate::preferences::Page::Grid);
        }
        self.work_plane_opacity_row(ui);
    }

    /// Reset and Align. UIC-22/160: the keys shown are the editable
    /// shortcuts, and the buttons run the same commands as those keys.
    fn work_plane_command_rows(&mut self, ui: &mut Ui) {
        for (label, tip, line) in [
            (
                "Reset Work Plane",
                "Back to the automatic plane, which follows the view",
                "operandi.workPlane.reset",
            ),
            (
                "Align Work Plane to Selection",
                "Fits the selection or visible polygons",
                operandi_core::workplane_fit::ALIGN_TO_SELECTION,
            ),
        ] {
            // The labels are also the Input Map's names for these keys.
            let key = self
                .shortcut_binding(label)
                .map(|chord| input::display_chord(chord));
            // In the tooltip too, for a key too long for the button.
            let tip = format!("{label}{}\n{tip}", self.shortcut(label));
            if crate::form::rows::button_with_hint(ui, label, key.as_deref())
                .on_hover_text(tip)
                .clicked()
            {
                self.execute(line);
            }
        }
    }

    /// GS-43: a tool, so its button stays lit while it's on.
    fn work_plane_tool_row(&mut self, ui: &mut Ui) {
        let on = self.work_plane_tool_on();
        if crate::form::rows::toggle_button(ui, "Work Plane Tool", on)
            .on_hover_text(
                "Place the work plane with handles in the view. Nothing changes until you untick Preview in Tool Properties",
            )
            .clicked()
        {
            self.execute("operandi.workPlane.tool");
        }
    }

    /// The same setting as in Preferences > Display.
    fn work_plane_opacity_row(&mut self, ui: &mut Ui) {
        use crate::form::{Unit, rows};
        let before = self.viewport_preferences;
        let v = &mut self.viewport_preferences;
        rows::number_d(
            ui,
            "Work Plane Opacity",
            &mut v.workplane_opacity,
            crate::viewport_preferences::ViewportPreferences::default().workplane_opacity,
            Unit::Percent,
            0..=100,
            "How strongly the work plane grid draws. Ground grid and tool handles are unaffected.",
        );
        if self.viewport_preferences != before
            && let Err(error) = self
                .viewport_preferences
                .save(&self.environment.paths().viewport_display())
        {
            self.status =
                format!("Work plane display changed; could not save display preference: {error}");
        }
    }
}
