//! Reading one preference for scripts and kits (`operandi.pref`): the same
//! names and units as `pref.value <name> ?`, as a JSON value instead of the
//! text the status line shows.
use super::prefs_commands::{GROUPS, all_prefs, color_entry, find, group_named, leaves, map_text};
use crate::Operandi;
use operandi_core::channels::{ChannelValue, text};
use serde_json::{Value, json};

impl Operandi {
    /// Every preference and colour override in one value, to tell when
    /// any of them changes.
    pub(crate) fn every_pref(&self) -> Value {
        let own: Vec<String> = (all_prefs().iter())
            .map(|pref| text(pref.ty, &(pref.get)(self)))
            .collect();
        let grouped: Vec<Value> = GROUPS.iter().map(|group| (group.get)(self)).collect();
        json!([own, grouped, crate::theme::generation()])
    }

    /// The preference `name`; a colour as `#rrggbb`, a percentage as a
    /// fraction and an angle in radians.
    pub(crate) fn pref_answer(&self, name: &str) -> Result<Value, String> {
        if let Some(answer) = self.kit_pref_read(name) {
            return answer;
        }
        if let Some(entry) = color_entry(name) {
            let color = crate::theme::override_of(entry.id).unwrap_or(entry.default);
            return Ok(crate::color_theme::hex(color).into());
        }
        if let Some(pref) = find(name) {
            return Ok(match (pref.get)(self) {
                ChannelValue::Bool(b) => b.into(),
                ChannelValue::Int(i) => i.into(),
                ChannelValue::Float(f) => f.into(),
                // A choice by its name.
                other => text(pref.ty, &other).into(),
            });
        }
        let Some((group, path)) = name
            .split_once('.')
            .and_then(|(group, path)| Some((group_named(group)?, path)))
        else {
            let names: Vec<&str> = all_prefs().iter().map(|p| p.key).collect();
            return Err(format!(
                "No preference \"{name}\"; there are {}",
                names.join(", ")
            ));
        };
        let mut all = Vec::new();
        leaves("", &(group.get)(self), &mut all);
        match all.iter().find(|(p, _)| p.eq_ignore_ascii_case(path)) {
            Some((path, leaf)) => Ok(in_map_units(&format!("{}.{path}", group.name), leaf)),
            None => {
                let names: Vec<_> = all
                    .iter()
                    .map(|(path, _)| format!("{}.{path}", group.name))
                    .collect();
                Err(format!(
                    "No preference \"{name}\"; {} has {}",
                    group.name,
                    names.join(", ")
                ))
            }
        }
    }
}

fn in_map_units(key: &str, leaf: &Value) -> Value {
    if !leaf.is_f64() && !leaf.is_i64() && !leaf.is_u64() {
        return leaf.clone();
    }
    // Whole numbers stay whole where there is nothing to convert.
    match map_text(key, leaf).parse::<f64>() {
        Ok(shown) if Some(shown) != leaf.as_f64() => json!(shown),
        _ => leaf.clone(),
    }
}
