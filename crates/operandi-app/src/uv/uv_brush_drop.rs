//! #769: the UV Split and Sew brush leaves like any other tool. Q (the
//! input map's Drop) drops it wherever the pointer is, plain Esc drops it
//! over a view on the factory map (SC-078, SC-080, UIC-24, UIC-66),
//! and another tool coming on replaces it, so a dropped Move doesn't hand
//! the view's clicks back to a brush nobody sees.
//!
//! The brush isn't an editor tool, so the input map's Drop never reached
//! it; this takes the key at the start of the frame, as paint tools do
//! (paint_tool_drop.rs).
use crate::*;

impl Operandi {
    /// Start of a frame: the Drop chord, or plain Esc over a view, turns
    /// the brush off.
    pub(crate) fn drop_uv_brush_keys(&mut self, ctx: &Context) {
        if self.uv_brush.is_some() && self.take_side_tool_drop_key(ctx) {
            self.uv_brush_command("off");
        }
    }

    /// Called once a frame: a modeling, utility or draw tool, a sculpt
    /// brush or a paint tool that came on turns the brush off.
    pub(crate) fn keep_uv_brush_exclusive(&mut self) {
        if self.uv_brush.is_some()
            && self.navigation.is_none()
            && (self.editor.session.has_active_task()
                || self.utility.is_some()
                || self.draw.is_some()
                || self.sculpt.brush.is_some()
                || self.paint_tool_on())
        {
            self.uv_brush = None;
        }
    }

    /// A paint tool is on.
    fn paint_tool_on(&self) -> bool {
        self.painting.brush.tool.is_some()
    }
}
