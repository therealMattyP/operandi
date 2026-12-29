//! Sections a kit adds to Properties (`[[properties]]`, docs/KITS.md
//! "Properties sections"): rows for channels of the selected item or for
//! the kit's own settings, and buttons that run command lines. The app
//! draws them with the shared form (`kits/kit_property_ui.rs`, UIC-125).
use super::kit_manifest::{KitManifest, MeshOpField, check_inside};
use super::kit_setting_rows::{SettingDecl, check_decls};
use crate::Result;
use serde::Deserialize;
use serde_json::Value;

/// Longest tab name, so a kit's tab fits the strip.
const MAX_TAB: usize = 24;
/// Most sections one kit may add, and most rows and buttons in one.
const MOST: usize = 64;
/// What a button's line may hold: the ids of the selected items.
pub const ITEMS: &str = "{items}";
/// The word for every kind of item.
const ANY: &str = "any";

/// Where a section goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// Items of one kind (the words of `operandi.item.list`), or of every
    /// kind. A kit's own kinds count too.
    Item(Option<String>),
    /// The tool this command starts.
    Tool(String),
    /// One native Material layer in the Shader Tree.
    Material,
}

/// One `[[properties]]`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SectionDecl {
    /// `item:<kind>`, `item:any`, `tool:<command>` or `material`.
    pub target: String,
    /// The section's name.
    pub label: String,
    /// `item:` only: the tab it goes in, one the item has or a new one.
    /// Without it, a tab named after the kit.
    #[serde(default)]
    pub tab: Option<String>,
    /// Material only: show for this active renderer id.
    #[serde(default)]
    pub renderer: Option<String>,
    /// A renderer string setting holding an object keyed by exact material tag.
    #[serde(default)]
    pub material_map: Option<String>,
    /// The section shows only while this line can run (UIC-215).
    #[serde(default)]
    pub when: Option<String>,
    #[serde(default, rename = "field")]
    pub fields: Vec<FieldDecl>,
    #[serde(default, rename = "button")]
    pub buttons: Vec<ButtonDecl>,
}

/// One `[[properties.field]]`: a channel, a preference or a material value.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldDecl {
    /// The channel, by the name `item.channel` takes. A user channel's
    /// name works too.
    #[serde(default)]
    pub channel: Option<String>,
    /// The key of one of the kit's `[[setting]]`s, which says the rest.
    #[serde(default)]
    pub setting: Option<String>,
    /// Member of the current tag's object in the section's material map.
    #[serde(default)]
    pub material: Option<String>,
    /// A preceding material check box, negated with a leading !.
    #[serde(default)]
    pub enabled_by: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub default: Option<toml::Value>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub choices: Vec<String>,
    #[serde(default)]
    pub hint: Option<String>,
}

/// One `[[properties.button]]`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ButtonDecl {
    pub label: String,
    /// The line it runs; `{items}` becomes the selected items' ids.
    pub command: String,
    /// Append the displayed layer and, when present, its group and tag.
    #[serde(default)]
    pub material_context: bool,
    /// A square picture in the kit folder.
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub hint: Option<String>,
}

impl Place {
    /// Whether an item's section belongs on `item`.
    pub fn fits(&self, item: &crate::Item) -> bool {
        match self {
            Self::Item(None) => true,
            Self::Item(Some(kind)) => {
                crate::item_query::kind(item) == kind
                    || item.kit.as_ref().is_some_and(|kit| kit.kind == *kind)
            }
            Self::Tool(_) | Self::Material => false,
        }
    }
}

impl SectionDecl {
    fn check_material_fields(&self, kit: &str, key: &str) -> Result<()> {
        let renderer = self.renderer.as_deref().unwrap_or_default();
        if !renderer.starts_with(&format!("{kit}."))
            || crate::kit_render::check_id(renderer).is_err()
        {
            return Err("material_map needs this kit's renderer id".into());
        }
        if key.trim().is_empty() || self.fields.is_empty() {
            return Err("material_map needs a setting key and at least one field".into());
        }
        let mut rows = Vec::<SettingDecl>::new();
        for field in &self.fields {
            if field.material.is_none()
                || field.setting.is_some()
                || field.channel.is_some()
                || field.kind.as_deref() == Some("file")
            {
                return Err("material_map takes only material fields, without files".into());
            }
            if let Some(condition) = &field.enabled_by {
                let key = condition.strip_prefix('!').unwrap_or(condition);
                if !rows.iter().any(|r| r.key == key && r.kind == "check") {
                    return Err(format!("enabled_by needs an earlier check field: {key}"));
                }
            }
            rows.extend(field.row());
        }
        check_decls(&rows)
    }

    /// Where it goes; an error says what `target` may be.
    pub fn place(&self) -> Result<Place> {
        if self.target == "material" {
            return Ok(Place::Material);
        }
        let kinds = crate::item_query::KINDS;
        match self.target.split_once(':') {
            Some(("item", ANY)) => Ok(Place::Item(None)),
            // A kit's own kind of item has a dot (`splat.cloud`).
            Some(("item", kind)) if kinds.contains(&kind) || kind.contains('.') => {
                Ok(Place::Item(Some(kind.to_owned())))
            }
            Some(("item", kind)) => Err(format!(
                "there is no kind of item \"{kind}\"; use {ANY}, {}, or a kit's own (kit.kind)",
                kinds.join(", ")
            )),
            Some(("tool", tool)) if !tool.trim().is_empty() => {
                Ok(Place::Tool(tool.trim().to_owned()))
            }
            _ => Err(format!(
                "target \"{}\" must be item:<kind>, tool:<command> or material",
                self.target
            )),
        }
    }
}

impl FieldDecl {
    /// The row of a channel or material field, as a setting's row: same kinds, ranges
    /// and text. `None` for a setting field.
    pub fn row(&self) -> Option<SettingDecl> {
        let channel = self.channel.as_ref().or(self.material.as_ref())?;
        Some(SettingDecl {
            key: self.material.clone().unwrap_or_else(|| "value".into()),
            label: self.label.clone().unwrap_or_else(|| channel.clone()),
            kind: self.kind.clone().unwrap_or_default(),
            default: self.default.clone(),
            min: self.min,
            max: self.max,
            choices: self.choices.clone(),
            extensions: Vec::new(),
            folder: false,
            hint: self.hint.clone(),
            section: None,
        })
    }

    /// [`Self::row`] as the app draws it holding `value`. With no default
    /// from the kit no value counts as changed.
    pub fn look(&self, value: Option<&Value>) -> Option<MeshOpField> {
        let mut look = self.row()?.field();
        if look.default.is_none() {
            look.default = value.and_then(|v| toml::Value::try_from(v).ok());
        }
        Some(look)
    }

    fn check(&self, kit: &KitManifest, on_item: bool) -> Result<()> {
        if self.material.is_some() || self.enabled_by.is_some() {
            return Err("material and enabled_by need a material_map".into());
        }
        match (&self.channel, &self.setting) {
            (Some(channel), None) => {
                if !on_item {
                    return Err("a tool's section has no item: use setting".into());
                }
                if channel.trim().is_empty() || channel.contains(char::is_whitespace) {
                    return Err(format!("\"{channel}\" isn't a channel name"));
                }
                if matches!(self.kind.as_deref(), None | Some("file")) {
                    return Err(format!(
                        "{channel} needs a kind: distance, angle, percent, number, count, choice, check or text"
                    ));
                }
                let row = self.row().into_iter().collect::<Vec<_>>();
                check_decls(&row)
                    .map_err(|why| format!("{channel}: {}", why.replace("Setting value", "it")))
            }
            (None, Some(key)) => {
                if !kit.settings.iter().any(|s| s.key == *key) {
                    return Err(format!("the kit has no [[setting]] \"{key}\""));
                }
                let own = Self {
                    channel: None,
                    setting: Some(key.clone()),
                    material: None,
                    enabled_by: None,
                    label: self.label.clone(),
                    kind: None,
                    default: None,
                    min: None,
                    max: None,
                    choices: Vec::new(),
                    hint: self.hint.clone(),
                };
                if *self != own {
                    return Err(format!(
                        "{key}: its kind, default, range and choices are the [[setting]]'s"
                    ));
                }
                Ok(())
            }
            _ => Err("a field has either channel or setting".into()),
        }
    }
}

impl KitManifest {
    /// `[[properties]]`: places that exist, rows with a channel or a
    /// setting of the kit's, lines the kit may run.
    pub(super) fn check_properties(&self) -> Result<()> {
        if self.properties.is_empty() {
            return Ok(());
        }
        if self.kit.api_version < 2 {
            return Err("[[properties]] needs api_version = 2 or later".into());
        }
        if self.properties.len() > MOST {
            return Err(format!("A kit can add {MOST} [[properties]] sections"));
        }
        let mut maps = std::collections::BTreeSet::new();
        self.properties.iter().try_for_each(|section| {
            if let Some(key) = &section.material_map
                && !maps.insert((&section.renderer, key))
            {
                return Err(format!(
                    "material_map {key} is listed twice for this renderer"
                ));
            }
            self.check_section(section)
                .map_err(|why| format!("Properties section \"{}\": {why}", section.label))
        })
    }

    fn check_section(&self, section: &SectionDecl) -> Result<()> {
        if section.label.trim().is_empty() {
            return Err("it needs a label".into());
        }
        let place = section.place()?;
        let on_item = matches!(place, Place::Item(_));
        if let Some(key) = &section.material_map {
            if place != Place::Material || self.kit.api_version < super::kit_manifest::RENDERER_API
            {
                return Err("material_map needs a material section and kit API 3 or later".into());
            }
            section.check_material_fields(&self.kit.id, key)?;
        } else if place == Place::Material && (!section.fields.is_empty() || section.tab.is_some())
        {
            return Err(
                "without material_map a material section takes buttons only, on Material Ref"
                    .into(),
            );
        }
        if let Some(renderer) = &section.renderer
            && (place != Place::Material
                || renderer.is_empty()
                || renderer.contains(char::is_whitespace))
        {
            return Err("renderer needs a renderer id on a material section".into());
        }
        if let Some(tab) = &section.tab {
            if !on_item {
                return Err("a tool's Properties have no tabs".into());
            }
            if tab.trim().is_empty() || tab.chars().count() > MAX_TAB {
                return Err(format!("tab must be 1 to {MAX_TAB} characters"));
            }
        }
        if section.fields.is_empty() && section.buttons.is_empty() {
            return Err("it has no [[properties.field]] and no [[properties.button]]".into());
        }
        if section.fields.len() > MOST || section.buttons.len() > MOST {
            return Err(format!("it can have {MOST} fields and {MOST} buttons"));
        }
        if let Some(when) = &section.when {
            self.check_line(when, "when")?;
        }
        if section.material_map.is_none() {
            for field in &section.fields {
                field.check(self, on_item)?;
            }
        }
        for button in &section.buttons {
            if button.material_context && place != Place::Material {
                return Err("material_context needs a material section".into());
            }
            if button.label.trim().is_empty() {
                return Err("a button needs a label".into());
            }
            self.check_line(&button.command, &format!("button \"{}\"", button.label))?;
            if let Some(icon) = &button.icon {
                check_inside(icon)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(api: u32, tables: &str) -> Result<KitManifest> {
        KitManifest::parse(&format!(
            "[kit]\nid = \"toy\"\nname = \"Toy\"\nversion = \"1.0.0\"\napi_version = {api}\nlicence = \"MIT\"\n{tables}"
        ))
    }

    #[test]
    fn sections_read_with_everything_optional_left_out() {
        let kit = parse(
            2,
            r#"
[[setting]]
key = "gauge"
label = "Gauge"
kind = "distance"

[[properties]]
target = "item:mesh"
label = "Cable"
[[properties.field]]
channel = "toy.cable.radius"
label = "Radius"
kind = "distance"
min = 0.0
[[properties.field]]
setting = "gauge"
[[properties.button]]
label = "Freeze"
command = "item.channel {items} visible"

[[properties]]
target = "tool:Bevel"
label = "Toy"
[[properties.button]]
label = "Bevel"
command = "Bevel"
"#,
        )
        .unwrap();
        let [item, tool] = &kit.properties[..] else {
            panic!("two sections");
        };
        assert_eq!(item.place(), Ok(Place::Item(Some("mesh".into()))));
        assert_eq!(item.fields[0].row().unwrap().label, "Radius");
        assert_eq!(item.fields[1].row(), None);
        assert_eq!(tool.place(), Ok(Place::Tool("Bevel".into())));
    }

    #[test]
    fn material_sections_take_buttons_and_an_optional_renderer() {
        let tables = r#"
[[properties]]
target = "material"
label = "Finish"
renderer = "toy.fast"
[[properties.button]]
label = "Edit"
command = "tool.set Move"
material_context = true
"#;
        let kit = parse(3, tables).unwrap();
        let section = &kit.properties[0];
        assert_eq!(section.place(), Ok(Place::Material));
        assert_eq!(section.renderer.as_deref(), Some("toy.fast"));
        assert!(section.buttons[0].material_context);
        let unfiltered = tables.replace("renderer = \"toy.fast\"", "");
        assert!(parse(3, &unfiltered).is_ok());
        for (bad, why) in [
            (tables.replace("toy.fast", " "), "renderer"),
            (tables.replace("material\"", "item:mesh\""), "renderer"),
            (
                unfiltered.replace("material\"", "tool:Move\""),
                "material_context",
            ),
            (tables.replace("renderer =", "tab ="), "buttons only"),
            (
                format!("{tables}\n[[properties.field]]\nsetting = \"gain\""),
                "buttons only",
            ),
        ] {
            assert!(parse(3, &bad).unwrap_err().contains(why), "{bad}");
        }
    }

    #[test]
    fn material_map_checks_ownership_types_and_dependencies() {
        let rows = r#"
[[properties]]
target = "material"
label = "Finish"
renderer = "toy.fast"
material_map = "finishes"
[[properties.field]]
material = "inherit"
kind = "check"
default = true
[[properties.field]]
material = "samples"
kind = "count"
min = 1
max = 16
default = 8
enabled_by = "!inherit"
"#;
        let kit = parse(3, rows).unwrap();
        let field = kit.properties[0].fields[1].row().unwrap();
        assert_eq!(field.key, "samples");
        assert_eq!(field.default_value(), 8);
        assert!(field.check(&Value::from(17)).is_err());
        assert!(parse(2, rows).is_err());
        assert!(parse(3, &rows.repeat(2)).is_err());
        for bad in [
            rows.replace("toy.fast", "other.fast"),
            rows.replace("toy.fast", "cycles"),
            rows.replace("target = \"material\"", "target = \"item:any\""),
            rows.replace("material_map", "tab"),
            rows.replace("!inherit", "samples"),
            rows.replace("samples", "inherit"),
            rows.replace("default = 8", "default = 17"),
            rows.replace("kind = \"count\"", "kind = \"file\""),
            rows.replace("material =", "setting ="),
        ] {
            assert!(parse(3, &bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_wrong_section_is_refused_saying_why() {
        let section = |target: &str, rest: &str| {
            format!("[[properties]]\ntarget = \"{target}\"\nlabel = \"Cable\"\n{rest}")
        };
        let button = "[[properties.button]]\nlabel = \"Go\"\ncommand = \"tool.set Move\"\n";
        let field = |rest: &str| format!("[[properties.field]]\n{rest}");
        for (api, tables, says) in [
            (1, section("item:mesh", button), "api_version = 2"),
            (2, section("item:teapot", button), "no kind of item"),
            (2, section("view:3d", button), "must be item:<kind>"),
            (2, section("item:mesh", ""), "it has no"),
            (
                2,
                section("item:mesh", &format!("tab = \" \"\n{button}")),
                "tab must be",
            ),
            (
                2,
                section("tool:Bevel", &format!("tab = \"A\"\n{button}")),
                "no tabs",
            ),
            (
                2,
                section("item:mesh", &field("label = \"A\"")),
                "either channel or setting",
            ),
            (
                2,
                section("item:mesh", &field("channel = \"a\"")),
                "needs a kind",
            ),
            (
                2,
                section("item:mesh", &field("setting = \"no\"")),
                "no [[setting]]",
            ),
            (
                2,
                section("tool:Bevel", &field("channel = \"a\"\nkind = \"number\"")),
                "use setting",
            ),
            (
                2,
                section("item:mesh", &field("channel = \"a\"\nkind = \"choice\"")),
                "a:",
            ),
            (
                2,
                section(
                    "item:mesh",
                    "[[properties.button]]\nlabel = \"Go\"\ncommand = \"toy.nothing\"",
                ),
                "isn't one of this kit's",
            ),
        ] {
            let error = parse(api, &tables).unwrap_err();
            assert!(error.contains(says), "{tables}: {error}");
        }
    }
}
