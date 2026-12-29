//! The keypad's subdivision level keys (shortcut audit, measured
//! 2026-12-22): one step up or down for the selected mesh's view level,
//! Subdivision Surfaces or Catmull-Clark. Render levels never change.
//!
//! 0 is a shared "off": stepping either level down to 0 switches both off.
//! Stepping up from there sets that level to 1 and brings the other one
//! back to where it was.
use super::{HARD_MAX_LEVEL, SubdivisionSettings, Toggle};
use crate::{Editor, Mode, Result};

/// The highest Catmull-Clark level the keys reach (measured). The
/// Subdivision Surfaces keys go to [`HARD_MAX_LEVEL`]: no limit was found.
const CATMULL_CLARK_TOP: u8 = 8;

/// `now` with one level a step up or down. The same settings at either end.
fn stepped(now: &SubdivisionSettings, which: Toggle, up: bool) -> SubdivisionSettings {
    let mut next = now.clone();
    let (level, other, top) = match which {
        Toggle::Subdivision => (
            &mut next.subdivision_level,
            &mut next.catmull_clark_level,
            HARD_MAX_LEVEL,
        ),
        Toggle::CatmullClark => (
            &mut next.catmull_clark_level,
            &mut next.subdivision_level,
            CATMULL_CLARK_TOP,
        ),
    };
    if up {
        if *level == 0
            && *other == 0
            && let Some((subdivision, catmull_clark)) = now.levels_before_off
        {
            *other = match which {
                Toggle::Subdivision => catmull_clark,
                Toggle::CatmullClark => subdivision,
            };
        }
        if *level < top {
            *level += 1;
        }
        next.levels_before_off = None;
    } else if *level == 1 {
        (*level, *other) = (0, 0);
        next.levels_before_off = Some((now.subdivision_level, now.catmull_clark_level));
    } else {
        *level = level.saturating_sub(1);
    }
    next
}

impl Editor {
    /// The meshes the keys mean: the selected ones in Items mode, the
    /// active ones in a component mode.
    fn level_meshes(&self) -> Vec<u64> {
        let scene = &self.scene;
        let mut ids = if scene.selection.mode == Mode::Item {
            scene.selected_items()
        } else {
            scene.active_meshes()
        };
        if ids.is_empty() && scene.selection.mode != Mode::Item {
            ids.extend(scene.active().map(|i| i.id));
        }
        ids.retain(|&id| scene.item(id).is_some_and(|i| i.is_mesh()));
        ids
    }

    /// One step for the one selected mesh, one undo step. Refuses with no
    /// mesh or several selected.
    pub(crate) fn step_subdivision_level(&mut self, which: Toggle, up: bool) -> Result<()> {
        let id = match self.level_meshes()[..] {
            [id] => id,
            [] => return Err("Select a mesh to change its subdivision level".into()),
            _ => return Err("Select only one mesh to change its subdivision level".into()),
        };
        let now = self.scene.item(id).and_then(|i| i.subdivision.clone());
        let next = stepped(&now.unwrap_or_default(), which, up);
        self.set_subdivision_of(id, next, "Subdivision Level")
    }
}
