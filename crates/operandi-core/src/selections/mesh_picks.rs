//! Picking whole meshes from the keyboard (measured 2026-12-22):
//! Swap Active and Background, and the Nth mesh made.
use crate::{Result, Scene};

/// The selection with its meshes swapped for the background ones (visible
/// and not selected), the first new mesh primary. `None` when there is no
/// background mesh: then nothing changes. Hidden meshes are never picked
/// up, and selected items that aren't meshes stay selected.
pub fn swapped_with_background(scene: &Scene) -> Option<Vec<u64>> {
    let selected = scene.selected_items();
    let background: Vec<u64> = scene
        .tree_order()
        .into_iter()
        .filter(|id| !selected.contains(id))
        .filter(|&id| {
            scene
                .item(id)
                .is_some_and(|i| i.is_mesh() && scene.shows(i))
        })
        .collect();
    (!background.is_empty()).then(|| with_other_items(scene, background))
}

/// The selection with its meshes replaced by the `number`th mesh (from 1)
/// in the order they were made, wherever the Items list shows them. Hidden
/// meshes and those under a folded item count too. Ids only go up, so they
/// give that order.
pub fn nth_mesh(scene: &Scene, number: usize) -> Result<Vec<u64>> {
    let mut meshes: Vec<u64> = scene
        .items
        .iter()
        .filter(|i| i.is_mesh())
        .map(|i| i.id)
        .collect();
    meshes.sort_unstable();
    let mesh = *meshes
        .get(number.wrapping_sub(1))
        .ok_or_else(|| format!("There is no mesh number {number}"))?;
    Ok(with_other_items(scene, vec![mesh]))
}

/// `meshes`, then the selected items that aren't meshes.
fn with_other_items(scene: &Scene, mut meshes: Vec<u64>) -> Vec<u64> {
    meshes.extend(
        scene
            .selected_items()
            .into_iter()
            .filter(|&id| scene.item(id).is_some_and(|i| !i.is_mesh())),
    );
    meshes
}
