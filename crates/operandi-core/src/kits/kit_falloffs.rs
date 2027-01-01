//! Falloffs from kits: the table [`Falloff::Kit`](crate::Falloff) points
//! into, and one falloff's values.
//!
//! A [`KitFalloff`] is a kind (a small number, like a `KitTool`) and its
//! values inline, so falloff stacks stay `Copy`. A kind stands for one
//! declaration for as long as Operandi runs. A scene or an undo step can
//! hold one whose kit is off or was changed since: [`KitFalloff::resolved`]
//! carries its values over, by key, to the kit that is on. A file's values
//! are kept as they are written until somebody edits them, so a scene goes
//! through an Operandi without the kit unharmed.
//!
//! What a falloff weighs is `kit_falloff_weights.rs`; its handles are
//! `kit_falloff_handles.rs`.
use super::kit_falloff_decl::{FalloffDecl, FalloffSpace, MAX_FALLOFF_FIELDS};
use super::kit_falloff_weights::{Binding, WeightsRunner};
use super::kit_manifest::{KitInfo, MeshOpField};
use super::kit_tool_decl::words;
use crate::Result;
use crate::kit_fields::{check_value, default_value};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, RwLock};

/// Every kit falloff's name starts with this (`falloff.kit.loom.box`), as
/// Operandi's own do with `falloff.`.
pub const NAMESPACE: &str = "falloff.kit.";

/// A kind of falloff from a kit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KitFalloffKind(u32);

/// What a [`KitFalloffKind`] stands for.
#[derive(Debug)]
pub struct Info {
    /// `falloff.kit.<kit id>.<falloff id>`.
    pub name: String,
    /// The kit's name; its id for a kind only a file named so far.
    pub kit_name: String,
    pub decl: FalloffDecl,
    /// "Box Falloff", its section in Tool Properties (FO-10).
    pub title: String,
    /// Every value at its default, as a [`KitFalloff`] keeps them.
    defaults: [f64; MAX_FALLOFF_FIELDS],
}

/// Every declaration seen since launch. They are never freed, as with kit
/// tools: there are as many as kits were changed.
static KNOWN: RwLock<Vec<&'static Info>> = RwLock::new(Vec::new());

type OnNow = Vec<(KitFalloffKind, Arc<Binding>)>;

/// The falloffs of the kits that are on, in the order kits came on.
static ON: LazyLock<RwLock<OnNow>> = LazyLock::new(Default::default);

fn intern(name: String, kit_name: &str, decl: FalloffDecl) -> KitFalloffKind {
    let mut known = KNOWN.write().unwrap_or_else(|e| e.into_inner());
    let same = known
        .iter()
        .position(|i| i.name == name && i.kit_name == kit_name && i.decl == decl);
    let index = same.unwrap_or(known.len());
    if same.is_none() {
        let mut defaults = [0.; MAX_FALLOFF_FIELDS];
        for (number, field) in defaults.iter_mut().zip(&decl.fields) {
            // Checked when the manifest was read.
            *number = default_value(field).map_or(0., |v| number_of(&v));
        }
        known.push(Box::leak(Box::new(Info {
            name,
            kit_name: kit_name.to_owned(),
            title: format!("{} Falloff", decl.label),
            decl,
            defaults,
        })));
    }
    KitFalloffKind(u32::try_from(index).expect("fewer than u32::MAX kit falloffs"))
}

/// A value as the number that is kept; [`json_of`] gives it back.
fn number_of(value: &Value) -> f64 {
    match value {
        Value::Bool(on) => f64::from(u8::from(*on)),
        value => value.as_f64().unwrap_or(0.),
    }
}

fn json_of(field: &MeshOpField, number: f64) -> Value {
    match field.kind.as_str() {
        "check" => json!(number != 0.),
        "count" | "choice" => json!(number as u64),
        _ => json!(number),
    }
}

/// The falloffs of the kits that are on.
pub fn on() -> Vec<KitFalloffKind> {
    let on = ON.read().unwrap_or_else(|e| e.into_inner());
    on.iter().map(|(kind, _)| *kind).collect()
}

/// The command name of a kit's falloff.
pub fn name(kit_id: &str, falloff_id: &str) -> String {
    format!("{NAMESPACE}{kit_id}.{falloff_id}")
}

/// Whether `name` can only be a kit's falloff.
pub fn is_name(name: &str) -> bool {
    let start = name.trim().get(..NAMESPACE.len());
    start.is_some_and(|s| s.eq_ignore_ascii_case(NAMESPACE))
}

/// The falloff `name` (`falloff.kit.loom.box`) of a kit that is on.
pub fn named(name: &str) -> Option<KitFalloffKind> {
    on().into_iter()
        .find(|kind| kind.info().name.eq_ignore_ascii_case(name.trim()))
}

/// The falloff `name` of any kit seen since launch, on or not: a stack can
/// hold one whose kit was turned off.
pub fn seen(name: &str) -> Option<KitFalloffKind> {
    let known = KNOWN.read().unwrap_or_else(|e| e.into_inner());
    let index = known
        .iter()
        .rposition(|info| info.name.eq_ignore_ascii_case(name.trim()))?;
    u32::try_from(index).ok().map(KitFalloffKind)
}

pub(super) fn bindings() -> Vec<Arc<Binding>> {
    let on = ON.read().unwrap_or_else(|e| e.into_inner());
    let mut all: Vec<Arc<Binding>> = Vec::new();
    for (_, binding) in on.iter() {
        if !all.iter().any(|known| Arc::ptr_eq(known, binding)) {
            all.push(binding.clone());
        }
    }
    all
}

impl KitFalloffKind {
    pub fn info(self) -> &'static Info {
        KNOWN.read().unwrap_or_else(|e| e.into_inner())[self.0 as usize]
    }

    /// The falloff with every value at its default.
    pub fn falloff(self) -> KitFalloff {
        let info = self.info();
        KitFalloff {
            kind: self,
            space: info.decl.space,
            numbers: info.defaults,
        }
    }

    pub(super) fn binding(self) -> Option<Arc<Binding>> {
        let on = ON.read().unwrap_or_else(|e| e.into_inner());
        let (_, binding) = on.iter().find(|(kind, _)| *kind == self)?;
        Some(binding.clone())
    }
}

/// One falloff from a kit, with its values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KitFalloff {
    kind: KitFalloffKind,
    space: FalloffSpace,
    /// In the order of the declaration's fields.
    numbers: [f64; MAX_FALLOFF_FIELDS],
}

impl KitFalloff {
    pub fn info(&self) -> &'static Info {
        self.kind.info()
    }

    pub fn kind(&self) -> KitFalloffKind {
        self.kind
    }

    pub fn label(&self) -> &'static str {
        &self.info().decl.label
    }

    /// Whether the kit that has it is on.
    pub fn available(&self) -> bool {
        self.resolved().kind.binding().is_some()
    }

    /// The same falloff of the same kit, whatever its values.
    pub fn same_kind(&self, other: &Self) -> bool {
        self.kind == other.kind || self.info().name == other.info().name
    }

    pub fn space(&self) -> FalloffSpace {
        self.space
    }

    /// Whether its weights depend on where points are.
    pub fn reads_places(&self) -> bool {
        self.space != FalloffSpace::None
    }

    /// Use World Transforms (FO-35); nothing for a falloff without places.
    pub fn set_world(&mut self, world: bool) {
        if self.space != FalloffSpace::None {
            self.space = if world {
                FalloffSpace::World
            } else {
                FalloffSpace::Item
            };
        }
    }

    /// This falloff as the kit that is on declares it. Values it has no
    /// longer are dropped, and one that no longer fits is at its default.
    pub fn resolved(self) -> Self {
        let on = ON.read().unwrap_or_else(|e| e.into_inner());
        if on.iter().any(|(kind, _)| *kind == self.kind) {
            return self;
        }
        let name = &self.info().name;
        let Some((kind, _)) = on.iter().find(|(kind, _)| kind.info().name == *name) else {
            return self;
        };
        let mut now = kind.falloff();
        for (key, value) in self.values() {
            // Refused where it doesn't fit.
            let _ = now.set(&key, &value);
        }
        if let FalloffSpace::World | FalloffSpace::Item = self.space {
            now.set_world(self.space == FalloffSpace::World);
        }
        now
    }

    /// The number behind value `key`; a check is 0 or 1.
    pub fn number(&self, key: &str) -> Option<f64> {
        Some(self.numbers[self.info().decl.index_of(key)?])
    }

    pub fn get(&self, key: &str) -> Option<Value> {
        let decl = &self.info().decl;
        let index = decl.index_of(key)?;
        Some(json_of(&decl.fields[index], self.numbers[index]))
    }

    pub fn set(&mut self, key: &str, value: &Value) -> Result<()> {
        let decl = &self.info().decl;
        let index = decl.index_of(key).ok_or_else(|| {
            let keys: Vec<_> = decl.fields.iter().map(|f| f.key.as_str()).collect();
            format!(
                "{} has no value {key}; it has {}",
                decl.label,
                keys.join(", ")
            )
        })?;
        check_value(&decl.fields[index], value)?;
        self.numbers[index] = number_of(value);
        Ok(())
    }

    /// Every value, as the kit gets them.
    pub fn values(&self) -> Map<String, Value> {
        let fields = self.info().decl.fields.iter().zip(self.numbers);
        fields
            .map(|(field, number)| (field.key.clone(), json_of(field, number)))
            .collect()
    }

    pub fn validate(&self) -> Result<()> {
        let decl = &self.info().decl;
        for (field, number) in decl.fields.iter().zip(self.numbers) {
            if !number.is_finite() {
                return Err(format!("{}: {} must be a number", decl.label, field.label));
            }
            check_value(field, &json_of(field, number))?;
        }
        Ok(())
    }
}

/// A falloff as files, presets and scripts have it.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    kind: String,
    #[serde(default)]
    space: SavedSpace,
    #[serde(default)]
    values: BTreeMap<String, Value>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SavedSpace {
    #[default]
    Item,
    World,
    None,
}

impl Serialize for KitFalloff {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        Saved {
            kind: self.info().name.clone(),
            space: match self.space {
                FalloffSpace::Item => SavedSpace::Item,
                FalloffSpace::World => SavedSpace::World,
                FalloffSpace::None => SavedSpace::None,
            },
            values: self.values().into_iter().collect(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for KitFalloff {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let saved = Saved::deserialize(deserializer)?;
        read(saved).map_err(serde::de::Error::custom)
    }
}

/// The falloff with exactly the values that were saved, whether its kit is
/// on or not.
fn read(saved: Saved) -> Result<KitFalloff> {
    let Saved {
        kind,
        space,
        values,
    } = saved;
    let (kit, id) = kind
        .strip_prefix(NAMESPACE)
        .and_then(|rest| rest.rsplit_once('.'))
        .filter(|(kit, id)| !kit.is_empty() && !id.is_empty())
        .ok_or_else(|| format!("\"{kind}\" isn't a kit's falloff"))?;
    if values.len() > MAX_FALLOFF_FIELDS {
        return Err(format!("{kind} has more than {MAX_FALLOFF_FIELDS} values"));
    }
    let decl = FalloffDecl {
        id: id.to_owned(),
        label: words(id),
        hint: None,
        weights: String::new(),
        space: match space {
            SavedSpace::Item => FalloffSpace::Item,
            SavedSpace::World => FalloffSpace::World,
            SavedSpace::None => FalloffSpace::None,
        },
        signed: false,
        fields: values
            .iter()
            .map(|(key, value)| saved_field(key, value))
            .collect::<Result<_>>()?,
        handles: Vec::new(),
    };
    let mut falloff = intern(kind.clone(), kit, decl).falloff();
    for (key, value) in &values {
        falloff.set(key, value)?;
    }
    Ok(falloff)
}

/// A field that a saved value fits, and is written back from the same.
fn saved_field(key: &str, value: &Value) -> Result<MeshOpField> {
    let kind = match value {
        Value::Bool(_) => "check",
        Value::Number(n) if n.as_u64().is_some_and(|n| n <= u64::from(u32::MAX)) => "count",
        Value::Number(_) => "number",
        _ => return Err(format!("{key} must be a number or true or false")),
    };
    Ok(MeshOpField {
        key: key.to_owned(),
        label: words(key),
        kind: kind.into(),
        default: None,
        min: None,
        max: Some(u32::MAX),
        choices: Vec::new(),
        hint: None,
        port: None,
        after: None,
    })
}

/// The registered falloffs of one kit; they go when this is dropped.
pub struct KitFalloffs {
    binding: Arc<Binding>,
}

impl KitFalloffs {
    /// Puts the kit's falloffs in the table.
    pub fn register(kit: &KitInfo, falloffs: &[FalloffDecl], runner: Box<WeightsRunner>) -> Self {
        let binding = Arc::new(Binding::new(runner));
        let of_kit = name(&kit.id, "");
        let kinds: Vec<KitFalloffKind> = falloffs
            .iter()
            .map(|decl| intern(name(&kit.id, &decl.id), &kit.name, decl.clone()))
            .collect();
        let mut on = ON.write().unwrap_or_else(|e| e.into_inner());
        // A kit that restarts brings its falloffs again before the old ones
        // go.
        on.retain(|(kind, _)| !kind.info().name.starts_with(&of_kit));
        on.extend(kinds.into_iter().map(|kind| (kind, binding.clone())));
        Self { binding }
    }
}

impl Drop for KitFalloffs {
    fn drop(&mut self) {
        self.binding.turn_off();
        let mut on = ON.write().unwrap_or_else(|e| e.into_inner());
        on.retain(|(_, binding)| !Arc::ptr_eq(binding, &self.binding));
    }
}
