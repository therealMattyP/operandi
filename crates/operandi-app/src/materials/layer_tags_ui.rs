//! A Shader Tree layer's Tags tab (RS-T10): the same rows as an item's
//! Tags tab (CP-T01..03), stored on the layer (`LayerExtras::tags`). Each
//! change is one undo step, a `ShaderTreeEdit::Replace` of the layer.
use crate::unavailable::Gate;
use crate::*;
use operandi_core::item_extras::{COMMENT_TAG, ItemTag, remove_tag, set_tag};
use operandi_core::shader_tree::{NodeId, ShaderTreeEdit};

/// One change from the tab, applied after drawing.
enum TagChange {
    Set(String, String),
    Remove(String),
}

impl Operandi {
    /// The Tags tab of layer `id`.
    pub(crate) fn layer_tags_tab(&mut self, ui: &mut Ui, id: NodeId) {
        let Some(tags) = self
            .editor
            .scene
            .shader_tree
            .get(id)
            .map(|n| n.extras.tags().to_vec())
        else {
            return;
        };
        let mut change = None;
        ui.spacing_mut().item_spacing.y = 2.;
        for tag in &tags {
            if let Some(value) = self.layer_tag_row(ui, id, tag) {
                change = Some(TagChange::Set(tag.kind.clone(), value));
            }
        }
        ui.horizontal(|ui| {
            change = change.take().or_else(|| self.add_tag_menu(ui, id, &tags));
            change = change.take().or_else(|| remove_tag_menu(ui, &tags));
        });
        if let Some(change) = change {
            self.apply_layer_tag(id, change);
        }
    }

    /// A tag's value field: Comment is several lines. Returns the new
    /// value once the field loses focus (UIC-51).
    fn layer_tag_row(&mut self, ui: &mut Ui, id: NodeId, tag: &ItemTag) -> Option<String> {
        let key = egui::Id::new(("layer-tag", id, tag.kind.as_str()));
        let mut text: String =
            ui.data_mut(|d| d.get_temp(key).unwrap_or_else(|| tag.value.clone()));
        let r = crate::option_row::row(ui, &tag.kind, |ui| {
            let multi = tag.kind == COMMENT_TAG;
            let edit = if multi {
                crate::controls::field_edit::multiline(&mut text)
            } else {
                crate::controls::field_edit::singleline(&mut text)
            };
            let r = ui.add(
                edit.desired_rows(if multi { 3 } else { 1 })
                    .desired_width(ui.available_width()),
            );
            crate::numeric_tab::register(ui, &r, Some(text.as_str()));
            r
        })
        .inner;
        self.text_editors.insert(r.id);
        if r.has_focus() {
            ui.data_mut(|d| d.insert_temp(key, text));
            return None;
        }
        ui.data_mut(|d| d.remove::<String>(key));
        (r.lost_focus() && text != tag.value).then_some(text)
    }

    /// Add Tags: Comment (once), or a custom tag type typed in the menu.
    fn add_tag_menu(&mut self, ui: &mut Ui, id: NodeId, tags: &[ItemTag]) -> Option<TagChange> {
        let mut out = None;
        let custom = egui::Id::new(("layer-custom-tag", id));
        ui.menu_button("Add Tags", |ui| {
            if tags.iter().all(|t| t.kind != COMMENT_TAG) && ui.button(COMMENT_TAG).clicked() {
                out = Some(TagChange::Set(COMMENT_TAG.into(), String::new()));
                ui.close();
            }
            ui.separator();
            let mut name: String = ui.data_mut(|d| d.get_temp(custom).unwrap_or_default());
            let r = ui.add(
                crate::controls::field_edit::singleline(&mut name).hint_text("Custom tag type"),
            );
            crate::numeric_tab::register(ui, &r, Some(name.as_str()));
            self.text_editors.insert(r.id);
            ui.data_mut(|d| d.insert_temp(custom, name.clone()));
            let typed = name.trim();
            let why = if typed.is_empty() {
                Some("Type a tag type first")
            } else if tags.iter().any(|t| t.kind == typed) {
                Some("The layer already has that tag")
            } else {
                None
            };
            if ui.gated(why, Button::new("Add Custom Tag")).clicked() {
                out = Some(TagChange::Set(typed.to_string(), String::new()));
                ui.data_mut(|d| d.remove::<String>(custom));
                ui.close();
            }
        });
        out
    }

    /// Runs `change` on layer `id` as one undo step.
    fn apply_layer_tag(&mut self, id: NodeId, change: TagChange) {
        let Some(mut node) = self.editor.scene.shader_tree.get(id).cloned() else {
            return;
        };
        let done = node.extras.edit_tags(|tags| match &change {
            TagChange::Set(kind, value) => set_tag(tags, kind, value),
            TagChange::Remove(kind) => remove_tag(tags, kind),
        });
        if let Err(e) = done {
            self.status = e;
            return;
        }
        self.run(Command::ShaderTree(ShaderTreeEdit::Replace {
            node,
            continuing: false,
        }));
    }
}

/// Remove Tags, greyed when there are none (UIC-117).
fn remove_tag_menu(ui: &mut Ui, tags: &[ItemTag]) -> Option<TagChange> {
    let mut out = None;
    let why = crate::unavailable::unless(!tags.is_empty(), "The layer has no tags to remove");
    ui.gated_ui(why, |ui| {
        ui.menu_button("Remove Tags", |ui| {
            for tag in tags {
                if ui.button(&tag.kind).clicked() {
                    out = Some(TagChange::Remove(tag.kind.clone()));
                    ui.close();
                }
            }
        });
    });
    out
}
