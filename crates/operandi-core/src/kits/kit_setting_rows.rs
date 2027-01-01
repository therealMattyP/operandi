//! A kit's own preferences (`[[setting]]`, kit platform design 2.4): the
//! rows a kit declares, what they hold now and how a value is kept.
//!
//! The app shows each kit's rows as a page under Kits in the Preferences
//! window, `pref.value kit.<kit id>.<key>` sets one, and the kit reads them
//! with `operandi.settings`. All three go through here, so none of them
//! can keep a value that doesn't fit its row. Values are in the units of
//! every kit field outside a panel (metres, radians, fractions).
//!
//! The values live in the kit's settings file (`kit_settings`), beside
//! whatever else the kit keeps there. Only those off their default are
//! written, so a new version's defaults reach the rest, and a choice is
//! written by its name, which survives a list in another order.
use crate::Result;
use crate::kit_fields;
use crate::kit_manifest::{MeshOpField, check_fields};
use crate::kits::kit_settings;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;

/// What a `[[setting]]` kind may be: the kinds of `[[importer.option]]`
/// and `file`, a path with a Browse… button.
pub const SETTING_KINDS: [&str; 9] = [
    "distance", "angle", "percent", "number", "count", "choice", "check", "text", "file",
];

/// The kinds that hold a number with a fraction.
const REAL_KINDS: [&str; 4] = ["distance", "angle", "percent", "number"];

/// One `[[setting]]`: a row of the kit's page in the Preferences window.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingDecl {
    /// Its name for `operandi.settings` and `pref.value`.
    pub key: String,
    pub label: String,
    /// One of [`SETTING_KINDS`].
    pub kind: String,
    /// The default; the kind's own default when left out.
    #[serde(default)]
    pub default: Option<toml::Value>,
    /// The range of a number (`count` without one: 0 to 1000).
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    /// `choice`: the names (the value is the index).
    #[serde(default)]
    pub choices: Vec<String>,
    /// `file`: the extensions Browse… offers; none offers every file.
    #[serde(default)]
    pub extensions: Vec<String>,
    /// `file`: Browse… asks for a folder instead of a file.
    #[serde(default)]
    pub folder: bool,
    /// A sentence of help, shown as the row's tooltip.
    #[serde(default)]
    pub hint: Option<String>,
    /// The foldable section the row sits in. Rows without one come first.
    #[serde(default)]
    pub section: Option<String>,
}

impl SettingDecl {
    /// The row as the kind of field every other kit table has; a path is
    /// text there.
    pub fn field(&self) -> MeshOpField {
        let whole = |limit: Option<f64>| limit.map(|x| x as u32);
        MeshOpField {
            key: self.key.clone(),
            label: self.label.clone(),
            kind: if self.kind == "file" {
                "text".into()
            } else {
                self.kind.clone()
            },
            default: self.default.clone(),
            min: whole(self.min),
            max: whole(self.max),
            choices: self.choices.clone(),
            hint: self.hint.clone(),
            port: None,
            after: None,
        }
    }

    fn is_real(&self) -> bool {
        REAL_KINDS.contains(&self.kind.as_str())
    }

    /// What it holds until someone changes it.
    pub fn default_value(&self) -> Value {
        // The manifest was refused if its default doesn't fit.
        let value = kit_fields::default_value(&self.field()).unwrap_or(Value::Null);
        self.same_number(value)
    }

    /// `value` when it fits the row; a choice may be named.
    pub fn check(&self, value: &Value) -> Result<Value> {
        let named = value.as_str().filter(|_| self.kind == "choice");
        let value = match named {
            Some(name) => json!(self.choice_named(name)?),
            None => value.clone(),
        };
        kit_fields::check_value(&self.field(), &value)?;
        if let Some(x) = value.as_f64().filter(|_| self.is_real())
            && !(self.min.is_none_or(|min| x >= min) && self.max.is_none_or(|max| x <= max))
        {
            return Err(format!("{} must be {}", self.key, self.range_text()));
        }
        Ok(self.same_number(value))
    }

    /// The value command text means: a percentage is a fraction or has a
    /// `%`, an angle is in radians or names its unit, a choice is a name or
    /// its index.
    pub fn parse(&self, text: &str) -> Result<Value> {
        use crate::command_names::{script_angle, script_percent};
        use crate::numeric::{Quantity, parse_quantity};
        let text = if matches!(self.kind.as_str(), "text" | "file") {
            text
        } else {
            text.trim()
        };
        let value = match self.kind.as_str() {
            "percent" => json!(script_percent(text)? / 100.),
            "angle" => json!(script_angle(text)?.to_radians()),
            "distance" => json!(parse_quantity(text, Quantity::Distance)?),
            "number" => json!(parse_quantity(text, Quantity::Scalar)?),
            "count" => text.parse::<u64>().map_or(Value::Null, |n| json!(n)),
            "check" => text
                .to_ascii_lowercase()
                .parse::<bool>()
                .map_or(Value::Null, |on| json!(on)),
            // A choice named "2" is that choice, not the third one.
            "choice" => match (self.choice_named(text), text.parse::<u64>()) {
                (Err(_), Ok(index)) => json!(index),
                (named, _) => json!(named?),
            },
            _ => json!(text),
        };
        self.check(&value)
    }

    /// `value` as command text, which [`Self::parse`] reads back.
    pub fn text(&self, value: &Value) -> String {
        match self.choice_name(value) {
            Some(name) => name.to_owned(),
            None => match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            },
        }
    }

    /// The value a settings file holds for this row; none when it no longer
    /// fits (another version of the kit wrote it).
    fn read(&self, kept: &Map<String, Value>) -> Option<Value> {
        self.check(kept.get(&self.key)?).ok()
    }

    /// `value` as the settings file holds it; nothing at the default.
    fn kept(&self, value: &Value) -> Option<Value> {
        (*value != self.default_value()).then(|| {
            self.choice_name(value)
                .map_or_else(|| value.clone(), |name| json!(name))
        })
    }

    fn choice_named(&self, name: &str) -> Result<usize> {
        let exact = self.choices.iter().position(|c| c == name);
        exact
            .or_else(|| {
                self.choices
                    .iter()
                    .position(|c| c.eq_ignore_ascii_case(name))
            })
            .ok_or_else(|| format!("{} must be one of {}", self.key, self.choices.join(", ")))
    }

    fn choice_name(&self, value: &Value) -> Option<&str> {
        let index = value.as_u64().filter(|_| self.kind == "choice")?;
        self.choices
            .get(usize::try_from(index).ok()?)
            .map(String::as_str)
    }

    /// 1 and 1.0 are the same number: a row with fractions always holds
    /// the second.
    fn same_number(&self, value: Value) -> Value {
        match value.as_f64().filter(|_| self.is_real()) {
            Some(x) => json!(x),
            None => value,
        }
    }

    fn range_text(&self) -> String {
        match (self.min, self.max) {
            (Some(min), Some(max)) => format!("{min} to {max}"),
            (Some(min), None) => format!("{min} or more"),
            (None, Some(max)) => format!("{max} or less"),
            (None, None) => "a number".into(),
        }
    }

    fn check_decl(&self) -> Result<()> {
        let who = format!("Setting {}", self.key);
        if self.label.trim().is_empty() {
            return Err(format!("{who} needs a label"));
        }
        if self.section.as_ref().is_some_and(|s| s.trim().is_empty()) {
            return Err(format!("{who}: a section needs a name"));
        }
        if self.kind != "file" && (self.folder || !self.extensions.is_empty()) {
            return Err(format!("{who}: only a file takes extensions or folder"));
        }
        let mut names = BTreeSet::new();
        if let Some(twice) = self.choices.iter().find(|c| !names.insert(*c)) {
            return Err(format!("{who} lists the choice \"{twice}\" twice"));
        }
        self.check_range(&who)?;
        self.check(&self.default_value())
            .map(|_| ())
            .map_err(|reason| format!("{who}: its default doesn't fit ({reason})"))
    }

    fn check_range(&self, who: &str) -> Result<()> {
        let limits = [self.min, self.max];
        if limits.iter().all(Option::is_none) {
            return Ok(());
        }
        if !self.is_real() && self.kind != "count" {
            return Err(format!("{who}: only a number takes min and max"));
        }
        if let (Some(min), Some(max)) = (self.min, self.max)
            && min > max
        {
            return Err(format!("{who}: min is above max"));
        }
        let whole = |x: f64| x.fract() == 0. && (0. ..=f64::from(u32::MAX)).contains(&x);
        let fits = |x: f64| x.is_finite() && (self.is_real() || whole(x));
        if !limits.into_iter().flatten().all(fits) {
            return Err(format!("{who}: min and max must be numbers its kind takes"));
        }
        Ok(())
    }
}

/// Checks a manifest's `[[setting]]` rows.
pub(crate) fn check_decls(decls: &[SettingDecl]) -> Result<()> {
    if let Some(d) = decls
        .iter()
        .find(|d| !SETTING_KINDS.contains(&d.kind.as_str()))
    {
        return Err(format!(
            "Setting {} has kind \"{}\"; use one of {}",
            d.key,
            d.kind,
            SETTING_KINDS.join(", ")
        ));
    }
    // Ranges first: a field's limits are whole numbers.
    for d in decls {
        d.check_range(&format!("Setting {}", d.key))?;
    }
    let fields: Vec<MeshOpField> = decls.iter().map(SettingDecl::field).collect();
    check_fields("[[setting]]", &fields, &SETTING_KINDS)?;
    decls.iter().try_for_each(SettingDecl::check_decl)
}

/// The settings of one kit that is on.
#[derive(Clone, Debug, PartialEq)]
pub struct KitSettings {
    pub kit: String,
    /// The kit's name, which its page has.
    pub name: String,
    pub rows: Vec<SettingDecl>,
}

impl KitSettings {
    /// The row named `key`, in any case if none is spelled just so.
    pub fn row(&self, key: &str) -> Option<&SettingDecl> {
        self.rows
            .iter()
            .find(|r| r.key == key)
            .or_else(|| self.rows.iter().find(|r| r.key.eq_ignore_ascii_case(key)))
    }

    /// Every row's value now, by key.
    pub fn values(&self, folder: &Path) -> Result<Map<String, Value>> {
        let kept = kit_settings::all(folder, &self.kit)?;
        Ok(self.fill(&kept))
    }

    fn fill(&self, kept: &Map<String, Value>) -> Map<String, Value> {
        self.rows
            .iter()
            .map(|r| {
                let value = r.read(kept).unwrap_or_else(|| r.default_value());
                (r.key.clone(), value)
            })
            .collect()
    }

    /// Puts every row back to its default; what else the kit keeps stays.
    /// The rows that weren't at theirs.
    pub fn reset(&self, folder: &Path) -> Result<Vec<String>> {
        let mut changed = Vec::new();
        for row in &self.rows {
            if set(folder, &self.kit, &row.key, None)? {
                changed.push(row.key.clone());
            }
        }
        Ok(changed)
    }
}

/// The settings of the kits that are on, by kit id.
static KITS: Mutex<BTreeMap<String, KitSettings>> = Mutex::new(BTreeMap::new());

fn table() -> std::sync::MutexGuard<'static, BTreeMap<String, KitSettings>> {
    KITS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Kit `kit` is on and has `rows` (none: it has no page).
pub fn set_kit(kit: &str, name: &str, rows: &[SettingDecl]) {
    if rows.is_empty() {
        return forget_kit(kit);
    }
    let settings = KitSettings {
        kit: kit.into(),
        name: name.into(),
        rows: rows.to_vec(),
    };
    table().insert(kit.into(), settings);
}

/// Kit `kit` went off: its page goes, its values stay in its file.
pub fn forget_kit(kit: &str) {
    table().remove(kit);
}

/// The settings of kit `kit`, while it is on and has any.
pub fn kit(kit: &str) -> Option<KitSettings> {
    table().get(kit).cloned()
}

/// Everything kit `kit` keeps, with a value for each of its rows
/// (`operandi.settings.all`).
pub fn all(folder: &Path, kit_id: &str) -> Result<Map<String, Value>> {
    let mut kept = kit_settings::all(folder, kit_id)?;
    if let Some(settings) = kit(kit_id) {
        let rows = settings.fill(&kept);
        kept.extend(rows);
    }
    Ok(kept)
}

/// Keeps `value` under `key` for kit `kit_id`; `None` forgets it, which
/// puts a row back to its default. A value that doesn't fit its row is
/// refused; a key that isn't a row takes anything. Every change goes
/// through here: the page, Reset Panel, `pref.value` and the kit's code.
/// Whether it changed anything; the app then tells the kit
/// (`settings_changed`).
pub fn set(folder: &Path, kit_id: &str, key: &str, value: Option<Value>) -> Result<bool> {
    let settings = kit(kit_id);
    let row = settings
        .as_ref()
        .and_then(|s| s.rows.iter().find(|r| r.key == key));
    let value = match (row, value) {
        (Some(row), Some(value)) => row.kept(&row.check(&value)?),
        (_, value) => value,
    };
    kit_settings::set(folder, kit_id, key, value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit_manifest::KitManifest;

    fn manifest(api: u32, rows: &str) -> Result<KitManifest> {
        KitManifest::parse(&format!(
            "[kit]\nid = \"toy\"\nname = \"Toy\"\nversion = \"1\"\napi_version = {api}\nlicence = \"MIT\"\n{rows}"
        ))
    }

    const ROWS: &str = r#"
[[setting]]
key = "size"
label = "Size"
kind = "distance"
default = 1
min = 0
max = 10

[[setting]]
key = "quality"
label = "Quality"
kind = "choice"
choices = ["Draft", "Good", "2"]
default = 1

[[setting]]
key = "turn"
label = "Turn"
kind = "angle"

[[setting]]
key = "mix"
label = "Mix"
kind = "percent"
default = 0.5

[[setting]]
key = "tries"
label = "Tries"
kind = "count"
min = 1
max = 5000

[[setting]]
key = "live"
label = "Live"
kind = "check"

[[setting]]
key = "library"
label = "Library"
kind = "file"
folder = true
section = "Files"
"#;

    fn rows() -> Vec<SettingDecl> {
        manifest(2, ROWS).unwrap().settings
    }

    fn row(key: &str) -> SettingDecl {
        rows().into_iter().find(|r| r.key == key).unwrap()
    }

    #[test]
    fn rows_that_make_no_sense_are_refused() {
        let one = |fields: &str| {
            let text = format!("[[setting]]\nkey = \"a\"\nlabel = \"A\"\n{fields}");
            manifest(2, &text).unwrap_err()
        };
        for (fields, says) in [
            ("kind = \"colour\"", "use one of"),
            ("kind = \"text\"\nmin = 1", "only a number"),
            ("kind = \"number\"\nmin = 2\nmax = 1", "above max"),
            ("kind = \"number\"\nmin = 1", "default doesn't fit"),
            ("kind = \"count\"\nmin = 0.5", "min and max"),
            ("kind = \"choice\"", "lists no choices"),
            ("kind = \"choice\"\nchoices = [\"x\", \"x\"]", "twice"),
            ("kind = \"text\"\nfolder = true", "only a file"),
            ("kind = \"check\"\ndefault = 1", "doesn't fit"),
            ("kind = \"text\"\nremember = false", "unknown field"),
        ] {
            let error = one(fields);
            assert!(error.contains(says), "{fields}: {error}");
        }
        let twice = ROWS.replace("key = \"mix\"", "key = \"turn\"");
        assert!(manifest(2, &twice).unwrap_err().contains("listed twice"));
        assert!(manifest(1, ROWS).unwrap_err().contains("api_version = 2"));
        assert!(manifest(3, ROWS).is_ok());
    }

    #[test]
    fn command_text_reads_back_as_the_value() {
        for (key, text, value) in [
            ("size", "2.5", json!(2.5)),
            ("quality", "draft", json!(0)),
            ("quality", "0", json!(0)),
            ("quality", "2", json!(2)),
            ("mix", "0.25", json!(0.25)),
            ("mix", "25%", json!(0.25)),
            ("tries", "4000", json!(4000)),
            ("live", "True", json!(true)),
            ("library", " a b ", json!(" a b ")),
        ] {
            let row = row(key);
            assert_eq!(row.parse(text), Ok(value.clone()), "{key} {text}");
            assert_eq!(row.parse(&row.text(&value)), Ok(value), "{key}");
        }
        let turn = row("turn").parse("90deg").unwrap().as_f64().unwrap();
        assert!((turn - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        for (key, text) in [
            ("size", "11"),
            ("size", "wide"),
            ("quality", "Best"),
            ("quality", "7"),
            ("tries", "0"),
            ("tries", "1.5"),
            ("live", "maybe"),
        ] {
            assert!(row(key).parse(text).is_err(), "{key} {text}");
        }
    }

    #[test]
    fn the_file_holds_what_differs_and_choices_by_name() {
        let folder =
            std::env::temp_dir().join(format!("operandi-kit-setting-rows-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let kit_id = "rows_toy";
        set_kit(kit_id, "Toy", &rows());
        assert_eq!(all(&folder, kit_id).unwrap()["size"], json!(1.0));
        assert!(!kit_settings::has_any(&folder, kit_id));

        set(&folder, kit_id, "quality", Some(json!(0))).unwrap();
        set(&folder, kit_id, "size", Some(json!(1))).unwrap();
        set(&folder, kit_id, "extra", Some(json!([1]))).unwrap();
        let kept = kit_settings::all(&folder, kit_id).unwrap();
        assert_eq!(
            json!(kept),
            json!({"quality": "Draft", "extra": [1]}),
            "the size is at its default"
        );
        assert!(set(&folder, kit_id, "size", Some(json!("big"))).is_err());
        assert!(set(&folder, kit_id, "size", Some(json!(11))).is_err());

        // A new version lists the choices in another order and drops one.
        let mut newer = rows();
        newer[1].choices = vec!["Good".into(), "Draft".into()];
        set_kit(kit_id, "Toy", &newer);
        assert_eq!(all(&folder, kit_id).unwrap()["quality"], json!(1));
        newer[1].choices = vec!["Good".into(), "Best".into()];
        set_kit(kit_id, "Toy", &newer);
        assert_eq!(
            all(&folder, kit_id).unwrap()["quality"],
            json!(1),
            "a choice that is gone gives the default"
        );

        kit(kit_id).unwrap().reset(&folder).unwrap();
        let kept = kit_settings::all(&folder, kit_id).unwrap();
        assert_eq!(json!(kept), json!({"extra": [1]}));
        forget_kit(kit_id);
        assert!(kit(kit_id).is_none());
        assert_eq!(all(&folder, kit_id).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
