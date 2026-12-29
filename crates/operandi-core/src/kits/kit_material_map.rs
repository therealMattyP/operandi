//! A kit can expose a renderer string setting as native Material Ref rows.
//! The scene and render snapshot already carry the string. Only an edit
//! serializes it, preserving other tags and fields the kit no longer shows.
use super::kit_render::{self, RendererSetting, SettingKind, SettingValue};
use super::kit_setting_rows::SettingDecl;
use crate::Result;
use crate::render_settings::RenderSettings;
use serde_json::{Map, Value};

pub struct MaterialMap {
    setting: RendererSetting,
    renderer: String,
    tag: String,
    entries: Map<String, Value>,
}

impl MaterialMap {
    /// Keep unrelated settings visible even if a binding is misspelled.
    pub fn accepts(setting: &RendererSetting) -> bool {
        setting.kind == SettingKind::String
            && matches!(&setting.default, SettingValue::Text(t) if t == "{}")
    }

    /// Only the active renderer's owner can bind a declared map.
    pub fn read(render: &RenderSettings, kit: &str, key: &str, tag: Option<&str>) -> Result<Self> {
        let tag = tag
            .filter(|t| !t.trim().is_empty() && !t.contains(char::is_control))
            .ok_or("Select a Material in a group with one exact Material tag")?;
        let renderer = kit_render::renderer(&render.renderer)
            .filter(|r| r.kit_id == kit)
            .ok_or("This kit's renderer is unavailable")?;
        let setting = renderer
            .setting(key)
            .filter(|s| Self::accepts(s))
            .ok_or_else(|| {
                format!("{key} needs a renderer string setting with an empty object as default")
            })?;
        let entries = match render
            .renderer_settings
            .get(&renderer.id)
            .and_then(|m| m.get(key))
        {
            None => Map::new(),
            Some(SettingValue::Text(text)) => serde_json::from_str::<Map<String, Value>>(text)
                .map_err(|_| format!("{key} needs a JSON object"))?,
            _ => return Err(format!("{key} needs text")),
        };
        if entries.get(tag).is_some_and(|v| !v.is_object()) {
            return Err(format!("{key} needs an object for this material"));
        }
        Ok(Self {
            setting: setting.clone(),
            renderer: renderer.id,
            tag: tag.to_owned(),
            entries,
        })
    }

    pub fn value(&self, row: &SettingDecl) -> Result<Value> {
        match self.entries.get(&self.tag).and_then(|v| v.get(&row.key)) {
            Some(value) => row.check(value),
            None => Ok(row.default_value()),
        }
    }

    /// Return a Render Settings command's input. Resetting the last field
    /// clears the tag and resetting the last tag clears the setting.
    pub fn edit(
        mut self,
        render: &RenderSettings,
        row: &SettingDecl,
        next: &Value,
    ) -> Result<RenderSettings> {
        if render.renderer != self.renderer {
            return Err("The renderer changed".into());
        }
        // A kit upgrade can invalidate a saved value. Validate its replacement
        // even when the old value can no longer be read by this row.
        let next = row.check(next)?;
        let values = self
            .entries
            .entry(self.tag.clone())
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or("Expected a material object")?;
        if next == row.default_value() {
            values.remove(&row.key);
        } else if row.kind == "choice" {
            values.insert(row.key.clone(), Value::String(row.text(&next)));
        } else {
            values.insert(row.key.clone(), next);
        }
        if values.is_empty() {
            self.entries.remove(&self.tag);
        }
        let mut settings = render.clone();
        let text = Value::Object(self.entries).to_string();
        kit_render::set_setting_value(
            &mut settings,
            &self.renderer,
            &self.setting,
            &SettingValue::Text(text),
        )?;
        Ok(settings)
    }
}
