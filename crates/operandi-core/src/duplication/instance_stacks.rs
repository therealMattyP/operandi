//! Mesh Instances of an item with a Mesh Stack. An instance shares its
//! source's *shown* geometry, so it shows the stack's result, not the
//! source's Base Mesh. The stack stays on the source: a new instance
//! carries no copy of it (a copy would stop following the source's
//! edits), and only an item that stops being an instance takes one, so it
//! keeps looking as it did.
//!
//! An instance that has a stack of its own (added to it, or saved by an
//! earlier version) keeps showing that.
use crate::{Item, Scene};
use std::collections::BTreeSet;

impl Scene {
    /// The item whose Mesh Stack instance `id` shows the result of: its
    /// source, when that has a stack and the instance has none.
    pub fn instance_stack_source(&self, id: u64) -> Option<&Item> {
        let item = self.item(id)?;
        if item.instance_of.is_none() || item.mesh_stack.is_some() {
            return None;
        }
        self.item(self.instance_source(id)?)
            .filter(|s| s.mesh_stack.is_some())
    }
}

/// `copy`, just made an instance of a copy of `original`, leaves the stack
/// to the source. An instance's own stack isn't the source's, so it stays.
pub(crate) fn leave_stack_to_source(copy: &mut Item, original: &Item) {
    if original.instance_of.is_none() {
        copy.mesh_stack = None;
    }
}

/// Every instance in `shown` whose source shows a stack's result shows it
/// too, sharing its storage. `document` is the scene before the results
/// went in; `base_edit` shows its Base Mesh, and so do its instances.
/// Gives back the instances changed.
pub(crate) fn share_results(
    shown: &mut Scene,
    document: &Scene,
    base_edit: Option<u64>,
) -> BTreeSet<u64> {
    let results: Vec<(usize, u64)> = document
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.instance_of.is_some() && i.mesh_stack.is_none())
        .filter_map(|(n, i)| {
            let source = document.instance_stack_source(i.id)?;
            (Some(source.id) != base_edit).then_some((n, source.id))
        })
        .collect();
    let mut changed = BTreeSet::new();
    for (n, source) in results {
        let Some(mesh) = shown.item(source).map(|s| s.mesh.clone()) else {
            continue;
        };
        let id = document.items[n].id;
        if let Some(item) = shown.item_mut(id) {
            item.mesh = mesh;
            item.elements = Default::default();
            changed.insert(id);
        }
    }
    changed
}
