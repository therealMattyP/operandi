//! A toolbox popover opens as far from the pointer as it was last dragged
//! (Jason, 2026-12-24; UIC-185). The distance is measured from where the
//! pointer was when the toolbox opened, and each toolbox keeps its own,
//! here and across restarts, in `popover-offsets.json`.
//!
//! Only a drag of the title strip changes it. A toolbox kept on screen
//! near a window edge doesn't, and neither does moving one that was pinned
//! with its circle or is being edited: that puts it somewhere to stay.
use crate::panel_popover::PopPanel;
use crate::prefs_file::PrefsFile;
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A saved distance longer than this is a damaged file, not a screen.
const MAX_DISTANCE: u32 = 20_000;

/// From the pointer to the popover's top-left corner, in points, by the
/// popover's panel id.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct PopoverOffsets(BTreeMap<String, [i32; 2]>);

impl PrefsFile for PopoverOffsets {
    const INVALID: &'static str = "a popover distance is out of range";
    fn valid(&self) -> bool {
        self.0
            .values()
            .flatten()
            .all(|d| d.unsigned_abs() <= MAX_DISTANCE)
    }
}

impl Operandi {
    /// The remembered distances, read from their file the first time.
    fn popover_offsets(&mut self) -> &mut PopoverOffsets {
        let environment = &self.environment;
        self.panel_popovers
            .offsets
            .get_or_insert_with(|| PopoverOffsets::load(&environment.paths().popover_offsets()))
    }

    /// Where `panel`'s popover opens from the pointer: as far as it was
    /// last dragged, or its usual place.
    fn popover_offset(&mut self, panel: &PopPanel) -> Vec2 {
        let dragged = match panel {
            PopPanel::Form(_) => self.popover_offsets().0.get(&panel.id()).copied(),
            _ => None,
        };
        dragged.map_or(panel.opening_offset(), |[x, y]| vec2(x as f32, y as f32))
    }

    /// Before the popover that just opened first draws: puts it near the
    /// pointer, and notes where the pointer was.
    pub(crate) fn place_new_popover(&mut self, ctx: &Context) {
        let Some(panel) = self
            .panel_popovers
            .active
            .as_ref()
            .filter(|p| p.at.is_none())
            .map(|p| p.panel.clone())
        else {
            return;
        };
        let offset = self.popover_offset(&panel);
        let pointer = ctx.input(|i| i.pointer.latest_pos());
        if let Some(open) = self.panel_popovers.active.as_mut() {
            open.at = Some(pointer.unwrap_or(ctx.content_rect().center()) + offset);
            open.opened_from = pointer;
        }
    }

    /// After the popovers drew: once a title strip drag ends, remembers how
    /// far it left the toolbox from where the pointer was.
    pub(crate) fn remember_popover_offset(&mut self, ctx: &Context) {
        if ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let Some(panel) = self.panel_popovers.moved.take() else {
            return;
        };
        let place = self
            .panel_popovers
            .active
            .iter()
            .chain(&self.panel_popovers.pinned)
            .find(|p| p.panel == panel)
            .and_then(|p| Some(p.rect?.min - p.opened_from?));
        let (PopPanel::Form(_), Some(offset)) = (&panel, place) else {
            return;
        };
        let offset = [offset.x.round() as i32, offset.y.round() as i32];
        self.popover_offsets().0.insert(panel.id(), offset);
        let path = self.environment.paths().popover_offsets();
        if let Err(error) = self.popover_offsets().save(&path) {
            self.status = format!("Moved; could not save the distance: {error}");
        }
    }
}
