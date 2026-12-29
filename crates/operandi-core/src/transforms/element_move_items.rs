//! Element Move in Items mode (EMV-51, EMV-55..58,
//! `element-move-2026-12-26`): the selected items move by the drag, the
//! meshes inside them don't change. Pivot moves only their pivots, and
//! Child Compensate leaves their children where they are.
use crate::scene_items::center_pivot::{frame, set_pivot, validate_targets, write_item_world};
use crate::transforms::transform_options::HandsOnOptions;
use crate::{Editor, Mode, Result, Scene, Tool};
use glam::{DMat4, DVec3};

const ALL_LOCKED: &str = "Every selected item is locked (Assembly > Lock)";
const PICKED_COPIES: &str = "Element Move doesn't move single Instancer copies: use Move";

impl Editor {
    /// Element Move is live in Items mode, where it moves the selected
    /// items (EMV-51). Not Topology Pen or Drag Snap, which run on the same
    /// tool.
    pub fn element_move_moves_items(&self) -> bool {
        let live = self.session.live.as_ref();
        live.is_some_and(|l| l.tool == Tool::Tweak && l.params.uv.is_none())
            && self.scene.selection.mode == Mode::Item
            && self.takes_falloff(Tool::Tweak)
    }
}

/// Moves `scene`'s selected items by the world offset `delta` from where
/// they are in `base`.
pub(crate) fn move_items(
    scene: &mut Scene,
    base: &Scene,
    delta: DVec3,
    options: &HandsOnOptions,
) -> Result<()> {
    if crate::duplication::copy_pick::copy_targets(base).is_some() {
        return Err(PICKED_COPIES.into());
    }
    let selected = base.selected_items();
    // As Move: several items leave the locked ones out, a lone one says so.
    let ids = if options.pivot {
        free_items(base, &selected)
    } else {
        base.item_transform_targets()
            .unwrap_or_else(|| selected.clone())
    };
    if ids.is_empty() {
        return Err(ALL_LOCKED.into());
    }
    validate_targets(base, &ids)?;
    if delta == DVec3::ZERO {
        return Ok(());
    }
    let shift = DMat4::from_translation(delta);
    for id in ids {
        if options.pivot {
            set_pivot(scene, id, shift * frame(base, id, Mode::Pivot)?)?;
            continue;
        }
        write_item_world(scene, id, shift * base.world_matrix(id)?)?;
        if options.compensation {
            keep_children(scene, base, id, &selected)?;
        }
    }
    Ok(())
}

/// The selected items that can move, or the lone selected one.
fn free_items(scene: &Scene, selected: &[u64]) -> Vec<u64> {
    let free = |id: u64| {
        let item = scene.item(id);
        item.is_some_and(|i| !i.is_locked() && i.environment.is_none())
    };
    let mut ids = selected.to_vec();
    if ids.len() > 1 {
        ids.retain(|&id| free(id));
    }
    ids
}

/// EMV-57: puts the children of `parent` back where they were. A child
/// that is selected too moves along.
fn keep_children(scene: &mut Scene, base: &Scene, parent: u64, selected: &[u64]) -> Result<()> {
    let children = base.items.iter().filter(|i| i.parent == Some(parent));
    for child in children.filter(|i| !selected.contains(&i.id)) {
        write_item_world(scene, child.id, base.world_matrix(child.id)?)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "element_move_items_tests.rs"]
mod tests;
