//! The active item's rig user channels (RG-53) as sliders on the User
//! Channels tab: an imported rig's controls (an arm angle, wings, landing
//! gear) and the ones Add User Channel makes (this tab, the Channels
//! panel or the Channel Links window): one store (CHL-70). Each has a ✕
//! that deletes it; a String channel's text is a text field.
//! The field is the channel panel's (channel_row.rs): a drag is live with
//! the pointer locked (UIC-51), the release or a typed value on Enter is
//! one undo step that Auto Key keys like any channel edit.
use crate::*;
use operandi_core::animation::ChannelKey;
use operandi_core::rig::UserType;

impl Operandi {
    /// Draws the rows; returns whether there were any.
    pub(crate) fn rig_user_channel_rows(&mut self, ui: &mut Ui) -> bool {
        let Some(item) = self.editor.scene.active().map(|i| i.id) else {
            return false;
        };
        self.user_channel_rows_of(ui, item)
    }

    /// The User Channels tab of a Shader Tree layer (render settings
    /// follow-up, Jason 2026-12-12; RS-T10): its user channels, stored
    /// under the layer's channel key.
    pub(crate) fn layer_user_channels_tab(&mut self, ui: &mut Ui, layer: u64) {
        let owner = operandi_core::layer_channels::key_item(layer);
        self.owner_user_channels_tab(ui, owner);
    }

    /// A User Channels tab outside the item tabs (Shader Tree layers, the
    /// Environment item): `owner`'s rows and Add User Channel... like an
    /// item's tab (CP-U01..04).
    pub(crate) fn owner_user_channels_tab(&mut self, ui: &mut Ui, owner: u64) {
        if self.user_channel_rows_of(ui, owner) {
            ui.add_space(4.);
        }
        if ui
            .button("Add User Channel...")
            .on_hover_text("Make a channel of your own here; it can be keyed and linked")
            .clicked()
        {
            self.channels_list.open_create(owner);
        }
    }

    /// `owner`'s user channel rows (an item, or a layer's channel key);
    /// false when it has none.
    fn user_channel_rows_of(&mut self, ui: &mut Ui, item: u64) -> bool {
        let channels: Vec<operandi_core::rig::UserChannel> = self
            .editor
            .scene
            .animation
            .rig
            .user
            .iter()
            .filter(|u| u.item == item)
            .cloned()
            .collect();
        if channels.is_empty() {
            return false;
        }
        let mut lines = Vec::new();
        for u in &channels {
            let label = if u.display.is_empty() {
                u.name.clone()
            } else {
                u.display.clone()
            };
            if u.ty == UserType::Divider {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.strong(&label);
                    remove_button(ui, item, u, &mut lines);
                });
                continue;
            }
            if u.ty == UserType::String {
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, &label).on_hover_text(&u.name);
                    self.user_text_field(ui, item, u, &mut lines);
                    remove_button(ui, item, u, &mut lines);
                });
                continue;
            }
            let names = u.channel_names();
            let last = names.len().saturating_sub(1);
            for (i, name) in names.into_iter().enumerate() {
                let part = name.strip_prefix(&u.name).unwrap_or("");
                let key = ChannelKey::new(item, &name);
                // UIC-112/119: the status light keys it; the label picks
                // it for keying and for a channel set (CP-10).
                self.anim_row_keys(std::slice::from_ref(&key), false);
                crate::form::rows::row(ui, &format!("{label}{part}"), |ui| {
                    self.channel_field(ui, &key, &mut lines);
                    // One ✕ per user channel, on its last component's row.
                    if i == last {
                        remove_button(ui, item, u, &mut lines);
                    }
                });
            }
        }
        for l in lines {
            self.execute(&l);
        }
        true
    }

    /// A String channel's text, committed on Enter or focus loss (UIC-51).
    fn user_text_field(
        &mut self,
        ui: &mut Ui,
        item: u64,
        u: &operandi_core::rig::UserChannel,
        lines: &mut Vec<String>,
    ) {
        let key = egui::Id::new(("rig-user-text", item, &u.name));
        let mut text: String = ui.data_mut(|d| d.get_temp(key).unwrap_or_else(|| u.text.clone()));
        let r =
            ui.add(crate::controls::field_edit::singleline(&mut text).desired_width(TEXT_WIDTH));
        self.text_editors.insert(r.id);
        crate::numeric_tab::register(ui, &r, Some(&text));
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(key, text.clone()));
        }
        if r.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(key));
            if crate::numeric_tab::accepted(&r) && text != u.text {
                lines.push(format!(
                    "operandi.rig.userChannelSet item:{item} name:{} text:{}",
                    quoted(&u.name),
                    quoted(&text)
                ));
            }
        }
    }
}

/// Width of a String channel's text field, points (matches the tab's
/// other text rows).
const TEXT_WIDTH: f32 = 120.;

/// A command argument's text in one pair of quotes (none inside).
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "'"))
}

/// The ✕ that deletes a user channel with its keys and links (CHL-77).
fn remove_button(
    ui: &mut Ui,
    item: u64,
    u: &operandi_core::rig::UserChannel,
    lines: &mut Vec<String>,
) {
    if ui
        .small_button("✕")
        .on_hover_text("Delete this user channel, its keys and the links using it")
        .clicked()
    {
        lines.push(format!(
            "operandi.rig.userChannelRemove item:{item} name:{}",
            quoted(&u.name)
        ));
    }
}
