//! The mouse pointer over a UV view (spec MPT-08..10, MPT-14): the
//! selection mode's, or the tool pointer while a tool works on the UVs.
use super::*;
use crate::input_devices::mode_pointer::ModePointer;

impl Operandi {
    /// Shows this UV view's pointer. With a tool: the arrow on its handles,
    /// nothing from its press to the release, the tool pointer otherwise.
    pub(super) fn show_uv_pointer(&mut self, ui: &Ui, view: &Response, r: Rect, uv: &UvView) {
        if matches!(uv.drag, Some(Drag::Pan { .. } | Drag::Zoom { .. })) {
            return;
        }
        if !self.tool_on_in_uv() {
            if matches!(
                uv.drag,
                None | Some(Drag::Paint { .. } | Drag::Lasso { .. })
            ) {
                self.show_mode_pointer(ui, view);
            }
        } else if self.uv_tool_press_held(ui, view) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        } else if let Some(at) = view.hover_pos()
            && !self.on_a_uv_handle(r, uv, at)
        {
            self.show_view_pointer(ui, view, ModePointer::Tool);
        }
    }

    /// Whether a tool or brush takes this view's clicks. A tool that only
    /// works in 3D views leaves the arrow here.
    fn tool_on_in_uv(&self) -> bool {
        self.uv_tool_live()
            || self.painting.brush.tool.is_some()
            || (self.uv_brush.is_some() && self.editor.session.live.is_none())
    }

    /// Whether the left button is down on the view for the tool, not to
    /// navigate. Counts from the press: a drag only starts once the mouse
    /// has moved.
    fn uv_tool_press_held(&self, ui: &Ui, view: &Response) -> bool {
        let (primary, mods) = ui.input(|i| (i.pointer.primary_down(), i.modifiers));
        primary
            && view.is_pointer_button_down_on()
            && self
                .input_preferences
                .navigation
                .navigation(PointerButton::Primary, mods)
                .is_none()
    }

    /// Whether a left press at `at` would take one of the UV tool's handles:
    /// the tests `uv_begin_primary_drag` makes.
    fn on_a_uv_handle(&mut self, r: Rect, uv: &UvView, at: Pos2) -> bool {
        self.uv_falloff_hit(r, uv, at).is_some()
            || self.uv_bend_hit(r, uv, at).is_some()
            || (self.uv_tool_is(Tool::Tweak) && self.uv_tweak_handle_at(r, uv, at).is_some())
            || self.uv_pin_press(r, uv, at, Modifiers::NONE).is_some()
            || matches!(
                self.uv_box_press(r, uv, at, false),
                Some(Drag::Boxed {
                    grab: tools::BoxGrab::Turn | tools::BoxGrab::Pivot,
                    ..
                })
            )
            || self
                .uv_tool_pivot()
                .is_some_and(|pivot| self.uv_handle_at(r, uv, pivot, at) != Handle::Free)
    }
}
