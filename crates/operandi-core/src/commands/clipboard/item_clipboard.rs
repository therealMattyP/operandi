//! Copy and Paste of items (#1467): in Item mode, Copy takes the selected
//! items, each with its whole branch, the materials they use and their
//! animation, placed in world space, exactly as an Assembly preset holds
//! them. Paste adds them to the scene on show (any open scene: the
//! clipboard is app-wide), at the same world place, and selects what it
//! added, as loading an Assembly preset does. One undo step, "Paste".
//! Copy changes nothing. Provisional until research says otherwise
//! (CLP-Q1467): Cut of items isn't built (Copy, then Delete), and the
//! Paste Tool still places only geometry.
use super::{Clipboard, PastePlacement};
use crate::preset::{Preset, PresetHeader, PresetKind, PresetSource};
use crate::{Editor, Mesh, Mode, Result, Scene};
use std::sync::Arc;

impl Editor {
    /// Item-mode Copy: the clipboard takes the selected items.
    pub(crate) fn copy_items(&mut self) -> Result<()> {
        self.require_idle()?;
        let built = PresetSource::Assembly
            .build(&self.scene)
            .map_err(|_| "Select one or more items to copy")?;
        self.clipboard = Some(Arc::new(Clipboard {
            mode: Mode::Item,
            mesh: Mesh::default(),
            items: Some(Box::new(built.preset.scene)),
        }));
        Ok(())
    }

    /// Paste of copied items, as one "Paste" undo step.
    pub(crate) fn paste_items(
        &mut self,
        items: Scene,
        placement: Option<PastePlacement>,
    ) -> Result<()> {
        if placement.is_some() {
            return Err("The Paste Tool places geometry; use Paste for items".into());
        }
        if self.session.pen_draft.is_some() {
            return Err("Finish or Cancel Pen before Paste".into());
        }
        if self.i2_active() {
            return Err("Finish or Cancel the Extrude stage before Paste".into());
        }
        let preset = Preset {
            header: PresetHeader {
                kind: PresetKind::Assembly,
                thumbnail: None,
                source: None,
            },
            scene: items,
        };
        let candidate = self.preset_candidate(self.scene.clone(), preset, None)?;
        if candidate == self.scene {
            return Ok(());
        }
        self.next_item_id = self.next_item_id.max(candidate.next_id);
        let before = std::mem::replace(&mut self.scene, candidate);
        self.record("Paste".into(), before);
        Ok(())
    }
}
