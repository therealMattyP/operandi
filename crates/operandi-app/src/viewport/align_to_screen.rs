//! Align to Screen (GS-40..40d): with the automatic work plane, a new
//! point lands on a plane that faces the view and runs through the
//! automatic plane's centre, for freehand drawing in space. An app
//! setting, not the scene's. The drawn grid stays on the automatic plane.
//!
//! Only tools that place points use it (Pen, the curve and sketch tools,
//! Create Vertex, Topology Pen, the path tools). How it acts on shapes and
//! tool centres wasn't measured, so those keep the automatic plane
//! (docs/questions/work-plane-align-to-screen.md).
use super::*;

/// How square to an axis a view must look at the automatic plane for the
/// two planes to be the same.
const SAME_PLANE: f64 = 1. - 1e-9;

impl Operandi {
    /// The normal of the facing plane while Align to Screen acts; `None`
    /// with it off, with a fixed plane, and where the view already looks
    /// straight at the automatic plane (Top on the ground), which keeps
    /// Coordinate Rounding there.
    pub(crate) fn facing_normal(&self) -> Option<DVec3> {
        if !self.units_preferences.align_to_screen || self.editor.scene.workplane.fixed {
            return None;
        }
        let forward = self.camera.basis().3;
        let own = crate::primitive_input::plane_normal(self.actual_plane());
        (forward[own].abs() < SAME_PLANE).then_some(forward)
    }

    /// Where a point placed or dragged at `pos` lands on the drawing plane
    /// through `through`. The facing plane doesn't lie on the grid, so
    /// Coordinate Rounding leaves its points alone.
    pub(crate) fn placed_point(&self, pos: Pos2, r: Rect, through: DVec3) -> Option<DVec3> {
        match self.facing_normal() {
            Some(normal) => self.camera.normal_point(pos, r, normal, through),
            None => self.work_point(pos, r, self.actual_plane(), through),
        }
    }

    /// Turn Align to Screen on or off and keep it for the next launch.
    pub(crate) fn set_align_to_screen(&mut self, on: bool) {
        self.units_preferences.align_to_screen = on;
        let path = self.environment.paths().units_preferences();
        self.status = match self.units_preferences.save(&path) {
            Ok(()) => format!("Align to Screen {}", if on { "on" } else { "off" }),
            Err(error) => format!("Align to Screen changed; could not save it: {error}"),
        };
    }

    /// `operandi.workPlane.alignToScreen [on|off]`; without a word it flips.
    pub(crate) fn align_to_screen_command(&mut self, word: &str) {
        match word {
            "" => self.set_align_to_screen(!self.units_preferences.align_to_screen),
            "on" => self.set_align_to_screen(true),
            "off" => self.set_align_to_screen(false),
            _ => self.workplane_error("Usage: operandi.workPlane.alignToScreen [on|off]"),
        }
    }

    pub(crate) fn align_to_screen_row(&mut self, ui: &mut Ui) {
        let mut on = self.units_preferences.align_to_screen;
        let row = crate::form::rows::check(ui, "Align to Screen", &mut on);
        row.on_hover_text(
            "New points land on a plane facing the view instead of the automatic work plane. A fixed plane isn't affected, and the grid doesn't turn.",
        );
        if on != self.units_preferences.align_to_screen {
            let word = if on { "on" } else { "off" };
            self.execute(&format!("operandi.workPlane.alignToScreen {word}"));
        }
    }
}
