//! What a tap of the Mini Properties key (Space on the factory map) does:
//! Preferences > Input > Keys > Space Bar (issue #2653).
//!
//! - **Mini Properties** (the default): shows or hides the floating Tool
//!   Properties panel (UIC-66).
//! - **Drop Tool and Change Mode**: with a tool on, a tap only drops it,
//!   and the selection mode stays. With no tool on, a tap goes to the next
//!   mode: Vertices, Edges, Polygons, Vertices. Items isn't in that round;
//!   from Items a tap goes to Vertices, as Select Next Mode does.
//!
//! The tap that drops a tool keeps the selection. The Toggle Item Mode key
//! (Shift+Space) then drops a tool first in the same way. Holding the key opens the Dynamic
//! Toolbox either way (space_hold.rs).
use super::space_mode_keys::{NEXT_MODE_ACTION, TOGGLE_ACTION};
use crate::*;
use serde::{Deserialize, Serialize};

/// Preferences > Input > Keys > Space Bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpaceTap {
    #[default]
    MiniProperties,
    DropAndNextMode,
}

impl SpaceTap {
    pub const ALL: [SpaceTap; 2] = [Self::MiniProperties, Self::DropAndNextMode];
    pub fn label(self) -> &'static str {
        match self {
            Self::MiniProperties => "Mini Properties",
            Self::DropAndNextMode => "Drop Tool and Change Mode",
        }
    }
}

impl Operandi {
    /// CV-03 / MP-01 / UIC-66: the key was tapped.
    pub(crate) fn space_tapped(&mut self, ctx: &Context) {
        match self.input_preferences.space_tap {
            SpaceTap::MiniProperties => {
                self.mini_properties_anchor = ctx.pointer_hover_pos();
                self.execute(mini_properties::SPACE_LINE);
            }
            SpaceTap::DropAndNextMode => {
                if !self.drop_any_tool() {
                    self.execute_from(operandi_core::Source::Key, NEXT_MODE_ACTION);
                }
            }
        }
        ctx.request_repaint();
    }

    /// With Drop Tool and Change Mode chosen, a press of the Toggle Item
    /// Mode key with a tool on only drops the tool. True when it did.
    pub(crate) fn item_mode_key_drops(&mut self, ctx: &Context) -> bool {
        if self.input_preferences.space_tap != SpaceTap::DropAndNextMode {
            return false;
        }
        let Some(chord) = self.bindings.get(TOGGLE_ACTION).cloned() else {
            return false;
        };
        let hit = ctx.input(|i| {
            i.events.iter().find_map(|event| match event {
                Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if input::matches_chord(&chord, *key, *modifiers) => Some((*modifiers, *key)),
                _ => None,
            })
        });
        let Some((modifiers, key)) = hit else {
            return false;
        };
        if !self.drop_any_tool() {
            return false;
        }
        ctx.input_mut(|i| i.consume_key(modifiers, key));
        ctx.request_repaint();
        true
    }

    /// Drops the tool that is on, whichever kind, as the Drop key does.
    /// False when none is on. Dimensions runs beside the tools and isn't
    /// one of them here (DMN-01).
    fn drop_any_tool(&mut self) -> bool {
        if self.utility.is_some() {
            self.drop_utility();
        } else if self.sculpt.brush.is_some() {
            self.drop_sculpt();
        } else if self.painting.brush.tool.is_some() {
            self.drop_paint();
        } else if self.draw.is_some() {
            self.drop_draw();
        } else if self.vertex_weld || (self.tool_is_active() && !self.dimensions_alone()) {
            self.execute_from(operandi_core::Source::Key, "Drop");
        } else {
            return false;
        }
        true
    }
}
