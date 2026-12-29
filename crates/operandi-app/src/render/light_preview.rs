//! While a light's Properties number is being dragged, the viewport shows
//! the light as it will be when the drag lets go: its glyph (spot cone and
//! Soft Edge ring, area size, radius…), its handles and the viewport's own
//! lighting. The scene itself changes only on release, as one undo step
//! (LP-51), so renderers that rebuild from the scene (Cycles, Hydra) catch
//! up then: writing every frame would make every frame an undo step and
//! restart them.
use std::borrow::Cow;

use crate::*;
use operandi_core::camera_light::{LightEdit, LightSettings};

/// A light row's value in the middle of a drag.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LightPreview {
    /// The light whose row is being dragged.
    pub(crate) item: u64,
    /// The row's field key (`locator_draft`'s key).
    pub(crate) key: &'static str,
    /// Every light the edit will land on: the row's light and the other
    /// selected ones (LP-51).
    pub(crate) targets: Vec<u64>,
    pub(crate) edit: LightEdit,
}

impl LightPreview {
    /// `light` (item `id`) as the viewport shows it while this drag runs.
    pub(crate) fn shown<'a>(&self, id: u64, light: &'a LightSettings) -> Cow<'a, LightSettings> {
        if !self.targets.contains(&id) {
            return Cow::Borrowed(light);
        }
        let mut shown = light.clone();
        // An edit the light refuses (LP-51 is all or nothing) shows
        // nothing new: the release will refuse it too.
        match shown.apply(self.edit.clone()) {
            Ok(()) => Cow::Owned(shown),
            Err(_) => Cow::Borrowed(light),
        }
    }
}

/// `light` (item `id`) as shown, with or without a drag running.
pub(crate) fn shown<'a>(
    preview: Option<&LightPreview>,
    id: u64,
    light: &'a LightSettings,
) -> Cow<'a, LightSettings> {
    match preview {
        Some(p) => p.shown(id, light),
        None => Cow::Borrowed(light),
    }
}

/// `preview` while its row still holds `draft` (field by field, for code
/// that borrows parts of `Operandi`).
pub(crate) fn active<'a>(
    preview: &'a Option<LightPreview>,
    draft: Option<(u64, &'static str, f64)>,
) -> Option<&'a LightPreview> {
    let p = preview.as_ref()?;
    matches!(draft, Some((i, k, _)) if i == p.item && k == p.key).then_some(p)
}

impl Operandi {
    /// The light drag the viewport should show, if one is running. Only
    /// while its row still holds the draft: another row taking the draft
    /// (or the release) ends it.
    pub(crate) fn light_preview(&self) -> Option<&LightPreview> {
        active(&self.light_preview, self.locator_draft)
    }

    /// A Properties row's draft changed to the edit `c`: show it.
    pub(crate) fn preview_light_row(&mut self, key: &'static str, c: Command) {
        self.light_preview = match c {
            Command::EditLight { item, edit } => {
                let mut targets = self.common_targets();
                if !targets.contains(&item) {
                    targets.push(item);
                }
                Some(LightPreview {
                    item,
                    key,
                    targets,
                    edit,
                })
            }
            _ => None,
        };
    }
}
