//! Item commands that act on several items at once (#447): the Items
//! list's right-click Duplicate, Rename and Parent To / Unparent work on
//! every selected item when the clicked row is selected, as Lock, Editor
//! Color and Parent to Group Locator already do. Each runs as one undo
//! step and leaves the scene as it was on any error.

use crate::{Editor, Result, Scene};
use std::collections::BTreeSet;

/// The longest item name, in bytes (the same limit as Rename).
const MAX_NAME_BYTES: usize = 1024;

impl Editor {
    /// Duplicate: one copy of each selected item (not its children), in
    /// the same place, right after its source in the list. The copies
    /// become the selection; the active item's copy is the active one.
    /// Returns the undo step's label.
    pub(crate) fn duplicate_selected_items(&mut self) -> Result<&'static str> {
        let sources = self.scene.selected_items();
        if sources.is_empty() {
            return Err("Select an item to duplicate".into());
        }
        let mut scene = self.scene.clone();
        let mut next = scene.next_id.max(self.next_item_id);
        let mut made = Vec::with_capacity(sources.len());
        for id in sources {
            if next >= u64::MAX - 1 || scene.items.len() >= crate::MAX_SCENE_ITEMS {
                return Err("Scene item/identity budget exhausted".into());
            }
            copy_item(&mut scene, id, next)?;
            made.push(next);
            next += 1;
        }
        scene.next_id = next;
        scene.select_item(made.first().copied());
        scene.selection.also = made.iter().skip(1).copied().collect();
        self.scene = scene;
        self.next_item_id = self.scene.next_id;
        Ok(if made.len() == 1 {
            "Duplicate Item"
        } else {
            "Duplicate Items"
        })
    }
}

/// A copy of item `id` (not its children) with id `new`, named like
/// Duplicate's copies ("Name (2)", ...), right after its source.
fn copy_item(scene: &mut Scene, id: u64, new: u64) -> Result<()> {
    let source = scene.item(id).ok_or("Select an item to duplicate")?;
    let mut copy = source.clone();
    let base = source.name.clone();
    copy.name = (2..)
        .map(|n| format!("{base} ({n})"))
        .find(|name| scene.items.iter().all(|i| &i.name != name))
        .unwrap_or(base);
    copy.id = new;
    copy.source_id = None;
    copy.usd_origin = None;
    copy.source_display_name = None;
    // ENV §6: a copied environment gets its own layer ids and Environment
    // Material name.
    if let Some(env) = copy.environment.as_mut() {
        scene.renumber_environment(env)?;
    }
    scene.items.push(copy);
    // OH-Q11 (provisional): the copy hauls like its source.
    scene.copy_hauls(id, new);
    scene.join_groups_of(id, new);
    scene.place_after(id, new);
    scene.join_actors_of(id, new)
}

impl Scene {
    /// SEL-IT-01..03 on several items: parent each of `items` to `parent`
    /// (None unparents), with or without keeping its world position.
    /// Locked items refuse (LCK-05). All or nothing.
    pub fn set_parents(
        &mut self,
        items: &[u64],
        parent: Option<u64>,
        keep_position: bool,
    ) -> Result<()> {
        if items.is_empty() {
            return Err("Select an item to parent".into());
        }
        self.refuse_locked(items)?;
        if parent.is_some_and(|p| items.contains(&p)) {
            return Err("An item can't be its own parent".into());
        }
        let mut scene = self.clone();
        for &item in items {
            scene.set_parent(item, parent, keep_position)?;
        }
        *self = scene;
        Ok(())
    }

    /// Rename several items at once (#447, provisional): the first of
    /// `items` gets `name`, the others "name (2)", "name (3)", ... like
    /// Duplicate's copies, skipping names other items already use, so
    /// every renamed item stays tellable apart. One item just takes `name`.
    pub fn rename_items(&mut self, items: &[u64], name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name.len() > MAX_NAME_BYTES {
            return Err("Name must contain 1–1024 bytes".into());
        }
        if items.is_empty() {
            return Err("Select an item".into());
        }
        if items.iter().any(|id| self.item(*id).is_none()) {
            return Err("Missing item".into());
        }
        let mut taken: BTreeSet<String> = self
            .items
            .iter()
            .filter(|i| !items.contains(&i.id))
            .map(|i| i.name.clone())
            .collect();
        for (k, &id) in items.iter().enumerate() {
            let new = if k == 0 {
                name.to_owned()
            } else {
                (2..)
                    .map(|n| format!("{name} ({n})"))
                    .find(|n| !taken.contains(n))
                    .unwrap_or_else(|| name.to_owned())
            };
            taken.insert(new.clone());
            let Some(item) = self.item_mut(id) else {
                continue;
            };
            let old = std::mem::replace(&mut item.name, new);
            // SK-23: a joint's weight maps follow its name.
            crate::skin_weights::follow_rename(self, id, &old);
        }
        Ok(())
    }
}
