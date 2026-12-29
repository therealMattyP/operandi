//! The sections kits add to item, tool and Material Properties
//! (`[[properties]]`, core `kit_properties`; docs/KITS.md). They come
//! after Operandi's own rows, drawn with the shared rows (UIC-125), and an
//! edit runs the command a script would (`item.channel`, `pref.value`;
//! UIC-164). A row that can't be used is grey and says why; it never
//! moves (UIC-126).
use super::kit_setting_page::{form_value, kept_value, quoted};
use crate::items::kit_item_ui::field_row;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::channels::{self, Target};
use operandi_core::kit_folder::{FoundKit, KitState};
use operandi_core::kits::kit_material_map::MaterialMap;
use operandi_core::kits::kit_properties::{ButtonDecl, FieldDecl, ITEMS, Place, SectionDecl};
use operandi_core::kits::kit_setting_rows::{self, SettingDecl};
use serde_json::Value;

struct MaterialContext {
    args: String,
    tag: Option<String>,
}

/// A section of a kit that is on and shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KitSection {
    pub(crate) kit: String,
    /// The tab of an item's section.
    tab: String,
    place: Place,
    decl: SectionDecl,
}

impl KitSection {
    /// Names one of its rows or buttons, for folding and tests.
    fn key(&self, what: &str) -> String {
        format!("kit-properties:{}/{}/{what}", self.kit, self.decl.label)
    }

    /// One line for the published-kits check.
    #[cfg(test)]
    pub(crate) fn describe(&self) -> String {
        let d = &self.decl;
        let fields = d.fields.iter().map(|f| {
            f.channel
                .as_ref()
                .or(f.setting.as_ref())
                .or(f.material.as_ref())
        });
        let fields: Vec<&str> = fields.flatten().map(String::as_str).collect();
        let buttons: Vec<&str> = d.buttons.iter().map(|b| b.command.as_str()).collect();
        format!(
            "{} {:?} in {:?}: {fields:?} {buttons:?}",
            d.target, d.label, self.tab
        )
    }
}

/// What a channel's text means for `row`; its range doesn't matter here,
/// as the value may be older than the kit's range.
fn read_value(row: &SettingDecl, text: &str) -> Result<Value> {
    // A user channel that is on or off is a number.
    let text = match (row.kind.as_str(), text) {
        ("check", "1") => "true",
        ("check", "0") => "false",
        _ => text,
    };
    let any = SettingDecl {
        min: None,
        max: (row.kind == "count").then_some(f64::from(u32::MAX)),
        ..row.clone()
    };
    any.parse(text)
}

/// `value` inside `row`'s range.
fn in_range(row: &SettingDecl, value: Value) -> Value {
    match value.as_f64() {
        Some(x) if value.is_f64() => {
            let low = row.min.unwrap_or(f64::NEG_INFINITY);
            Value::from(x.clamp(low, row.max.unwrap_or(f64::INFINITY)))
        }
        _ => value,
    }
}

impl Operandi {
    /// Fills the kits' sections again from the kits that are on. Returns
    /// what couldn't be shown, as (kit id, problem).
    pub(crate) fn sync_kit_sections(
        &mut self,
        found: &[FoundKit],
        state: &KitState,
    ) -> Vec<(String, String)> {
        let mut problems = Vec::new();
        let mut sections = Vec::new();
        for (kit, manifest) in super::kit_forms::showing(found, state) {
            let id = &manifest.kit.id;
            for decl in &manifest.properties {
                let mut problem =
                    |why: &str| problems.push((id.clone(), format!("Properties: {why}")));
                let Ok(place) = decl.place() else {
                    continue;
                };
                if let Place::Tool(tool) = &place
                    // A kit's own tool may not be there yet.
                    && !tool.starts_with(&format!("kit.{id}."))
                    && self.line_state(tool).is_none()
                {
                    problem(&format!("\"{}\": there is no tool {tool}", decl.label));
                }
                let mut decl = decl.clone();
                for button in &mut decl.buttons {
                    if let Some(name) = button.icon.take() {
                        match super::kit_icons::picture(&kit.dir, &name) {
                            Ok(path) => button.icon = Some(path.display().to_string()),
                            Err(why) => problem(&why),
                        }
                    }
                }
                sections.push(KitSection {
                    kit: id.clone(),
                    tab: decl
                        .tab
                        .as_deref()
                        .unwrap_or(&manifest.kit.name)
                        .trim()
                        .to_owned(),
                    place,
                    decl,
                });
            }
        }
        self.kit_ui.sections = sections;
        problems
    }

    /// The sections for the active item, all tabs.
    fn active_item_sections(&self) -> Vec<&KitSection> {
        if self.kit_ui.sections.is_empty() || self.shader_properties_active() || self.mesh_op_tab()
        {
            return Vec::new();
        }
        let Some(item) = self.editor.scene.active() else {
            return Vec::new();
        };
        let sections = self.kit_ui.sections.iter();
        sections
            .filter(|s| s.place.fits(item))
            .filter(|s| self.section_shows(s))
            .collect()
    }

    /// UIC-215: `when` can run now.
    fn section_shows(&self, section: &KitSection) -> bool {
        let when = section.decl.when.as_deref();
        when.is_none_or(|line| self.line_enabled(&self.with_items(line)))
    }

    /// `line` with the selected items' ids in place of `{items}`.
    pub(super) fn with_items(&self, line: &str) -> String {
        if !line.contains(ITEMS) {
            return line.to_owned();
        }
        let ids = self.editor.scene.selected_items();
        let ids: Vec<String> = ids.iter().map(u64::to_string).collect();
        line.replace(ITEMS, &ids.join(","))
    }

    /// The tabs kits add to the active item's Properties, after its own.
    pub(crate) fn kit_property_tabs(&self) -> Vec<String> {
        let sections = self.active_item_sections();
        if sections.is_empty() {
            return Vec::new();
        }
        let own = self.property_tabs();
        let mut tabs: Vec<String> = Vec::new();
        for section in sections {
            if !own.contains(&section.tab.as_str()) && !tabs.contains(&section.tab) {
                tabs.push(section.tab.clone());
            }
        }
        tabs
    }

    /// The kits' sections in tab `tab` of the active item.
    pub(crate) fn kit_item_sections(&mut self, ui: &mut Ui, tab: &str) {
        let sections = self.active_item_sections();
        let here: Vec<KitSection> = sections
            .into_iter()
            .filter(|s| s.tab == tab)
            .cloned()
            .collect();
        self.kit_sections(ui, &here, None);
    }

    /// The kits' sections for the tool that is on.
    pub(crate) fn kit_tool_sections(&mut self, ui: &mut Ui) {
        let sections = self.kit_ui.sections.iter();
        let here: Vec<KitSection> = sections
            .filter(|s| match &s.place {
                Place::Tool(tool) => self.line_state(tool).is_some_and(|state| state.on),
                Place::Item(_) | Place::Material => false,
            })
            .filter(|s| self.section_shows(s))
            .cloned()
            .collect();
        self.kit_sections(ui, &here, None);
    }

    /// The renderer's raw map is edited through Material Ref (UIC-125).
    pub(crate) fn has_material_map(
        &self,
        renderer: &operandi_core::kit_render::KitRenderer,
        setting: &operandi_core::kit_render::RendererSetting,
    ) -> bool {
        MaterialMap::accepts(setting)
            && self.kit_ui.sections.iter().any(|s| {
                s.kit == renderer.kit_id
                    && s.decl.renderer.as_ref() == Some(&renderer.id)
                    && s.decl.material_map.as_ref() == Some(&setting.key)
            })
    }

    /// Read the layer the panel is drawing, even when the active item is unrelated.
    pub(crate) fn kit_material_sections(
        &mut self,
        ui: &mut Ui,
        layer: operandi_core::shader_tree::NodeId,
    ) {
        let renderer = &self.editor.scene.render.renderer;
        let here: Vec<_> = self
            .kit_ui
            .sections
            .iter()
            .filter(|s| s.place == Place::Material)
            .filter(|s| s.decl.renderer.as_ref().is_none_or(|id| id == renderer))
            .filter(|s| self.section_shows(s))
            .cloned()
            .collect();
        if here.is_empty() {
            return;
        }
        let context = self.material_context(layer);
        ui.push_id(("kit-material", renderer.clone(), &context.args), |ui| {
            self.kit_sections(ui, &here, Some(&context));
        });
    }

    fn material_context(&self, layer: operandi_core::shader_tree::NodeId) -> MaterialContext {
        let mut exact = None;
        let mut args = format!(" layer:{layer}");
        if let Some((group, tag)) = self
            .editor
            .scene
            .shader_tree
            .material_group_for_layer(layer)
        {
            args.push_str(&format!(" group:{group}"));
            if let Some(tag) = tag.filter(|s| !s.contains(char::is_control)) {
                args.push_str(" tag:");
                args.push_str(&quoted(tag));
                exact = Some(tag.to_owned());
            }
        }
        MaterialContext { args, tag: exact }
    }

    fn kit_sections(
        &mut self,
        ui: &mut Ui,
        sections: &[KitSection],
        material: Option<&MaterialContext>,
    ) {
        if sections.is_empty() {
            return;
        }
        for (at, section) in sections.iter().enumerate() {
            ui.push_id(("kit-section", &section.kit, at), |ui| {
                let label = &section.decl.label;
                form::rows::section_keyed(ui, &section.key(""), label, false, |ui| {
                    ui.spacing_mut().item_spacing.y = form::layout::panel::ROW_GAP;
                    if let Some(key) = &section.decl.material_map {
                        self.kit_material_fields(
                            ui,
                            section,
                            key,
                            material.and_then(|m| m.tag.as_deref()),
                        );
                    } else {
                        for field in &section.decl.fields {
                            match &field.setting {
                                Some(key) => self.kit_section_setting(ui, section, field, key),
                                None => self.kit_section_channel(ui, section, field),
                            }
                        }
                    }
                    if !section.decl.buttons.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            for button in &section.decl.buttons {
                                self.kit_section_button(
                                    ui,
                                    section,
                                    button,
                                    material.map(|m| m.args.as_str()),
                                );
                            }
                        });
                    }
                });
            });
        }
        // The Preferences window does this too while it is open.
        let pressed = ui.input(|i| i.pointer.any_down());
        self.keep_kit_setting_edits(pressed);
    }

    /// UIC-125/126: same controls as item fields. Keep unavailable rows
    /// in place and tell the user why there is no safe edit target.
    fn kit_material_fields(
        &mut self,
        ui: &mut Ui,
        section: &KitSection,
        key: &str,
        tag: Option<&str>,
    ) {
        let map = MaterialMap::read(&self.editor.scene.render, &section.kit, key, tag);
        let mut checks = std::collections::BTreeMap::new();
        let mut change = None;
        for field in &section.decl.fields {
            let Some(row) = field.row() else { continue };
            // A broken map blocks edits. For one bad field, show the default
            // without writing it back or using it to enable dependent rows.
            let mut look = row.field();
            let shown = map.as_ref().ok().and_then(|map| match map.value(&row) {
                Ok(value) => Some(value),
                Err(why) => {
                    look.hint = Some(format!(
                        "{why}. Showing the default. Edit this field to replace the saved value."
                    ));
                    None
                }
            });
            let disabled = field.enabled_by.as_deref().and_then(|condition| {
                let name = condition.strip_prefix('!').unwrap_or(condition);
                let required = !condition.starts_with('!');
                (checks.get(name).copied() != Some(required))
                    .then_some("Disabled by another material option")
            });
            let why = map.as_ref().err().map(String::as_str).or(disabled);
            if why.is_none()
                && let Some(on) = shown.as_ref().and_then(Value::as_bool)
            {
                checks.insert(row.key.clone(), on);
            }
            let (response, next) = ui
                .push_id(&row.key, |ui| {
                    ui.gated_ui(why, |ui| field_row(ui, &look, shown.clone(), &[]))
                        .inner
                })
                .inner;
            self.form_rects.insert(section.key(&row.key), response.rect);
            // A fresh gesture for every press, including a second drag on
            // the same row, even if the release didn't change the value.
            let memo = response.id.with("material-drag");
            let down = ui.input(|i| i.pointer.any_down());
            if !down || ui.input(|i| i.pointer.any_pressed()) {
                ui.data_mut(|d| d.remove::<u64>(memo));
            }
            if why.is_none()
                && let Some(next) = next.map(|v| in_range(&row, v))
                && Some(&next) != shown.as_ref()
            {
                let gesture = ui.data_mut(|d| {
                    *d.get_temp_mut_or_insert_with(memo, crate::colour_field::next_gesture)
                });
                change = Some((row, next, gesture));
            }
        }
        if let (Ok(map), Some((row, next, gesture))) = (map, change) {
            match map.edit(&self.editor.scene.render, &row, &next) {
                Ok(settings) => {
                    let previous = self.editor.history.undo_fold.replace(gesture);
                    self.run(Command::SetRenderSettings(settings));
                    self.editor.history.undo_fold = previous;
                }
                Err(why) => form::rows::note(ui, &why),
            }
        }
    }

    /// A row for a channel of the active item.
    fn kit_section_channel(&mut self, ui: &mut Ui, section: &KitSection, field: &FieldDecl) {
        let Some(item) = self.editor.scene.active() else {
            return;
        };
        let (Some(channel), Some(row)) = (&field.channel, field.row()) else {
            return;
        };
        let (id, locked) = (item.id, item.is_locked());
        let value = channels::get(&self.editor.scene, Target::Item(id), channel)
            .map_err(|_| format!("This item has no channel {channel}"))
            .and_then(|text| {
                read_value(&row, &text)
                    .map_err(|_| format!("{channel} holds \"{text}\", which isn't a {}", row.kind))
            });
        let why = match &value {
            Ok(_) => crate::unavailable::unless(!locked, crate::unavailable::LOCKED),
            Err(why) => Some(why.as_str()),
        };
        let shown = value.as_ref().ok().cloned();
        let Some(look) = field.look(shown.as_ref()) else {
            return;
        };
        let (response, next) = ui
            .gated_ui(why, |ui| field_row(ui, &look, shown.clone(), &[]))
            .inner;
        self.form_rects.insert(section.key(channel), response.rect);
        let Some(next) = next.map(|v| in_range(&row, v)) else {
            return;
        };
        if Some(&next) != shown.as_ref() {
            self.set_kit_section_channel(ui, id, channel, &row, &next, response.dragged());
        }
    }

    /// Runs the command that sets the channel; a drag is one undo step
    /// (SAFE-13), as in kit_item_ui.rs.
    pub(super) fn set_kit_section_channel(
        &mut self,
        ui: &Ui,
        item: u64,
        channel: &str,
        row: &SettingDecl,
        value: &Value,
        dragged: bool,
    ) {
        // A channel that holds a choice's place gets a place; one that
        // names its choices gets the name, whatever order the kit lists.
        let target = Target::Item(item);
        let by_place = row.kind == "choice"
            && channels::get(&self.editor.scene, target, channel)
                .is_ok_and(|now| now.parse::<f64>().is_ok());
        let text = if by_place {
            value.to_string()
        } else {
            row.text(value)
        };
        let user = self.editor.scene.animation.rig.user_channel(item, channel);
        let line = match user.map(|u| u.ty.numeric()) {
            None => format!(
                "item.channel item:{item} name:{channel} value:{}",
                quoted(&text)
            ),
            Some(true) => {
                let number = value.as_bool().map_or(text, |on| u8::from(on).to_string());
                format!("operandi.rig.userChannelSet item:{item} name:{channel} value:{number}")
            }
            Some(false) => format!(
                "operandi.rig.userChannelSet item:{item} name:{channel} text:{}",
                quoted(&text)
            ),
        };
        let dragging = dragged || ui.input(|i| i.pointer.any_down());
        let memo = Id::new(("kit-section-gesture", item, channel));
        let gesture = match ui.data(|d| d.get_temp::<u64>(memo)) {
            Some(gesture) if dragging => gesture,
            _ => crate::colour_field::next_gesture(),
        };
        ui.data_mut(|d| {
            if dragging {
                d.insert_temp(memo, gesture);
            } else {
                d.remove::<u64>(memo);
            }
        });
        let previous = self.editor.history.undo_fold.replace(gesture);
        self.execute(&line);
        self.editor.history.undo_fold = previous;
    }

    /// A row for one of the kit's settings, the same value as on its
    /// Preferences page.
    fn kit_section_setting(
        &mut self,
        ui: &mut Ui,
        section: &KitSection,
        field: &FieldDecl,
        key: &str,
    ) {
        let Some(settings) = kit_setting_rows::kit(&section.kit) else {
            return;
        };
        let Some(row) = settings.row(key) else {
            return;
        };
        let kept = match settings.values(&self.environment.paths().kit_settings()) {
            Ok(kept) => kept[&row.key].clone(),
            Err(error) => return form::rows::note(ui, &error),
        };
        let edit_key = (section.kit.clone(), row.key.clone());
        let edit = self.kit_ui.setting_edits.get(&edit_key).cloned();
        let shown = edit.and_then(|v| kept_value(row, v)).unwrap_or(kept);
        let mut look = row.field();
        if let Some(label) = &field.label {
            look.label.clone_from(label);
        }
        if field.hint.is_some() {
            look.hint.clone_from(&field.hint);
        }
        let (response, next) = field_row(ui, &look, Some(shown), &[]);
        self.form_rects.insert(section.key(key), response.rect);
        if let Some(next) = next {
            let next = form_value(row, &in_range(row, next));
            self.kit_ui.setting_edits.insert(edit_key, next);
        }
    }

    fn kit_section_button(
        &mut self,
        ui: &mut Ui,
        section: &KitSection,
        button: &ButtonDecl,
        material: Option<&str>,
    ) {
        let mut line = self.with_items(&button.command);
        // Append last, so a literal {items} in a tag stays literal.
        if button.material_context
            && let Some(args) = material
        {
            line.push_str(args);
        }
        let state = self.line_state(&line);
        let why = match &state {
            Some(state) => state.unavailable.clone(),
            None => Some("This command isn't there now".to_owned()),
        };
        let icon = button
            .icon
            .as_deref()
            .and_then(|path| super::kit_ui::kit_icon(ui.ctx(), path));
        let face = match icon {
            Some(texture) => {
                let size = vec2(BUTTON_ICON, BUTTON_ICON);
                Button::image_and_text((texture.id(), size), &button.label)
            }
            None => Button::new(&button.label),
        };
        let lit = state.is_some_and(|s| s.on);
        let response = ui
            .gated(why.as_deref(), crate::theme::lit::button(face, lit))
            .on_hover_text(button.hint.as_ref().unwrap_or(&button.command));
        self.form_rects
            .insert(section.key(&button.label), response.rect);
        if response.clicked() {
            self.execute(&line);
        }
    }
}

/// A button's picture, as on kit panels.
const BUTTON_ICON: f32 = 18.;
