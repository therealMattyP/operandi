//! Undo for the user tool presets (node graph plan 5.2, #1732; spec
//! NG-299; Sylvain, 2026-12-20): every change to a user preset, from the
//! Tool Presets graph or its form, Duplicate and Delete too, is one undo
//! step. The presets are the user's, not the scene's (tool_preset_user.rs),
//! so a step keeps the one row it changed, before and after, as a falloff
//! edit keeps the tool falloff (falloff_history.rs); the scene is
//! unchanged, and undo moves only that row.
use crate::Editor;
use crate::tools::tool_preset_user::{self as user, Table};

/// A row and its place in the user's order.
pub type Placed = (usize, Table);

/// One user preset row before and after a step (`None`: no row).
#[derive(Clone, Debug, PartialEq)]
pub struct PresetChange {
    pub(crate) before: Option<Placed>,
    pub(crate) after: Option<Placed>,
    /// Changes with the same key in a row join one step (typing in one
    /// text field of one preset).
    fold: Option<String>,
}

impl PresetChange {
    pub(crate) fn undo(&self) {
        user::apply_change(self.after.as_ref(), self.before.as_ref());
    }

    pub(crate) fn redo(&self) {
        user::apply_change(self.before.as_ref(), self.after.as_ref());
    }
}

impl Editor {
    /// Records one user preset row's change, `before` into `after`
    /// (`tool_preset_user::placed`, `None` for no row), as one undo step
    /// named `label`; `fold` joins it to the newest step when that step
    /// has the same key and nothing came in between. Returns whether
    /// anything changed.
    pub fn record_tool_presets(
        &mut self,
        label: &str,
        before: Option<Placed>,
        after: Option<Placed>,
        fold: Option<&str>,
    ) -> bool {
        if before.as_ref().map(|p| &p.1) == after.as_ref().map(|p| &p.1) {
            self.history.pending_records = Default::default();
            return false;
        }
        if let Some(key) = fold
            && self.history.redo.is_empty()
            && let Some(last) = self.history.undo.last_mut().map(std::sync::Arc::make_mut)
            && let Some(change) = last.tool_presets.as_mut()
            && change.fold.as_deref() == Some(key)
            && change.after == before
        {
            change.after = after;
            let pending = std::mem::take(&mut self.history.pending_records.0);
            last.records
                .extend_capped(pending, self.history.settings.max_sub_commands as usize);
            self.history.history_serial = self.history.history_serial.wrapping_add(1);
            self.history.history_mark += 1;
            return true;
        }
        let change = PresetChange {
            before,
            after,
            fold: fold.map(str::to_owned),
        };
        self.record_step_with(label.to_owned(), self.scene.clone(), None, Some(change));
        true
    }
}
