//! The open Channel Haul tool (FreeHaul stage 1; CHL-185, CHL-213): while
//! it is on, a drag in a 3D view with a channel's assigned mouse button
//! and direction changes the channels `haul_assign::haul_targets` names.
//!
//! The tool is a task slot like the numeric sessions (`ToolSession::
//! channel_haul`, `ActiveTask::ChannelHaul`): at most one task is open,
//! starting another replaces it, and Q / Esc drop it (UIC-66). This file
//! holds only the slot's state; the drag itself is added on top of it.
use crate::{Editor, Result};

/// A Channel Haul that is on. Empty for now: the targets are worked out
/// from the selection each time (`haul_assign::haul_targets`), and the drag
/// state is added here when the drag lands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelHaulSession {}

impl ChannelHaulSession {
    /// True when no drag is held, so the scene holds only committed work
    /// (an auto-save backup may be taken, `Editor::backup_ready`).
    pub fn is_settled(&self) -> bool {
        true
    }
}

impl Editor {
    /// `Command::ArmChannelHaul`: turns Channel Haul on. Another open tool
    /// was already dropped by `tool_switch`; it needs no mesh and no
    /// selection, so it can't fail on an empty scene.
    pub(crate) fn arm_channel_haul(&mut self) -> Result<()> {
        if self.session.has_active_task() {
            return Err("Drop or Cancel the active tool before Channel Haul".into());
        }
        self.session.channel_haul = Some(ChannelHaulSession::default());
        Ok(())
    }
}
