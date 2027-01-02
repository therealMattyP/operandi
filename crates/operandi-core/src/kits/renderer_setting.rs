//! A kit renderer's own settings (`<helper> list`; docs/guide/src/kits/
//! renderers.md, "Renderer settings"): what each one holds, how its row
//! looks, and how its value is kept in the scene.
//!
//! The helper describes each setting as data and the app draws it (KIT-4).
//! `key`, `label`, `type` and `default` are all a setting needs. The rest
//! are hints: a list of choices, a range, a unit, a tooltip, the tab and
//! section its row sits in, and the settings that grey it out or hide it.
//! A hint that can't be read, or that doesn't fit the setting, is left out
//! and the plain field stays: a bad hint must never hide a working setting.
use crate::Result;
pub use crate::render_settings::SettingValue;
use crate::render_settings::{RenderSettings, is_built_in_renderer};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What kind of value a renderer setting holds: the Render item shows a
/// check box, a whole-number field, a number field or a text field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingKind {
    Bool,
    Int,
    Float,
    String,
}

/// A setting a kit renderer declares (`<helper> list`): shown as a row
/// of the Render item, saved in the scene when changed
/// (`RenderSettings::renderer_settings`) and sent in the snapshot's
/// `render.renderer_settings`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RendererSetting {
    /// What the renderer calls it (`enableTinyPrimCulling`).
    pub key: String,
    /// The row's label.
    pub label: String,
    #[serde(rename = "type")]
    pub kind: SettingKind,
    pub default: SettingValue,
    /// Optional presentation of this float and the next two as linear RGB.
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub color: Option<ColorHint>,
    /// `int` and `string`: the values it takes, shown as a drop-down.
    #[serde(
        default,
        deserialize_with = "hint_or_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub choices: Vec<SettingChoice>,
    /// `int` and `float`: the lowest and highest value.
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub min: Option<f64>,
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub max: Option<f64>,
    /// `int` and `float`: `distance` (metres), `angle` (radians) or
    /// `percent` (a fraction), as for kits' other fields; any other text
    /// is shown after the number (`px`).
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub unit: Option<String>,
    /// A sentence of help, shown as the row's tooltip.
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub hint: Option<String>,
    /// The tab of the Render item the row sits in; Settings without one.
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub tab: Option<String>,
    /// The foldable section the row sits in.
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub section: Option<String>,
    /// The setting that greys this one out (UIC-92, UIC-117).
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub enabled_by: Option<EnabledBy>,
    /// The setting, listed before this one, that hides its row: for the
    /// settings of one mode among several.
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub shown_by: Option<EnabledBy>,
    /// `int` and `string`: the kit changes the choices while it runs
    /// (`renderer_choices`), so a value that isn't among them stays.
    #[serde(
        default,
        deserialize_with = "hint_or_default",
        skip_serializing_if = "off"
    )]
    pub choices_change: bool,
    /// `string`: the path of a file, with a Browse… button.
    #[serde(
        default,
        deserialize_with = "hint_or_default",
        skip_serializing_if = "off"
    )]
    pub file: bool,
    /// `file`: the extensions Browse… offers; none offers every file.
    #[serde(
        default,
        deserialize_with = "hint_or_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub extensions: Vec<String>,
    /// `file`: Browse… asks for a folder instead of a file.
    #[serde(
        default,
        deserialize_with = "hint_or_default",
        skip_serializing_if = "off"
    )]
    pub folder: bool,
}

/// A button among a renderer's settings (`[[renderer.button]]`, or
/// `buttons` in a helper's list), under the rows of its tab and section.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RendererButton {
    pub label: String,
    /// The line it runs: one of the kit's commands or Operandi's.
    pub command: String,
    /// A sentence of help, shown as its tooltip.
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub hint: Option<String>,
    /// As a setting's.
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub tab: Option<String>,
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub section: Option<String>,
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub enabled_by: Option<EnabledBy>,
    #[serde(default, deserialize_with = "hint", skip_serializing_if = "no")]
    pub shown_by: Option<EnabledBy>,
}

fn off(hint: &bool) -> bool {
    !hint
}

fn no<T>(hint: &Option<T>) -> bool {
    hint.is_none()
}

/// On the red setting, identify the green and blue settings by key.
/// The three values still travel independently in commands, scenes and snapshots.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorHint {
    pub label: String,
    pub green: String,
    pub blue: String,
}

/// One entry of a setting's drop-down: a plain value (`"Fast"`), or a
/// value with the name people see (`{"value": 2, "label": "Fast"}`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "ChoiceDecl")]
pub struct SettingChoice {
    pub value: SettingValue,
    pub label: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ChoiceDecl {
    Named { value: SettingValue, label: String },
    Plain(SettingValue),
}

impl From<ChoiceDecl> for SettingChoice {
    fn from(decl: ChoiceDecl) -> Self {
        match decl {
            ChoiceDecl::Named { value, label } => Self { value, label },
            ChoiceDecl::Plain(value) => Self {
                label: value.to_string(),
                value,
            },
        }
    }
}

/// What a setting needs before it does anything: a switch that is on
/// (`"use_fog"`), one that is off (`"!use_fog"`), or a setting at one of
/// some values (`{"key": "mode", "is": ["Path", "Photon"]}`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum EnabledBy {
    Switch(String),
    Value { key: String, is: Vec<SettingValue> },
}

impl EnabledBy {
    fn key(&self) -> &str {
        match self {
            Self::Switch(name) => name.strip_prefix('!').unwrap_or(name),
            Self::Value { key, .. } => key,
        }
    }
}

// A malformed hint must never hide a working field.
fn hint<'de, D, T>(d: D) -> std::result::Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value: serde_json::Value = Deserialize::deserialize(d)?;
    Ok(serde_json::from_value(value).ok())
}

fn hint_or_default<'de, D, T>(d: D) -> std::result::Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    Ok(hint(d)?.unwrap_or_default())
}

impl RendererSetting {
    /// A setting without hints.
    pub fn new(key: &str, label: &str, kind: SettingKind, default: SettingValue) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            kind,
            default,
            color: None,
            choices: Vec::new(),
            min: None,
            max: None,
            unit: None,
            hint: None,
            tab: None,
            section: None,
            enabled_by: None,
            shown_by: None,
            choices_change: false,
            file: false,
            extensions: Vec::new(),
            folder: false,
        }
    }

    /// `value` as this setting's kind; `None` when it can't be one.
    pub fn coerce(&self, value: &SettingValue) -> Option<SettingValue> {
        match self.kind {
            SettingKind::Bool => value.flag().map(SettingValue::Bool),
            SettingKind::Int => value
                .number()
                .filter(|n| n.is_finite())
                .map(|n| SettingValue::Int(n.round() as i64)),
            SettingKind::Float => value
                .number()
                .filter(|n| n.is_finite())
                .map(SettingValue::Float),
            SettingKind::String => match value {
                SettingValue::Text(t) => Some(SettingValue::Text(t.clone())),
                other => Some(SettingValue::Text(other.to_string())),
            },
        }
    }

    /// `value` when this setting takes it: its kind, one of its choices
    /// (any value when the kit changes them: the list may not be the one
    /// this scene needs yet), inside its range.
    fn accept(&self, value: &SettingValue) -> Option<SettingValue> {
        self.coerce(value)
            .filter(|v| self.choices_change || self.choices.is_empty() || self.offers(v))
            .filter(|v| v.number().is_none_or(|n| self.in_range(n)))
    }

    /// Whether `rule` names this setting and some value of it that the
    /// setting can have.
    fn can_meet(&self, rule: &EnabledBy) -> bool {
        rule.key() == self.key
            && match rule {
                EnabledBy::Switch(_) => true,
                EnabledBy::Value { is, .. } => is.iter().any(|v| self.accept(v).is_some()),
            }
    }

    /// Whether `value` is one of its choices.
    pub fn offers(&self, value: &SettingValue) -> bool {
        self.choices.iter().any(|c| c.value == *value)
    }

    /// A value a scene holds, which another version of the kit may have
    /// written: a number is moved into the range, and one that is no
    /// longer a choice is dropped.
    fn fit(&self, value: &SettingValue) -> Option<SettingValue> {
        let value = self.coerce(value)?;
        let value = match value.number().filter(|n| !self.in_range(*n)) {
            Some(n) => {
                let low = self.min.map_or(n, |min| n.max(min));
                self.coerce(&SettingValue::Float(
                    self.max.map_or(low, |max| low.min(max)),
                ))?
            }
            None => value,
        };
        self.accept(&value)
    }

    fn in_range(&self, n: f64) -> bool {
        self.min.is_none_or(|min| n >= min) && self.max.is_none_or(|max| n <= max)
    }

    /// Text typed for this setting (`true`, `16`, `0.5`, a choice's name,
    /// anything for a text setting) as its value.
    pub fn parse(&self, text: &str) -> Option<SettingValue> {
        let t = text.trim();
        if !self.choices.is_empty() {
            let named = self.choice_named(t).cloned();
            if named.is_some() || !self.choices_change {
                return named;
            }
        }
        let typed = match self.kind {
            SettingKind::String => return Some(SettingValue::Text(text.to_owned())),
            SettingKind::Bool => match t.to_ascii_lowercase().as_str() {
                "true" | "on" | "yes" | "1" => SettingValue::Bool(true),
                "false" | "off" | "no" | "0" => SettingValue::Bool(false),
                _ => return None,
            },
            SettingKind::Int | SettingKind::Float => SettingValue::Float(t.parse().ok()?),
        };
        self.accept(&typed)
    }

    /// The choice `text` names: by its value first, then by its label, in
    /// any case when neither is spelled just so.
    fn choice_named(&self, text: &str) -> Option<&SettingValue> {
        let find = |same: fn(&str, &str) -> bool| {
            let by_value = self
                .choices
                .iter()
                .find(|c| same(&c.value.to_string(), text));
            by_value.or_else(|| self.choices.iter().find(|c| same(&c.label, text)))
        };
        find(|a, b| a == b)
            .or_else(|| find(str::eq_ignore_ascii_case))
            .map(|c| &c.value)
    }

    /// `value` as people read it: a choice by its label.
    pub fn text(&self, value: &SettingValue) -> String {
        self.choices
            .iter()
            .find(|c| c.value == *value)
            .map_or_else(|| value.to_string(), |c| c.label.clone())
    }

    /// What it takes, for messages ("a whole number from 1 to 16").
    pub fn takes(&self) -> String {
        if !self.choices.is_empty() {
            let names: Vec<&str> = self.choices.iter().map(|c| c.label.as_str()).collect();
            return format!("one of {}", names.join(", "));
        }
        let kind = self.kind.describe();
        match (self.min, self.max) {
            (Some(min), Some(max)) => format!("{kind} from {min} to {max}"),
            (Some(min), None) => format!("{kind}, {min} or more"),
            (None, Some(max)) => format!("{kind}, {max} or less"),
            (None, None) => kind.into(),
        }
    }

    fn takes_choices(&self) -> bool {
        matches!(self.kind, SettingKind::Int | SettingKind::String)
    }

    /// The choices in `listed` this setting can show, each value once.
    pub(super) fn usable_choices(&self, listed: Vec<SettingChoice>) -> Vec<SettingChoice> {
        let mut choices: Vec<SettingChoice> = Vec::new();
        for c in listed {
            if let Some(value) = self.coerce(&c.value).filter(|_| self.takes_choices())
                && !c.label.trim().is_empty()
                && !choices.iter().any(|o| o.value == value)
            {
                choices.push(SettingChoice { value, ..c });
            }
        }
        choices
    }

    fn default_choice(&self) -> SettingChoice {
        let label = self.default.to_string();
        SettingChoice {
            value: self.default.clone(),
            label: if label.trim().is_empty() {
                "Default".into()
            } else {
                label
            },
        }
    }

    /// Leaves out the hints that don't fit this setting's kind or default.
    fn check_hints(&mut self) {
        let numeric = matches!(self.kind, SettingKind::Int | SettingKind::Float);
        let limits = [self.min, self.max].into_iter().flatten();
        let whole = |n: f64| self.kind != SettingKind::Int || n.fract() == 0.;
        let fits = numeric
            && limits.clone().all(|n| n.is_finite() && whole(n))
            && self.default.number().is_some_and(|n| self.in_range(n));
        if !fits {
            (self.min, self.max) = (None, None);
        }
        let listed = std::mem::take(&mut self.choices);
        let choices = self.usable_choices(listed);
        self.choices_change &= self.takes_choices();
        if choices.iter().any(|c| c.value == self.default) {
            self.choices = choices;
        } else if self.choices_change {
            // The kit names them later; until then there is the default.
            self.choices = vec![self.default_choice()];
        }
        if !self.choices.is_empty() {
            // The list says which numbers it takes.
            (self.min, self.max) = (None, None);
        }
        self.file &= self.kind == SettingKind::String && self.choices.is_empty();
        self.folder &= self.file;
        for extension in std::mem::take(&mut self.extensions) {
            let extension = extension.trim().trim_start_matches('.');
            if self.file && !self.folder && !extension.is_empty() {
                self.extensions.push(extension.to_owned());
            }
        }
        if !numeric || !self.choices.is_empty() {
            self.unit = None;
        }
        tidy([
            &mut self.unit,
            &mut self.hint,
            &mut self.tab,
            &mut self.section,
        ]);
    }
}

/// Trims each text; one with nothing in it is left out.
fn tidy<const N: usize>(texts: [&mut Option<String>; N]) {
    for text in texts {
        *text = text
            .take()
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty());
    }
}

/// The buttons a helper's `list` or a manifest declares beside `settings`.
/// One without a label or a command is left out.
pub(super) fn usable_buttons(
    listed: Vec<RendererButton>,
    settings: &[RendererSetting],
) -> Vec<RendererButton> {
    let mut buttons = listed;
    buttons.retain(|b| !b.label.trim().is_empty() && !b.command.trim().is_empty());
    for b in &mut buttons {
        tidy([&mut b.hint, &mut b.tab, &mut b.section]);
        b.enabled_by
            .take_if(|by| !settings.iter().any(|s| s.key == by.key()));
        b.shown_by
            .take_if(|by| !settings.iter().any(|s| s.can_meet(by)));
    }
    buttons
}

/// The settings a helper's `list` declares for one renderer. One that
/// can't be read, of an unknown kind or listed twice is left out.
pub(super) fn from_list(listed: Vec<serde_json::Value>) -> Vec<RendererSetting> {
    let mut settings: Vec<RendererSetting> = Vec::new();
    for s in listed {
        let Ok(mut s) = serde_json::from_value::<RendererSetting>(s) else {
            continue;
        };
        let Some(default) = s.coerce(&s.default) else {
            continue;
        };
        if s.key.trim().is_empty() || settings.iter().any(|o| o.key == s.key) {
            continue;
        }
        s.default = default;
        s.check_hints();
        settings.push(s);
    }
    // Only a setting above it may hide a row, and only until it has a value
    // it can have: so no row is hidden for good.
    for i in 0..settings.len() {
        let (above, rest) = settings.split_at_mut(i);
        rest[0]
            .shown_by
            .take_if(|by| !above.iter().any(|s| s.can_meet(by)));
    }
    // A colour is one row: its three numbers sit where the red one does.
    for i in 0..settings.len().saturating_sub(2) {
        let red = settings[i].clone();
        let Some(color) = &red.color else { continue };
        if settings[i + 1].key == color.green && settings[i + 2].key == color.blue {
            for channel in &mut settings[i + 1..i + 3] {
                channel.tab.clone_from(&red.tab);
                channel.section.clone_from(&red.section);
                channel.enabled_by.clone_from(&red.enabled_by);
                channel.shown_by.clone_from(&red.shown_by);
            }
        }
    }
    // A rule naming a setting that isn't there greys nothing out.
    let keys: Vec<String> = settings.iter().map(|s| s.key.clone()).collect();
    for s in &mut settings {
        s.enabled_by
            .take_if(|by| by.key() == s.key || !keys.iter().any(|k| k == by.key()));
    }
    settings
}

/// Rows that share a tab and a section, in the order the kit lists them.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingSection {
    pub tab: Option<String>,
    pub name: Option<String>,
    pub settings: Vec<RendererSetting>,
    /// Under the rows.
    pub buttons: Vec<RendererButton>,
}

impl super::kit_render::KitRenderer {
    /// The tabs its settings and then its buttons name, in the order it
    /// first names them.
    pub fn setting_tabs(&self) -> Vec<&str> {
        let mut tabs: Vec<&str> = Vec::new();
        let rows = self.settings.iter().map(|s| &s.tab);
        let named = rows.chain(self.buttons.iter().map(|b| &b.tab));
        for tab in named.filter_map(|tab| tab.as_deref()) {
            if !tabs.contains(&tab) {
                tabs.push(tab);
            }
        }
        tabs
    }

    /// The sections of `tab` (none: the settings that name no tab): the
    /// rows without a section first, then each section in the order the
    /// kit first names it (UIC-105).
    pub fn setting_sections(&self, tab: Option<&str>) -> Vec<SettingSection> {
        let section = |name: Option<&str>| SettingSection {
            tab: tab.map(str::to_owned),
            name: name.map(str::to_owned),
            settings: Vec::new(),
            buttons: Vec::new(),
        };
        let mut sections = vec![section(None)];
        let place = |sections: &mut Vec<SettingSection>, name: &Option<String>| {
            let at = sections.iter().position(|o| o.name == *name);
            at.unwrap_or_else(|| {
                sections.push(section(name.as_deref()));
                sections.len() - 1
            })
        };
        for s in self.settings.iter().filter(|s| s.tab.as_deref() == tab) {
            let at = place(&mut sections, &s.section);
            sections[at].settings.push(s.clone());
        }
        for b in self.buttons.iter().filter(|b| b.tab.as_deref() == tab) {
            let at = place(&mut sections, &b.section);
            sections[at].buttons.push(b.clone());
        }
        sections.retain(|s| !s.settings.is_empty() || !s.buttons.is_empty());
        sections
    }

    /// The sections of `tab` with the rows that show with the values in
    /// `settings`. A section or a tab with none of its rows left isn't there.
    pub fn shown_sections(
        &self,
        settings: &RenderSettings,
        tab: Option<&str>,
    ) -> Vec<SettingSection> {
        let mut sections = self.setting_sections(tab);
        for section in &mut sections {
            let shows = |rule: &Option<EnabledBy>| self.shows(settings, rule.as_ref());
            section.settings.retain(|s| shows(&s.shown_by));
            section.buttons.retain(|b| shows(&b.shown_by));
        }
        sections.retain(|s| !s.settings.is_empty() || !s.buttons.is_empty());
        sections
    }

    /// The tabs of [`Self::setting_tabs`] with a row to show.
    pub fn shown_tabs(&self, settings: &RenderSettings) -> Vec<&str> {
        let mut tabs = self.setting_tabs();
        tabs.retain(|tab| !self.shown_sections(settings, Some(tab)).is_empty());
        tabs
    }

    /// Whether what has the `shown_by` rule `rule` shows now. A row that a
    /// hidden setting would show is hidden too.
    fn shows(&self, settings: &RenderSettings, rule: Option<&EnabledBy>) -> bool {
        self.unmet(settings, rule, |s| s.shown_by.as_ref())
            .is_none()
    }

    /// Why `setting` does nothing with the values in `settings`; `None`
    /// while it applies. A setting whose own switch is greyed out is too.
    pub fn greyed_out(
        &self,
        settings: &RenderSettings,
        setting: &RendererSetting,
    ) -> Option<String> {
        self.not_enabled(settings, setting.enabled_by.as_ref())
    }

    /// Why what `rule` allows does nothing now; `None` while it applies.
    pub fn not_enabled(
        &self,
        settings: &RenderSettings,
        rule: Option<&EnabledBy>,
    ) -> Option<String> {
        self.unmet(settings, rule, |s| s.enabled_by.as_ref())
    }

    /// What keeps `rule` from being met: the setting it names, or that
    /// setting's own rule, which `next` gives.
    fn unmet<'a>(
        &'a self,
        settings: &RenderSettings,
        rule: Option<&'a EnabledBy>,
        next: impl Fn(&'a RendererSetting) -> Option<&'a EnabledBy>,
    ) -> Option<String> {
        let mut rule = rule;
        // At most once per setting, so rules that name each other end.
        for _ in 0..=self.settings.len() {
            let by = rule?;
            let master = self.setting(by.key())?;
            let value = setting_value(settings, &self.id, master);
            let on = match &value {
                SettingValue::Text(t) => !t.is_empty(),
                other => other.flag().unwrap_or(false),
            };
            let label = &master.label;
            match by {
                EnabledBy::Switch(name) if name.starts_with('!') && on => {
                    let off = if master.kind == SettingKind::String {
                        "empty"
                    } else {
                        "off"
                    };
                    return Some(format!("Used while {label} is {off}"));
                }
                EnabledBy::Switch(name) if !name.starts_with('!') && !on => {
                    let on = if master.kind == SettingKind::String {
                        "set"
                    } else {
                        "on"
                    };
                    return Some(format!("Used while {label} is {on}"));
                }
                EnabledBy::Value { is, .. }
                    if !is.iter().any(|v| master.coerce(v).as_ref() == Some(&value)) =>
                {
                    let names: Vec<String> = is
                        .iter()
                        .filter_map(|v| master.coerce(v))
                        .map(|v| master.text(&v))
                        .collect();
                    return Some(format!("Used while {label} is {}", names.join(" or ")));
                }
                _ => rule = next(master),
            }
        }
        None
    }
}

/// The value a scene gives `renderer`'s `setting`: the one stored in its
/// Render settings, else the renderer's default.
pub fn setting_value(
    settings: &RenderSettings,
    renderer: &str,
    setting: &RendererSetting,
) -> SettingValue {
    settings
        .renderer_settings
        .get(renderer)
        .and_then(|values| values.get(&setting.key))
        .and_then(|v| setting.fit(v))
        .unwrap_or_else(|| setting.default.clone())
}

/// The values the snapshot sends the scene's renderer: the ones the scene
/// changed, as the Render item shows them. A setting the kit no longer
/// lists goes as it is; so does everything while the kit is missing.
pub fn sent_settings(settings: &RenderSettings) -> BTreeMap<String, SettingValue> {
    let id = &settings.renderer;
    let mut values = settings
        .renderer_settings
        .get(id)
        .cloned()
        .unwrap_or_default();
    if values.is_empty() || is_built_in_renderer(id) {
        return values;
    }
    if let Some(renderer) = super::kit_render::renderer(id) {
        for setting in &renderer.settings {
            if values.contains_key(&setting.key) {
                let value = setting_value(settings, id, setting);
                if value == setting.default {
                    values.remove(&setting.key);
                } else {
                    values.insert(setting.key.clone(), value);
                }
            }
        }
    }
    values
}

/// Store `value` for `renderer`'s `setting` in `settings`, as the
/// setting's kind. A value equal to the default is removed, so a scene
/// keeps only what the user changed.
pub fn set_setting_value(
    settings: &mut RenderSettings,
    renderer: &str,
    setting: &RendererSetting,
    value: &SettingValue,
) -> Result<()> {
    let value = setting
        .accept(value)
        .ok_or_else(|| format!("{} takes {}", setting.label, setting.takes()))?;
    let values = settings
        .renderer_settings
        .entry(renderer.to_owned())
        .or_default();
    if value == setting.default {
        values.remove(&setting.key);
    } else {
        values.insert(setting.key.clone(), value);
    }
    if values.is_empty() {
        settings.renderer_settings.remove(renderer);
    }
    Ok(())
}

impl SettingKind {
    /// What a value of this kind is, for messages.
    pub fn describe(self) -> &'static str {
        match self {
            Self::Bool => "true or false",
            Self::Int => "a whole number",
            Self::Float => "a number",
            Self::String => "text",
        }
    }
}
