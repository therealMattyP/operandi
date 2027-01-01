//! Item kinds from kits (`[[item]]`, docs/KITS.md "Item kinds"; KIT-1,
//! renderer kits slice C).
//!
//! A kit declares an item kind and its values (`[[item.field]]`, the same
//! field kinds as `[[meshop.field]]`). A turned-on kit's kinds go in one
//! table here; `item.create <kit>.<name>` then adds an item of the kind
//! (a [`KitItem`] on an ordinary item: it has a transform, a parent, tags
//! and channels like any item, and no mesh), Properties shows a form for
//! its values, `item.channel` sets them as one undo step each, and
//! `operandi.scene.snapshot` lists it under `kit_items`, so the kit's
//! renderer or bridge can use it. The item draws as its box.
//!
//! A scene with the item opens without the kit too (kit_item.rs): it
//! keeps its values, shows as needing its kit and saves back unchanged.
//!
//! An API 4 kit's `[[item]]`s join the table while its worker is enabled
//! ([`set_worker_item_kinds`]). Such a kind may name a `draw` callback:
//! the app then asks the worker for the item's drawing and shows it in
//! place of the box (app `kits/kit_item_draw.rs`).
use crate::kit_folder::{FoundKit, KitState};
use crate::kit_item::KitItem;
use crate::kit_manifest::{ItemKindDecl, MeshOpField};
use crate::scene::{Scene, Transform};
use crate::{Command, Result};
use glam::DVec3;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::RwLock;

/// A kit's item kind in the table.
#[derive(Clone, Debug, PartialEq)]
pub struct KitItemKind {
    /// `<kit id>.<name>`: what items save as their kind.
    pub id: String,
    pub kit: String,
    pub kit_name: String,
    pub label: String,
    /// Its data version, saved on new items for the kit's upgrades.
    pub version: u32,
    /// The box a new item fills, centred on its origin.
    pub size: [f64; 3],
    /// Its values, in Properties order.
    pub fields: Vec<MeshOpField>,
    /// The worker callback that draws it (API 4), if it draws itself.
    pub draw: Option<String>,
    /// Its drawing follows the scene time.
    pub draw_time: bool,
    /// The other items its drawing is made from.
    pub draw_inputs: Vec<crate::kits::kit_manifest::DrawInput>,
}

impl KitItemKind {
    pub fn new(kit: &str, kit_name: &str, decl: &ItemKindDecl) -> Self {
        Self {
            id: format!("{kit}.{}", decl.name),
            kit: kit.into(),
            kit_name: kit_name.into(),
            label: decl.label.clone(),
            version: decl.version,
            size: decl.size,
            fields: decl.fields.clone(),
            draw: decl.draw.clone(),
            draw_time: decl.draw_time,
            draw_inputs: decl.draw_inputs.clone(),
        }
    }

    /// Every value at its default (checked when the kit was loaded).
    pub fn defaults(&self) -> Value {
        let mut out = Map::new();
        for f in &self.fields {
            if let Ok(v) = crate::kit_fields::default_value(f) {
                out.insert(f.key.clone(), v);
            }
        }
        Value::Object(out)
    }

    pub fn field(&self, key: &str) -> Option<&MeshOpField> {
        self.fields.iter().find(|f| f.key == key)
    }
}

static KINDS: RwLock<Vec<KitItemKind>> = RwLock::new(Vec::new());
/// API 4 kits' kinds, per kit id, while their workers are enabled.
static WORKER_KINDS: RwLock<BTreeMap<String, Vec<KitItemKind>>> = RwLock::new(BTreeMap::new());

/// Replace the table of kit item kinds (the app, when kits load).
pub fn set_kit_item_kinds(kinds: Vec<KitItemKind>) {
    *KINDS.write().unwrap_or_else(|e| e.into_inner()) = kinds;
}

/// Replace API 4 kit `kit`'s item kinds (the app, when its worker is
/// enabled; none when it is turned off or removed).
pub fn set_worker_item_kinds(kit: &str, kinds: Vec<KitItemKind>) {
    let mut table = WORKER_KINDS.write().unwrap_or_else(|e| e.into_inner());
    if kinds.is_empty() {
        table.remove(kit);
    } else {
        table.insert(kit.into(), kinds);
    }
}

/// Every kit item kind now in the table.
pub fn kit_item_kinds() -> Vec<KitItemKind> {
    let mut kinds = KINDS.read().unwrap_or_else(|e| e.into_inner()).clone();
    kinds.extend(
        WORKER_KINDS
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .flatten()
            .cloned(),
    );
    kinds
}

/// The kind with full id `id`, if a turned-on kit has it.
pub fn kind(id: &str) -> Option<KitItemKind> {
    let found = KINDS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|k| k.id == id)
        .cloned();
    found.or_else(|| {
        WORKER_KINDS
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .flatten()
            .find(|k| k.id == id)
            .cloned()
    })
}

/// The item kinds of every kit in `kits` that `state` has on. Doesn't
/// touch the table: pass the result to [`set_kit_item_kinds`]. A broken
/// manifest is reported by the importers' load.
pub fn load(kits: &[FoundKit], state: &KitState) -> Vec<KitItemKind> {
    kits.iter()
        .filter(|k| state.is_on(k))
        .filter_map(|k| Some((k.id(), k.manifest.as_ref().ok()?)))
        .flat_map(|(id, m)| {
            m.items
                .iter()
                .map(|d| KitItemKind::new(&id, &m.kit.name, d))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The value `text` typed for field `f`, as the field's JSON: numbers,
/// whole numbers, a choice by index or name, true/false (or 1/0, on/off),
/// item ids, a list of ids as `1,2,3`, or the text itself.
pub fn parse_value(f: &MeshOpField, text: &str) -> Result<Value> {
    let t = text.trim();
    let bad = || format!("{} takes {}, not \"{t}\"", f.key, f.kind);
    let v = match f.kind.as_str() {
        "distance" | "angle" | "percent" | "number" => {
            json!(t.parse::<f64>().map_err(|_| bad())?)
        }
        "count" | "item" => json!(t.parse::<u64>().map_err(|_| bad())?),
        "choice" => match t.parse::<u64>() {
            Ok(n) => json!(n),
            Err(_) => json!(
                f.choices
                    .iter()
                    .position(|c| c.eq_ignore_ascii_case(t))
                    .ok_or_else(|| format!(
                        "{} is one of {}, not \"{t}\"",
                        f.key,
                        f.choices.join(", ")
                    ))?
            ),
        },
        "check" => match t.to_ascii_lowercase().as_str() {
            "true" | "1" | "on" | "yes" => json!(true),
            "false" | "0" | "off" | "no" => json!(false),
            _ => return Err(bad()),
        },
        "text" => json!(text),
        "color" => {
            let parts: std::result::Result<Vec<f64>, _> = t
                .trim_matches(|c| c == '[' || c == ']')
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|s| !s.is_empty())
                .map(str::parse::<f64>)
                .collect();
            json!(parts.map_err(|_| bad())?)
        }
        _ => {
            let ids: std::result::Result<Vec<u64>, _> = t
                .trim_matches(|c| c == '[' || c == ']')
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::parse::<u64>)
                .collect();
            json!(ids.map_err(|_| bad())?)
        }
    };
    crate::kit_fields::check_value(f, &v)?;
    Ok(v)
}

impl KitItem {
    /// Whether a turned-on kit has this item's kind. Here rather than in
    /// kit_item.rs so the scene doesn't reach up into the kits.
    pub fn installed(&self) -> bool {
        kind(&self.kind).is_some()
    }
}

/// `item.channel <key> <value>` on a kit item whose kind is loaded: the
/// command that sets the value; `None` when `target` isn't such an item
/// or `key` isn't one of its fields.
pub fn value_command(
    scene: &Scene,
    target: crate::channels::Target,
    key: &str,
    text: &str,
) -> Option<Result<Command>> {
    let crate::channels::Target::Item(id) = target else {
        return None;
    };
    let item = scene.item(id)?.kit.as_deref()?;
    let field = kind(&item.kind)?.field(key)?.clone();
    Some(
        parse_value(&field, text).map(|value| Command::SetKitItemValue {
            item: id,
            key: key.into(),
            value,
        }),
    )
}

impl Scene {
    /// `item.channel <key> <value>` on a kit item or kit material whose kind
    /// is loaded
    /// (anim/channels.rs asks through this method, so it doesn't reach
    /// up into the kits): the command that sets the value, or `None`.
    pub fn kit_value_command(
        &self,
        target: crate::channels::Target,
        key: &str,
        text: &str,
    ) -> Option<Result<Command>> {
        value_command(self, target, key, text)
            .or_else(|| super::kit_materials::value_command(self, target, key, text))
    }

    /// A kit material layer's value `key` as text, its kind's default when
    /// the layer was saved before the kind had it; `None` when `target`
    /// isn't such a layer or has no such value.
    pub fn kit_layer_value_text(
        &self,
        target: crate::channels::Target,
        key: &str,
    ) -> Option<String> {
        super::kit_materials::value_text(self, target, key)
    }

    /// [`snapshot`] as a method, so the scene snapshot (command_registry)
    /// doesn't name the kits area.
    pub fn kit_items_snapshot(&self, rows: impl Fn(glam::DMat4) -> Value) -> Value {
        snapshot(self, rows)
    }

    /// A new item of kit kind `kind` at the origin, its values at their
    /// defaults, named after the kind's label. Returns its id.
    pub fn add_kit_item(&mut self, kind: &KitItemKind) -> Result<u64> {
        if self.next_id >= u64::MAX - 1 || self.items.len() >= crate::MAX_SCENE_ITEMS {
            return Err("Scene item/identity budget exhausted".into());
        }
        let half = DVec3::from_array(kind.size) / 2.0;
        let kit = KitItem {
            kit: kind.kit.clone(),
            kind: kind.id.clone(),
            version: kind.version,
            values: kind.defaults(),
            bounds: Some([-half, half]),
        };
        kit.validate()?;
        let name = self.free_name(&kind.label);
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(crate::Item::from(crate::ItemData {
            id,
            name,
            visible: true,
            transform: Transform::default(),
            mesh: crate::Mesh::default().into(),
            kit: Some(Box::new(kit)),
            ..Default::default()
        }));
        Ok(id)
    }

    /// Set value `key` of kit item `item` (checked against its kind).
    pub fn set_kit_item_value(&mut self, item: u64, key: &str, value: Value) -> Result<()> {
        self.refuse_locked(&[item])?;
        let data = self
            .item_mut(item)
            .and_then(|i| i.kit.as_deref_mut())
            .ok_or("Select a kit item")?;
        let kind = kind(&data.kind).ok_or_else(|| data.needs_text())?;
        let field = kind
            .field(key)
            .ok_or_else(|| format!("{} has no value {key}", kind.label))?;
        crate::kit_fields::check_value(field, &value)?;
        let Value::Object(values) = &mut data.values else {
            data.values = json!({ key: value });
            return Ok(());
        };
        if values.get(key) == Some(&value) {
            return Err(format!("{key} is {value} already"));
        }
        values.insert(key.into(), value);
        Ok(())
    }
}

/// `item`'s values, with defaults filled in for values a newer kind
/// added: what the snapshot lists and an item drawing callback receives.
pub fn values_with_defaults(item: &KitItem) -> Value {
    let mut values = kind(&item.kind).map_or(Value::Null, |d| d.defaults());
    match (&mut values, &item.values) {
        (Value::Object(all), Value::Object(own)) => {
            all.extend(own.iter().map(|(a, b)| (a.clone(), b.clone())));
        }
        _ => values = item.values.clone(),
    }
    values
}

/// The kit items `operandi.scene.snapshot` lists: id, name, kit, kind,
/// version, values (defaults filled in for values a newer kind added),
/// world rows and whether it is shown.
pub fn snapshot(scene: &Scene, rows: impl Fn(glam::DMat4) -> Value) -> Value {
    let mut out = Vec::new();
    for item in &scene.items {
        let Some(k) = item.kit.as_deref() else {
            continue;
        };
        let values = values_with_defaults(k);
        out.push(json!({
            "id": item.id,
            "name": item.name,
            "kit": k.kit,
            "kind": k.kind,
            "version": k.version,
            "values": values,
            "world": scene.world_matrix(item.id).ok().map(&rows),
            "visible": scene.shows(item),
        }));
    }
    Value::Array(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(key: &str, kind: &str) -> MeshOpField {
        MeshOpField {
            key: key.into(),
            label: key.into(),
            kind: kind.into(),
            default: None,
            min: None,
            max: None,
            choices: vec!["Sun".into(), "Sky".into()],
            hint: None,
            port: None,
            after: None,
        }
    }

    #[test]
    fn typed_values_parse_by_kind() {
        assert_eq!(
            parse_value(&field("p", "number"), " 2.5").unwrap(),
            json!(2.5)
        );
        assert_eq!(parse_value(&field("c", "choice"), "sky").unwrap(), json!(1));
        assert_eq!(parse_value(&field("c", "choice"), "0").unwrap(), json!(0));
        assert!(parse_value(&field("c", "choice"), "Moon").is_err());
        assert_eq!(
            parse_value(&field("b", "check"), "on").unwrap(),
            json!(true)
        );
        assert_eq!(
            parse_value(&field("t", "text"), "a b").unwrap(),
            json!("a b")
        );
        assert_eq!(
            parse_value(&field("l", "items"), "3, 4").unwrap(),
            json!([3, 4])
        );
        assert!(parse_value(&field("n", "count"), "-1").is_err());
    }
}
