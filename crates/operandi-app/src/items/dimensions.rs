//! Dimensions, the measurement display (#2117, DMN-01): it runs beside the
//! other tools instead of being one, so the sizes stay on screen while you
//! move, scale or bevel. Drawn by `utility_draw.rs`.
use crate::create_utility::Utility;
use crate::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Dimensions {
    pub on: bool,
    /// Orient to Selection; kept while it is off.
    pub orient: bool,
}

impl Operandi {
    /// Its button and command: on, or off when it is already on. Whatever
    /// tool is on stays on; only the Ruler and the Protractor share its
    /// place, so they go.
    pub(crate) fn toggle_dimensions(&mut self) {
        if self.dimensions.on {
            self.drop_dimensions();
            return;
        }
        if matches!(
            self.utility,
            Some(Utility::Ruler(_) | Utility::Protractor(_))
        ) {
            self.utility = None;
        }
        self.dimensions.on = true;
        self.tool_properties_open = true;
        self.status = "Dimensions · the selection's size · stays on with other tools".into();
    }

    pub(crate) fn drop_dimensions(&mut self) {
        self.dimensions.on = false;
        self.status = "Dimensions off".into();
    }

    /// Dimensions is on and no other tool is: Tool Properties shows its
    /// option, and Escape turns it off.
    pub(crate) fn dimensions_alone(&self) -> bool {
        self.dimensions.on
            && self.utility.is_none()
            && self.tool_panel_kind() == crate::panels::ToolPanel::Utility
            && self.painting.brush.tool.is_none()
            && !self.vertex_weld
    }

    /// DMN-01: the first Escape over a view drops the other tool, the next
    /// one turns Dimensions off. Q only ever drops the other tool.
    pub(crate) fn dimensions_escape(&mut self, ctx: &Context) -> bool {
        if !(self.dimensions_alone()
            && self.escape_acts_here(ctx)
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)))
        {
            return false;
        }
        self.drop_dimensions();
        ctx.request_repaint();
        true
    }
}
