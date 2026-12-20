//! Shift+click with a geometry creation tool keeps the step just made and
//! starts a new one with its amounts reset; a drag in the same press shapes
//! the new step at once. Reference: the published mouse standards for
//! geometry creation tools (Shift+click resets the tool and starts a new
//! application of it; Polygon Bevel is its example).
//! Polygon Bevel has worked this way since Jason, 2026-11-09; Jason asked
//! for Extrude to match (2026-12-16), and the rule now covers every
//! creation tool that has a step to keep.
//!
//! Which tools: the creation tools of the middle-click repeat spec (MR-01,
//! `Tool::repeats_on_middle`, the same reference category) plus Twist
//! Bevel. Not Edge Extend, whose Shift+click keeps its values (its own
//! spec, EXT-RS-Q7), nor Smooth Shift and Thicken, which keep their own
//! Shift press (`live_tool_press`). Not Edge Bevel and Edge Chamfer yet:
//! at Width 0 they still make a zero-width strip, so a lone Shift+click
//! would leave one (SSN-Q1, waits for research). With the Screen falloff
//! on, Shift keeps adjusting the same step instead (MN-03.3).
use super::*;

impl Operandi {
    /// Whether a press with `modifiers` keeps the live `tool`'s step and
    /// starts a new one.
    pub(super) fn shift_starts_new_step(
        tool: Tool,
        modifiers: egui::Modifiers,
        screen_rule: bool,
    ) -> bool {
        let shift_only = modifiers.shift
            && !modifiers.ctrl
            && !modifiers.alt
            && !modifiers.command
            && !modifiers.mac_cmd;
        shift_only && !screen_rule && shift_click_new_step_tool(tool)
    }

    /// Keeps the step, starts a fresh one and returns the drag that shapes
    /// it: along `handle` when the press was on one, else the tool's own
    /// drag away from the handles. A refusal (a preview error to fix
    /// first) changes nothing and says why on the status line.
    pub(super) fn shift_new_step_press(
        &mut self,
        tool: Tool,
        handle: Option<usize>,
    ) -> input::GestureKind {
        if !self.run_ok(Command::Continue) {
            return input::GestureKind::Blocked;
        }
        // A fresh Extrude makes its zero-distance extrusion on the press,
        // as its first press does (DT-Q10).
        let fresh_extrude = tool == Tool::Extrude
            && self
                .editor
                .session
                .live
                .as_ref()
                .is_some_and(|l| !l.applied)
            && !self.editor.i2_active();
        if fresh_extrude && !self.start_fresh_extrude() {
            return input::GestureKind::Blocked;
        }
        let handle = handle.unwrap_or(match tool {
            // DT-10 (measured on Polygon Bevel): its new step hauls faster.
            Tool::Bevel => OFF_HANDLE_NEW_STEP,
            Tool::Extrude => EXTRUDE_FREE_HANDLE,
            Tool::VertexBevel => VERTEX_BEVEL_FREE_HANDLE,
            _ => OFF_HANDLE,
        });
        self.capture_drag(handle, tool, None)
    }
}

/// The tools whose Shift+click starts a new step here (module comment).
pub(crate) fn shift_click_new_step_tool(tool: Tool) -> bool {
    tool == Tool::TwistBevel
        || (tool.repeats_on_middle()
            && !matches!(tool, Tool::EdgeExtend | Tool::EdgeBevel | Tool::EdgeChamfer)
            && !tool.is_smooth_shift())
}
