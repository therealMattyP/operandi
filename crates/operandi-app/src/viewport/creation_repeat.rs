//! Middle-click repeat for the geometry creation tools (middle-click repeat
//! spec v1, MR-01..07, 2026-12-02; Polygon Bevel first, Jason 2026-12-02):
//! a plain middle press keeps the step just made and starts the next step of
//! the same tool, with the same values, on what that step left selected (the
//! new caps, edges or points), shown at once. A click stops there (one more
//! identical step); a drag then keeps shaping the new step from those
//! values. The press and its drag are one tweak, like a Shift+drag (the
//! press holds the pointer in `non_primary_press`), and each repeat is its
//! own undo step.
//!
//! Smooth Shift and Thicken keep their own middle click (the drag layer's
//! `HaulClick::CloneSmoothShift`), which already repeats them.
use super::*;

/// The status line when a middle press finds no step to repeat (MR-06,
/// provisional MR-Q3: a click does nothing rather than make an empty
/// step; a drag acts as a left drag, DT-06).
pub(crate) const NOTHING_TO_REPEAT: &str = "Nothing to repeat yet: drag or type a value first";

/// The status line when the last step left nothing selected. A repeat on
/// nothing would act on every element (the tools' empty-selection rule).
/// Not for Edge Chamfer, which selects nothing after every step: its
/// repeat chamfers every edge, as the reference's (MR-03a; Jason chose
/// it, 2026-12-02).
pub(crate) const NOTHING_LEFT_SELECTED: &str =
    "Nothing to repeat on: the last step left nothing selected";

impl Operandi {
    /// Whether a middle press with `modifiers` repeats the live tool: a
    /// plain press with a creation tool that repeats (MR-02), not under the
    /// Screen falloff's rule (as the Shift+click bevel, MN-03.3). Navigation
    /// presets that claim the button were asked first.
    pub(crate) fn creation_repeat_applies(
        &self,
        button: PointerButton,
        modifiers: egui::Modifiers,
    ) -> bool {
        button == PointerButton::Middle
            && modifiers.is_none()
            && self
                .editor
                .session
                .live
                .as_ref()
                .is_some_and(|l| l.tool.repeats_on_middle() && !l.tool.is_smooth_shift())
            && !self.screen_fresh_rule()
    }

    /// Keeps the step, starts the next with the same values and returns
    /// the drag that shapes it. When there is nothing to repeat, or the
    /// tool refuses the repeat, nothing changes and the status line says
    /// why. A tool with a middle drag-layer row (Edge Bevel and Edge
    /// Chamfer: Depth) repeats only on a click; its middle drag changes
    /// that value on the current step instead (DT-05, measured: one step,
    /// the Width kept).
    pub(super) fn creation_repeat_press(&mut self, pos: Pos2, r: Rect) -> input::GestureKind {
        let Some(live) = self.editor.session.live.clone() else {
            return input::GestureKind::Blocked;
        };
        let middle = operandi_core::haul::Button::Middle;
        if self.haul_tool(middle).is_some() {
            return self
                .begin_haul(middle, pos, r, crate::haul_view::HaulClick::Repeat)
                .unwrap_or(input::GestureKind::Blocked);
        }
        match self.repeat_step(&live) {
            Ok(()) => self.repeat_drag(live.tool),
            // DT-06 (measured): with no step made yet, a middle drag acts
            // as a left drag away from the handles. A click without moving
            // still changes nothing (MR-06): the drag only acts once the
            // pointer moves.
            Err(reason) if reason == NOTHING_TO_REPEAT => {
                self.status = reason;
                self.left_drag_off_handles(live.tool)
            }
            Err(reason) => {
                self.status = reason;
                input::GestureKind::Blocked
            }
        }
    }

    /// A middle click on a tool whose middle drag changes a value
    /// (`HaulClick::Repeat`): the repeat, or why not on the status line.
    pub(crate) fn creation_repeat_click(&mut self) {
        let Some(live) = self.editor.session.live.clone() else {
            return;
        };
        if let Err(reason) = self.repeat_step(&live) {
            self.status = reason;
        }
    }

    /// Keeps the step and starts the next with the same values (MR-01), or
    /// says why not and changes nothing.
    fn repeat_step(&mut self, live: &operandi_core::Live) -> std::result::Result<(), String> {
        if self.editor.scene == live.base {
            return Err(NOTHING_TO_REPEAT.to_string());
        }
        if live.tool != Tool::EdgeChamfer && !self.step_left_a_selection(live.tool) {
            return Err(NOTHING_LEFT_SELECTED.to_string());
        }
        self.repeat_trial(live)?;
        // Continue starts the new step with its amounts at zero (Edge
        // Extend's keeps them and shows the new step itself); the repeat
        // puts the step's values back.
        if !self.run_ok(Command::Continue) {
            return Err(self.status.clone());
        }
        if live.tool != Tool::EdgeExtend && !self.run_ok(Command::Preview(live.params.clone())) {
            return Err(self.status.clone());
        }
        Ok(())
    }

    /// Tries the repeat on a copy of the editor, so a refusal (the tool
    /// can't make the same step on the new selection) changes nothing.
    fn repeat_trial(&self, live: &operandi_core::Live) -> std::result::Result<(), String> {
        let mut trial = self.editor.clone();
        trial.dispatch(Command::Continue)?;
        if live.tool != Tool::EdgeExtend {
            trial.dispatch(Command::Preview(live.params.clone()))?;
        }
        Ok(())
    }

    /// The drag a plain left press away from the handles starts for
    /// `tool` (`live_handle_press`): Extrude and Vertex Bevel move their
    /// free handle; the others drive their drag anywhere (DRAG-Q01). The
    /// status line keeps what the press said.
    fn left_drag_off_handles(&mut self, tool: Tool) -> input::GestureKind {
        let handle = match tool {
            Tool::Extrude => EXTRUDE_FREE_HANDLE,
            Tool::VertexBevel => VERTEX_BEVEL_FREE_HANDLE,
            _ => OFF_HANDLE,
        };
        let status = self.status.clone();
        self.capture_drag(handle, tool, Some(status))
    }

    /// Captures `handle` for a drag of `tool`; `keep_status` puts that
    /// text back on the status line after a successful capture.
    pub(super) fn capture_drag(
        &mut self,
        handle: usize,
        tool: Tool,
        keep_status: Option<String>,
    ) -> input::GestureKind {
        match i2_route::capture(&mut self.editor, handle, false) {
            Ok((params, ticket)) => {
                self.i2_gesture_ticket = ticket;
                self.clear_fields();
                if let Some(status) = keep_status {
                    self.status = status;
                }
                input::GestureKind::Handle(handle, params, tool)
            }
            Err(e) => {
                self.status = e;
                input::GestureKind::Blocked
            }
        }
    }

    /// Whether the step left something selected of the kind `tool` works
    /// on: the new step acts on it (MR-03).
    fn step_left_a_selection(&self, tool: Tool) -> bool {
        use operandi_core::tool_card::Family;
        let s = &self.editor.scene.selection;
        match tool.card().family {
            Family::Vertex => !s.vertices.is_empty(),
            Family::Edge => !s.edges.is_empty(),
            _ => !s.faces.is_empty(),
        }
    }

    /// The drag after the press (MR-04): Polygon Bevel adds the drag to
    /// the repeat's Inset or Shift, whichever way it starts, at
    /// `REPEAT_HAUL_SPEED` (DT-07, measured; provisional DT-Q2); the others
    /// drive what a plain left drag away from the handles drives (Extrude
    /// 1:1, measured).
    fn repeat_drag(&mut self, tool: Tool) -> input::GestureKind {
        let handle = match tool {
            Tool::Bevel => OFF_HANDLE_REPEAT,
            Tool::Extrude => EXTRUDE_FREE_HANDLE,
            Tool::VertexBevel => VERTEX_BEVEL_FREE_HANDLE,
            _ => OFF_HANDLE,
        };
        self.capture_drag(handle, tool, None)
    }
}
