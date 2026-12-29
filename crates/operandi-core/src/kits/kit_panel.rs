//! The values shown in kits' panels (`[[panel]]`, KIT-4: kits describe
//! forms, the app draws them; docs/KITS.md).
//!
//! One table for every panel of every kit that is on, keyed
//! `<kit id>.<panel id>`. The app draws a panel from it and writes the
//! person's edits back; scripts and kit commands read it with the query
//! `operandi.kit.panelGet` (answered here) and set it with
//! `operandi.kit.panelSet`. The key `status` is the panel's status line
//! ("Connected"), the key `.hidden` the values it doesn't show now.
//! The app keeps the values across restarts ([`kept_values`],
//! [`restore`]; docs/KITS.md "Kept values"); the status line, `.hidden` and
//! a field with `remember = false` always start fresh.
use crate::Result;
use crate::kit_manifest::{PANEL_STATUS, PanelDecl, PanelField, is_text_kind};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

/// One panel: what it shows and its values now.
#[derive(Clone, Debug, PartialEq)]
pub struct KitPanel {
    pub kit: String,
    /// The kit's name, for the window title.
    pub kit_name: String,
    pub decl: PanelDecl,
    /// Values by field key, as JSON (numbers, booleans, choice indices,
    /// text).
    pub values: BTreeMap<String, Value>,
    /// The status line's text, when the panel has one.
    pub status: Option<String>,
    /// The values the kit doesn't show now (`.hidden`: a renderer's
    /// settings of another kernel). They keep their values.
    pub hidden: BTreeSet<String>,
    /// Kept choices whose name isn't offered yet, by field key: a kit that
    /// names its choices while it runs (`<key>.choices`) gets the kept one
    /// back once it offers it.
    pub waiting: BTreeMap<String, String>,
}

impl KitPanel {
    /// `<kit id>.<panel id>`.
    pub fn id(&self) -> String {
        panel_id(&self.kit, &self.decl.id)
    }
}

struct Table {
    panels: BTreeMap<String, KitPanel>,
    /// Goes up on every change, so the app knows to redraw.
    revision: u64,
}

static PANELS: Mutex<Table> = Mutex::new(Table {
    panels: BTreeMap::new(),
    revision: 0,
});

fn table() -> std::sync::MutexGuard<'static, Table> {
    PANELS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A panel's full id.
pub fn panel_id(kit: &str, panel: &str) -> String {
    format!("{kit}.{panel}")
}

/// Kit `kit`'s panels are shown (it was turned on): each starts at its
/// defaults, or keeps the values it had when the same panel is set up
/// again with the same fields (a reload).
pub fn set_kit_panels(kit: &str, kit_name: &str, decls: &[PanelDecl]) {
    let mut t = table();
    let old: BTreeMap<String, KitPanel> = t
        .panels
        .iter()
        .filter(|(_, p)| p.kit == kit)
        .map(|(id, p)| (id.clone(), p.clone()))
        .collect();
    t.panels.retain(|_, p| p.kit != kit);
    for decl in decls {
        let id = panel_id(kit, &decl.id);
        let mut values = BTreeMap::new();
        for f in &decl.fields {
            let kept = old
                .get(&id)
                .and_then(|p| p.values.get(&f.key))
                .filter(|v| check_value(f, v).is_ok())
                .cloned();
            let v = kept
                .or_else(|| default_value(f).ok())
                .unwrap_or(Value::Null);
            values.insert(f.key.clone(), v);
        }
        let status = decl.status.as_ref().map(|s| {
            old.get(&id)
                .and_then(|p| p.status.clone())
                .unwrap_or_else(|| s.clone())
        });
        let hidden = old.get(&id).map(|p| p.hidden.clone()).unwrap_or_default();
        let hidden = hidden
            .into_iter()
            .filter(|k| decl.fields.iter().any(|f| &f.key == k))
            .collect();
        let waiting = old.get(&id).map(|p| p.waiting.clone()).unwrap_or_default();
        t.panels.insert(
            id,
            KitPanel {
                kit: kit.into(),
                kit_name: kit_name.into(),
                decl: decl.clone(),
                values,
                status,
                hidden,
                waiting,
            },
        );
    }
    t.revision += 1;
}

/// Kit `kit` went off: its panels go.
pub fn forget_kit(kit: &str) {
    let mut t = table();
    let before = t.panels.len();
    t.panels.retain(|_, p| p.kit != kit);
    if t.panels.len() != before {
        t.revision += 1;
    }
}

/// Every panel shown, by id.
pub fn panels() -> Vec<KitPanel> {
    table().panels.values().cloned().collect()
}

/// One panel.
pub fn panel(id: &str) -> Option<KitPanel> {
    table().panels.get(id).cloned()
}

/// A panel's label ("Octane Settings"), while its kit is on.
pub fn label(id: &str) -> Option<String> {
    table().panels.get(id).map(|p| p.decl.label.clone())
}

/// The layout tab kind of kit panel `id`: what layouts save and
/// `operandi.panel.show` takes (`Kit Panel octane_bridge.settings`).
pub const KIT_PANEL_KIND: &str = "Kit Panel ";

pub fn panel_kind(id: &str) -> String {
    format!("{KIT_PANEL_KIND}{id}")
}

/// The kit panel id a tab kind names, if it names one.
pub fn panel_of_kind(kind: &str) -> Option<&str> {
    let head = kind.get(..KIT_PANEL_KIND.len())?;
    let id = kind[KIT_PANEL_KIND.len()..].trim();
    (head.eq_ignore_ascii_case(KIT_PANEL_KIND) && !id.is_empty()).then_some(id)
}

/// The values of `panel` worth keeping across a restart, by field key:
/// those that aren't at their default (so a new version's defaults reach
/// the rest), without the fields that say `remember = false`. A choice is
/// kept by its name, which survives a list in another order.
pub fn kept_values(p: &KitPanel) -> Map<String, Value> {
    let mut kept = Map::new();
    for f in p.decl.fields.iter().filter(|f| f.remember) {
        if let Some(name) = p.waiting.get(&f.key) {
            kept.insert(f.key.clone(), json!(name));
            continue;
        }
        let Some(v) = p.values.get(&f.key) else {
            continue;
        };
        if default_value(f).is_ok_and(|d| d == *v) {
            continue;
        }
        kept.insert(f.key.clone(), kept_choice(f, v).unwrap_or(v.clone()));
    }
    kept
}

/// Choice `f`'s value `v` as its name, when only one choice has that name.
fn kept_choice(f: &PanelField, v: &Value) -> Option<Value> {
    if f.kind != "choice" {
        return None;
    }
    let name = f.choices.get(usize::try_from(v.as_u64()?).ok()?)?;
    let same = f.choices.iter().filter(|c| *c == name).count();
    (same == 1).then(|| json!(name))
}

/// Puts back what [`kept_values`] gave for panel `id`. Values that no
/// longer fit their field (a new version of the kit) stay at the default.
pub fn restore(id: &str, kept: &Map<String, Value>) {
    let mut t = table();
    let Some(p) = t.panels.get_mut(id) else {
        return;
    };
    for f in p.decl.fields.iter().filter(|f| f.remember) {
        let Some(v) = kept.get(&f.key) else {
            continue;
        };
        if let (true, Some(name)) = (f.kind == "choice", v.as_str()) {
            match f.choices.iter().position(|c| c == name) {
                Some(i) => {
                    p.values.insert(f.key.clone(), json!(i));
                }
                None => {
                    p.waiting.insert(f.key.clone(), name.to_owned());
                }
            }
        } else if check_value(f, v).is_ok() {
            p.values.insert(f.key.clone(), v.clone());
        }
    }
    t.revision += 1;
}

/// Changes so far (the app redraws when it moves).
pub fn revision() -> u64 {
    table().revision
}

/// `panel` as a full id; a bare panel id is looked up among every kit's
/// panels when exactly one has it.
fn resolve(t: &Table, panel: &str) -> Result<String> {
    if t.panels.contains_key(panel) {
        return Ok(panel.to_owned());
    }
    let mut matches = t
        .panels
        .values()
        .filter(|p| p.decl.id == panel)
        .map(KitPanel::id);
    match (matches.next(), matches.next()) {
        (Some(id), None) => Ok(id),
        (Some(_), Some(_)) => Err(format!(
            "Several kits have a panel {panel}; name it <kit>.{panel}"
        )),
        _ => Err(format!("No kit panel {panel} (is its kit on?)")),
    }
}

/// Read value `key` (or `status`) of `panel`.
pub fn get(panel: &str, key: &str) -> Result<Value> {
    let t = table();
    let id = resolve(&t, panel)?;
    let p = &t.panels[&id];
    if key == PANEL_STATUS {
        return Ok(p.status.clone().map_or(Value::Null, Value::String));
    }
    if key == HIDDEN_KEY {
        return Ok(json!(p.hidden.iter().collect::<Vec<_>>()));
    }
    p.values
        .get(key)
        .cloned()
        .ok_or_else(|| format!("Panel {id} has no value {key}"))
}

/// Set value `key` of `panel` (`status` sets the status line). `value` is
/// JSON, or text read as the field's kind ("0.5", "true", "2").
pub fn set(panel: &str, key: &str, value: &Value) -> Result<()> {
    let mut t = table();
    let id = resolve(&t, panel)?;
    let p = t.panels.get_mut(&id).expect("resolved");
    if key == PANEL_STATUS {
        if p.decl.status.is_none() {
            return Err(format!("Panel {id} has no status line"));
        }
        let text = match value {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        if p.status.as_deref() != Some(text.as_str()) {
            p.status = Some(text);
            t.revision += 1;
        }
        return Ok(());
    }
    if key == HIDDEN_KEY {
        let changed = set_hidden(p, value).map_err(|e| format!("Panel {id}: {e}"))?;
        if changed {
            t.revision += 1;
        }
        return Ok(());
    }
    if let Some(field_key) = key.strip_suffix(CHOICES_SUFFIX) {
        let changed = set_choices(p, field_key, value).map_err(|e| format!("Panel {id}: {e}"))?;
        if changed {
            t.revision += 1;
        }
        return Ok(());
    }
    let field = p
        .decl
        .fields
        .iter()
        .find(|f| f.key == key)
        .ok_or_else(|| format!("Panel {id} has no value {key}"))?;
    let v = coerce(field, value)?;
    // Picked now: the kept choice no longer waits for its name.
    p.waiting.remove(key);
    if p.values.get(key) != Some(&v) {
        p.values.insert(key.into(), v);
        t.revision += 1;
    }
    Ok(())
}

/// `.hidden` names the values a panel doesn't show now (the rest show).
pub const HIDDEN_KEY: &str = ".hidden";

/// Hides the values of `p` named in `value` (a JSON list, JSON text of
/// one, or text with keys between commas or lines) and shows the rest.
/// Whether anything changed.
fn set_hidden(p: &mut KitPanel, value: &Value) -> Result<bool> {
    let keys: Vec<String> = match value {
        Value::Array(list) => list.iter().map(name_of).collect(),
        Value::Null => Vec::new(),
        Value::String(s) => match serde_json::from_str::<Value>(s) {
            Ok(Value::Array(list)) => list.iter().map(name_of).collect(),
            _ => s
                .split([',', '\n'])
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .map(String::from)
                .collect(),
        },
        _ => return Err("the hidden values are a list of keys".into()),
    };
    if let Some(k) = keys
        .iter()
        .find(|k| !p.decl.fields.iter().any(|f| &f.key == *k))
    {
        return Err(format!("no value {k}"));
    }
    let hidden: BTreeSet<String> = keys.into_iter().collect();
    if hidden == p.hidden {
        return Ok(false);
    }
    p.hidden = hidden;
    Ok(true)
}

/// `<key>.choices` sets the names of choice `<key>` while the kit runs (a
/// renderer's passes, a colour config's views).
pub const CHOICES_SUFFIX: &str = ".choices";

/// Gives choice `key` of `p` the names in `value`: a JSON list, JSON text
/// of one, or text with one name a line. The chosen index stays when it
/// still names something, else the first is chosen. Whether anything
/// changed.
fn set_choices(p: &mut KitPanel, key: &str, value: &Value) -> Result<bool> {
    let names: Vec<String> = match value {
        Value::Array(list) => list.iter().map(name_of).collect(),
        Value::String(s) => match serde_json::from_str::<Value>(s) {
            Ok(Value::Array(list)) => list.iter().map(name_of).collect(),
            _ => s
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect(),
        },
        _ => return Err(format!("the choices of {key} are a list of names")),
    };
    if names.is_empty() {
        return Err(format!("choice {key} needs at least one name"));
    }
    let f = p
        .decl
        .fields
        .iter_mut()
        .find(|f| f.key == key)
        .ok_or_else(|| format!("no value {key}"))?;
    if f.kind != "choice" {
        return Err(format!("{key} isn't a choice"));
    }
    if f.choices == names {
        return Ok(false);
    }
    f.choices = names;
    let count = f.choices.len() as u64;
    let v = p.values.entry(key.to_owned()).or_insert(json!(0));
    if v.as_u64().is_none_or(|i| i >= count) {
        *v = json!(0);
    }
    // The choice kept from last time, now that the kit offers it.
    if let Some(i) = p
        .waiting
        .get(key)
        .and_then(|name| f.choices.iter().position(|c| c == name))
    {
        *v = json!(i);
        p.waiting.remove(key);
    }
    Ok(true)
}

fn name_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// `value` as field `f`'s kind: JSON of the right kind passes; text is
/// read the way a command line gives it.
pub fn coerce(f: &PanelField, value: &Value) -> Result<Value> {
    let v = match (f.kind.as_str(), value) {
        (_, Value::String(s)) if !is_text_kind(&f.kind) => {
            let s = s.trim();
            match f.kind.as_str() {
                "check" => match s.to_ascii_lowercase().as_str() {
                    "true" | "1" | "on" | "yes" => json!(true),
                    "false" | "0" | "off" | "no" => json!(false),
                    _ => return Err(format!("{} must be true or false", f.key)),
                },
                "count" | "choice" => match s.parse::<u64>() {
                    Ok(n) => json!(n),
                    // A choice may be named instead of numbered.
                    Err(_) => match f.choices.iter().position(|c| c.eq_ignore_ascii_case(s)) {
                        Some(i) if f.kind == "choice" => json!(i),
                        _ => return Err(format!("{} must be a whole number", f.key)),
                    },
                },
                _ => match s.parse::<f64>() {
                    Ok(x) => json!(x),
                    Err(_) => return Err(format!("{} must be a number", f.key)),
                },
            }
        }
        (kind, other) if is_text_kind(kind) && !other.is_string() => match other {
            Value::Null => json!(""),
            o => json!(o.to_string()),
        },
        ("distance" | "angle" | "percent" | "number", Value::Number(n)) => {
            json!(n.as_f64().unwrap_or(f64::NAN))
        }
        _ => value.clone(),
    };
    check_value(f, &v)?;
    Ok(v)
}

/// Field `f`'s default as JSON: the manifest's, else the kind's own
/// (0, the lowest count, the first choice, false, empty text).
pub fn default_value(f: &PanelField) -> Result<Value> {
    let given = f.default.as_ref().map(|v| match v {
        toml::Value::String(s) => json!(s),
        toml::Value::Integer(i) => json!(i),
        toml::Value::Float(x) => json!(x),
        toml::Value::Boolean(b) => json!(b),
        _ => Value::Null,
    });
    let v = match f.kind.as_str() {
        "count" => given.unwrap_or(json!(f.min.unwrap_or(0))),
        "choice" => given.unwrap_or(json!(0)),
        "check" => given.unwrap_or(json!(false)),
        "text" | "file" => given.unwrap_or(json!("")),
        _ => match given {
            Some(Value::Number(n)) => json!(n.as_f64().unwrap_or(f64::NAN)),
            Some(other) => other,
            None => json!(0.0),
        },
    };
    check_value(f, &v).map(|()| v)
}

/// Whether `v` fits field `f` (its kind, range and choices).
pub fn check_value(f: &PanelField, v: &Value) -> Result<()> {
    let ok = match f.kind.as_str() {
        "count" => v.as_u64().is_some_and(|n| {
            n >= u64::from(f.min.unwrap_or(0)) && n <= u64::from(f.max.unwrap_or(1000))
        }),
        "choice" => v.as_u64().is_some_and(|n| (n as usize) < f.choices.len()),
        "check" => v.is_boolean(),
        "text" | "file" => v.is_string(),
        _ => v.as_f64().is_some_and(f64::is_finite),
    };
    if ok {
        Ok(())
    } else {
        Err(match f.kind.as_str() {
            "count" => format!(
                "{} must be a whole number {} to {}",
                f.key,
                f.min.unwrap_or(0),
                f.max.unwrap_or(1000)
            ),
            "choice" => format!("{} must be one of {}", f.key, f.choices.join(", ")),
            "check" => format!("{} must be true or false", f.key),
            "text" => format!("{} must be a text", f.key),
            _ => format!("{} must be a number", f.key),
        })
    }
}

/// The registry handler of `operandi.kit.panelGet`: a query changes
/// nothing.
pub fn run(
    _: &mut crate::Editor,
    _: &str,
    _: &Map<String, Value>,
) -> std::result::Result<Option<crate::Command>, String> {
    Ok(None)
}

/// The answer to `operandi.kit.panelGet panel:<id> [key:<key>]`: one
/// value as JSON, or with no key every value and the status.
pub fn answer(
    _: &crate::Editor,
    name: &str,
    a: &Map<String, Value>,
) -> Option<std::result::Result<String, String>> {
    if name != "operandi.kit.panelGet" {
        return None;
    }
    let text = |k: &str| a.get(k).and_then(Value::as_str).map(str::trim);
    let Some(panel) = text("panel").filter(|s| !s.is_empty()) else {
        return Some(Err("operandi.kit.panelGet needs panel:<kit>.<panel>".into()));
    };
    Some(match text("key").filter(|s| !s.is_empty()) {
        Some(key) => get(panel, key).map(|v| v.to_string()),
        None => {
            let t = table();
            resolve(&t, panel).map(|id| {
                let p = &t.panels[&id];
                let mut all: Map<String, Value> = p
                    .values
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                if let Some(s) = &p.status {
                    all.insert(PANEL_STATUS.into(), json!(s));
                }
                Value::Object(all).to_string()
            })
        }
    })
}

/// A kit's `[[view]]` while the kit is on: the view-area kinds the content
/// arrow offers, keyed `<kit id>.<view id>`.
#[derive(Clone, Debug, PartialEq)]
pub struct KitView {
    pub kit: String,
    pub kit_name: String,
    pub decl: crate::kit_manifest::ViewDecl,
}

impl KitView {
    pub fn id(&self) -> String {
        panel_id(&self.kit, &self.decl.id)
    }
}

static VIEWS: Mutex<BTreeMap<String, KitView>> = Mutex::new(BTreeMap::new());

fn views_table() -> std::sync::MutexGuard<'static, BTreeMap<String, KitView>> {
    VIEWS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Kit `kit` is on: its views can be shown.
pub fn set_kit_views(kit: &str, kit_name: &str, decls: &[crate::kit_manifest::ViewDecl]) {
    let mut t = views_table();
    t.retain(|_, v| v.kit != kit);
    for decl in decls {
        let v = KitView {
            kit: kit.into(),
            kit_name: kit_name.into(),
            decl: decl.clone(),
        };
        t.insert(v.id(), v);
    }
}

/// Kit `kit` went off: slots showing its views say so until it is back.
pub fn forget_kit_views(kit: &str) {
    views_table().retain(|_, v| v.kit != kit);
}

/// Every kit view shown now, by id.
pub fn kit_views() -> Vec<KitView> {
    views_table().values().cloned().collect()
}

pub fn kit_view(id: &str) -> Option<KitView> {
    views_table().get(id).cloned()
}

/// The layout slot kind of kit view `id`: what layouts save and the
/// content arrow sets (`Kit View octane_bridge.render`).
pub const KIT_VIEW_KIND: &str = "Kit View ";

pub fn view_kind(id: &str) -> String {
    format!("{KIT_VIEW_KIND}{id}")
}

/// The kit view id a slot kind names, if it names one.
pub fn view_of_kind(kind: &str) -> Option<&str> {
    kind.strip_prefix(KIT_VIEW_KIND).map(str::trim)
}
