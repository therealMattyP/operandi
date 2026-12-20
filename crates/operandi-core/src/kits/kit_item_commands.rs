//! Kit item commands (kits::kit_items): a new item of a kit's kind and a
//! change to one of its values. The last group of the scene item
//! commands (editor/dispatch_items.rs). It lives with the kits so the
//! editor doesn't reach up into them (docs/AREA_DEPENDENCIES.md).
use crate::editor::Editor;
use crate::{Command, Result};

impl Editor {
    /// One new item of a turned-on kit's kind `id`, placed as Add Item
    /// places one after `anchor`, alone selected. Returns the undo step's
    /// label.
    pub(crate) fn add_kit_item_after(
        &mut self,
        id: &str,
        anchor: Option<u64>,
    ) -> Result<&'static str> {
        let kind = super::kit_items::kind(id)
            .ok_or_else(|| format!("No turned-on kit has item type {id}"))?;
        let next = self.scene.next_id.max(self.next_item_id);
        self.scene.next_id = next;
        let render_camera = self.scene.render_camera();
        let item = self.scene.add_kit_item(&kind)?;
        self.scene.place_new_item(anchor, render_camera);
        self.scene.select_item(Some(item));
        self.next_item_id = self.scene.next_id;
        Ok("New Kit Item")
    }

    /// Kit items. Returns the undo step's label.
    pub(crate) fn item_command_kit(&mut self, cmd: Command) -> Result<&'static str> {
        Ok(match cmd {
            Command::AddKitItem(id) => self.add_kit_item_after(&id, self.scene.selection.item)?,
            Command::AddKitMaterial { kind, selected } => {
                let kind = crate::kits::kit_materials::kind(&kind)
                    .ok_or_else(|| format!("No turned-on kit has material type {kind}"))?;
                self.scene.map_materials_into_default_tree()?;
                crate::kits::kit_materials::add(&mut self.scene.shader_tree, &kind, selected)?;
                "Add Kit Material"
            }
            Command::SetKitItemValue { item, key, value } => {
                self.scene.set_kit_item_value(item, &key, value)?;
                "Kit Item Value"
            }
            _ => return Err("Unsupported command".into()),
        })
    }
}
