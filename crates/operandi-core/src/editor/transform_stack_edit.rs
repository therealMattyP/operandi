//! One transform stack edit as one undo step (#1074).
use crate::scene_items::transform_stack_commands::StackEdit;
use crate::{Editor, Result};

impl Editor {
    /// One transform stack edit as one undo step. A refusal changes nothing
    /// and an edit that changes nothing records nothing.
    pub(crate) fn edit_transform_stack(&mut self, id: u64, edit: StackEdit) -> Result<()> {
        self.require_idle()?;
        let mut candidate = self.scene.clone();
        candidate.apply_stack_edit(id, &edit)?;
        if candidate == self.scene {
            return Ok(());
        }
        let before = std::mem::replace(&mut self.scene, candidate);
        self.record(edit.label().to_owned(), before);
        Ok(())
    }
}
