//! File > Import's command: another file's items join this scene, shown
//! but not selected (Jason, 2026-12-04).
//!
//! It used to go through the Assembly preset load, which selects every
//! top item that arrives (PB-31). A model file of thousands of parts then
//! arrived with thousands of items selected: in a component mode every one
//! of them was a mesh being worked on, each kept in its heavy, editable
//! form, and the next Delete took the lot. An import now leaves the
//! selection exactly as it was; loading an Assembly preset still selects
//! what it adds.
use crate::{Editor, Result, Scene};

impl Editor {
    /// Add `scene`'s items, materials and animation to the scene as one
    /// undo step named "Import", the selection unchanged.
    pub(crate) fn import_scene(&mut self, scene: Scene) -> Result<()> {
        if self.session.pen_draft.is_some() {
            return Err("Finish or Cancel Pen before importing".into());
        }
        if self.i2_active() {
            return Err("Finish or Cancel the Extrude stage before importing".into());
        }
        self.require_idle()?;
        let mut candidate = self.scene_joined(self.scene.clone(), scene)?;
        candidate.selection = self.scene.selection.clone();
        if candidate == self.scene {
            return Ok(());
        }
        self.next_item_id = self.next_item_id.max(candidate.next_id);
        let before = std::mem::replace(&mut self.scene, candidate);
        self.record("Import".to_string(), before);
        Ok(())
    }
}
