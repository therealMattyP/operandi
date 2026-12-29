//! Item commands that scripts give exact targets: `item.create` with a
//! parent (or at the root, which is also where one without a parent goes)
//! and `item.delete item:<id>`. Unlike the Items
//! list's Add Item and Delete, they don't go by the selection, so a script
//! building a scene gets the same result whatever happens to be selected.
//! A group of the scene item commands (editor/dispatch_items.rs).
use super::*;
use crate::item_delete::ChildrenOnDelete;
use crate::item_list::AddItemKind;

impl Editor {
    /// Script item commands. Returns the undo step's label.
    pub(super) fn item_command_script(&mut self, cmd: Command) -> Result<&'static str> {
        Ok(match cmd {
            Command::AddItemUnder { kind, parent } => self.add_item_under(&kind, parent)?,
            Command::CreateItem(kind) => self.create_item(&kind)?,
            Command::DeleteGivenItems { items, children } => {
                self.delete_given_items(&items, children)?
            }
            cmd => self.item_command_kit(cmd)?,
        })
    }

    /// One new item of `kind` at the top level (NI-02): never under the
    /// selected item's parent, whose movement it would follow. In the list
    /// it comes after the top-level item the selection is in, or last.
    fn create_item(&mut self, kind: &str) -> Result<&'static str> {
        let anchor = self.scene.selection.item.map(|picked| {
            std::iter::successors(Some(picked), |&id| self.scene.item(id)?.parent)
                .take(self.scene.items.len())
                .last()
                .unwrap_or(picked)
        });
        match AddItemKind::from_key(kind) {
            Some(k) => self.add_item_beside(k, anchor),
            None => self.add_kit_item_beside(kind, anchor),
        }
    }

    /// One new item of `kind` as the last child of `parent`, or at the end
    /// of the root list, alone selected.
    pub(super) fn add_item_under(
        &mut self,
        kind: &str,
        parent: Option<u64>,
    ) -> Result<&'static str> {
        if let Some(p) = parent
            && self.scene.item(p).is_none()
        {
            return Err(format!("No item {p} to create the new item under"));
        }
        let label = match AddItemKind::from_key(kind) {
            // An environment goes last and a muscle after the locators it
            // makes; neither can go under another item.
            Some(AddItemKind::Environment | AddItemKind::Muscle) if parent.is_some() => {
                return Err(format!("A {kind} item can't be created under a parent"));
            }
            Some(k) => self.add_item_beside(k, None)?,
            None => self.add_kit_item_beside(kind, None)?,
        };
        if let Some(p) = parent {
            let render_camera = self.scene.render_camera();
            move_last_item_under(&mut self.scene, p);
            // A camera placed ahead of the first camera would otherwise
            // become the render camera (CL-21), as in `place_new_item`.
            if render_camera.is_some() && self.scene.render_camera() != render_camera {
                self.scene.render_camera = render_camera;
            }
        }
        Ok(label)
    }

    /// Delete `items` (and, by `children`, their children), keeping the
    /// rest of the selection.
    fn delete_given_items(
        &mut self,
        items: &[u64],
        children: ChildrenOnDelete,
    ) -> Result<&'static str> {
        if let Some(missing) = items.iter().find(|id| self.scene.item(**id).is_none()) {
            return Err(format!("No item {missing} to delete"));
        }
        let kept = self.scene.selection.clone();
        let locators = self.scene.environment_locators(items);
        let unplaced = self.scene.delete_items(items, children)?;
        self.command_note = crate::item_delete::unplaced_note(&unplaced);
        self.scene.drop_environment_locators(&locators);
        // `delete_items` clears the selection; a script deleting another
        // item leaves what is selected alone.
        if kept.item.is_some_and(|id| self.scene.item(id).is_some()) {
            let also = kept
                .also
                .iter()
                .copied()
                .filter(|id| self.scene.item(*id).is_some())
                .collect();
            self.scene.selection = crate::scene::Selection { also, ..kept };
        }
        Ok("Delete Item")
    }
}

/// Moves the scene's last item (one just made, at the end of the root
/// list) under `parent`, after the parent's last descendant so it is the
/// parent's last child in the Items list.
fn move_last_item_under(scene: &mut crate::Scene, parent: u64) {
    let Some(mut new) = scene.items.pop() else {
        return;
    };
    let mut family = vec![parent];
    let mut at = 0;
    while let Some(&id) = family.get(at) {
        at += 1;
        family.extend(
            scene
                .items
                .iter()
                .filter(|i| i.parent == Some(id))
                .map(|i| i.id),
        );
    }
    let last = family.iter().filter_map(|id| scene.item_index(*id)).max();
    new.parent = Some(parent);
    match last {
        Some(i) => scene.items.insert(i + 1, new),
        None => scene.items.push(new),
    }
}
