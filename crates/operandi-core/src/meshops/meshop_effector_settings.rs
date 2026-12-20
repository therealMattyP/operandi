//! Where a deformer's settings live (EFX-01..04, all-effectors spec
//! 2026-12-16): one rule for every effector kind. The effector item holds
//! every setting that shapes the deformation (Bend's Axis, Angle, Length
//! ...) and its own Enable, beside its transform; the step (the
//! operator) holds only which points it moves (its Influence), its own
//! Enable (the step's eye) and the link to its effector.
//!
//! The settings are the deformer type's own values, by the same saved
//! names ([`crate::meshop_types::OpDef::effector_settings`] lists them),
//! kept on the item in [`Effector::settings`]. The step reads them with
//! its effector's place ([`reads`]), so editing the effector re-runs
//! every mesh it drives (DVM-08: one effector, many meshes).
//!
//! Values written to the step by their old names (a file saved before
//! this, a script, `meshop.set`) wait on the step in its
//! `effectorSettings` value and move onto its effector item when the
//! scene opens and after each step edit ([`flush`]). A mesh's old op
//! channels for them (`op<id>.angle`) still read and write the
//! effector's, so keys and links made before this keep working
//! (meshop_channels.rs); new ones go on the effector item
//! (`effector.angle`, [`channel_names`]).
//!
//! Provisional:
//! - EFX-L1: Lattice keeps its rows on its step for now (EFX-Q1 is open,
//!   and its control locators are remade from the step's Divisions).
//! - EFX-L2: Strength is Operandi's own (no row in EFX-03): it moves to
//!   the effector and shows there only while it isn't 100%, so an older
//!   scene's weaker step still says why.
//! - EFX-L3: two steps that linked one effector with different settings
//!   (possible only on 2026-12-16 builds) open with the later step's.
use crate::meshop_types::{Field, FieldKind, OpDef};
use crate::meshops::meshop_effector::Effector;
use crate::{Result, Scene};
use serde_json::{Map, Value};

/// The step value that holds settings waiting to move onto its effector.
pub const PENDING_KEY: &str = "effectorSettings";
/// The name an effector's own Enable is edited and keyed by.
pub const ENABLE_KEY: &str = "enable";
/// The prefix of an effector item's setting channels: `effector.angle`.
pub const CHANNEL_PREFIX: &str = "effector.";
/// The deformer value only shown while it isn't at its default (EFX-L2).
pub const STRENGTH_KEY: &str = "strength";

/// Whether type `type_id` keeps its rows on its step (EFX-L1).
pub fn stays_on_step(type_id: &str) -> bool {
    type_id == crate::meshop_lattice::LATTICE_ID
}

/// A deformer's own fields split in two: what its step keeps (hidden
/// values files use) and the settings its effector item holds.
pub fn split_fields(type_id: &str, fields: &[Field]) -> (Vec<Field>, Vec<Field>) {
    if stays_on_step(type_id) {
        return (fields.to_vec(), Vec::new());
    }
    fields
        .iter()
        .cloned()
        .partition(|f| f.kind == FieldKind::Hidden)
}

/// A value as a number for the step's reads: a switch is 1 or 0; text or
/// nothing is NaN (read back as the default).
fn number(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

/// The numbers a step reads for its effector's settings: Enable, how many
/// settings, then each of `fields` in order (one it hasn't set at its
/// default from `defaults`, so equal settings always read equal: NaN
/// never would).
pub fn reads(effector: Option<&Effector>, fields: &[Field], defaults: &Value) -> Vec<f64> {
    let enabled = effector.is_none_or(|e| e.enabled);
    let mut out = vec![f64::from(u8::from(enabled)), fields.len() as f64];
    out.extend(fields.iter().map(|f| {
        number(
            effector
                .and_then(|e| e.settings.get(&*f.key))
                .or_else(|| defaults.get(&*f.key)),
        )
    }));
    out
}

/// How many numbers [`reads`] made, from its start.
pub fn reads_len(r: &[f64]) -> usize {
    match r.get(1) {
        Some(&n) if n.is_finite() && n >= 0. => (2 + n as usize).min(r.len()),
        _ => r.len().min(2),
    }
}

/// The effector's Enable and settings from [`reads`] `r`, shaped as
/// `defaults` are (a switch stays a switch, a whole number whole); a
/// setting it doesn't have is left out, so it reads as its default.
pub fn from_reads(r: &[f64], fields: &[Field], defaults: &Value) -> (bool, Map<String, Value>) {
    let enabled = r.first().is_none_or(|&v| v >= 0.5);
    let mut out = Map::new();
    for (f, &v) in fields.iter().zip(r.get(2..).unwrap_or(&[])) {
        if !v.is_finite() {
            continue;
        }
        let shaped = match defaults.get(&*f.key) {
            Some(Value::Bool(_)) => Value::Bool(v >= 0.5),
            Some(Value::Number(n)) if n.is_u64() => Value::from(v.round().max(0.) as u64),
            Some(Value::Number(n)) if n.is_i64() => Value::from(v.round() as i64),
            _ => Value::from(v),
        };
        out.insert(f.key.to_string(), shaped);
    }
    (enabled, out)
}

/// The op type of effector-driven step type `type_id`, when it moves its
/// settings to its effector.
fn moving_def(type_id: &str) -> Option<std::sync::Arc<dyn OpDef>> {
    crate::meshop_types::op_def(type_id).filter(|d| !d.effector_settings().is_empty())
}

/// The settings of step values `values` that wait for its effector.
pub fn pending_of(values: &Value) -> Map<String, Value> {
    values
        .get(PENDING_KEY)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// Moves the settings waiting on step `op` of mesh `item` onto its
/// effector item, when it links one that exists. Returns whether
/// anything moved.
pub fn flush(scene: &mut Scene, item: u64, op: u64) -> Result<bool> {
    let Some(kind) = scene
        .item(item)
        .and_then(|i| i.mesh_stack.as_ref())
        .and_then(|s| s.ops.iter().find(|o| o.id == op))
        .map(|o| o.kind.clone())
    else {
        return Ok(false);
    };
    let values = kind.values();
    let pending = pending_of(&values);
    let fx = crate::meshop_effector::effector_of(&kind);
    let type_id = kind.type_id().to_owned();
    let Some(fx) = fx.filter(|&fx| scene.item(fx).is_some_and(|i| i.is_effector())) else {
        return Ok(false);
    };
    let kind_unset = scene
        .item(fx)
        .and_then(|i| i.common.effector.as_deref())
        .is_some_and(|e| e.kind.is_empty());
    if pending.is_empty() && !kind_unset {
        return Ok(false);
    }
    if let Some(e) = scene
        .item_mut(fx)
        .and_then(|i| i.common.effector.as_deref_mut())
    {
        if e.kind.is_empty() {
            e.kind = type_id;
        }
        for (k, v) in pending {
            e.settings.insert(k, v);
        }
    }
    if values.get(PENDING_KEY).is_some() {
        let mut clear = Map::new();
        clear.insert(PENDING_KEY.into(), Value::Null);
        let next = kind.with_values(&clear)?;
        if let Some(o) = scene
            .item_mut(item)
            .and_then(|i| i.mesh_stack.as_mut())
            .and_then(|s| s.ops.iter_mut().find(|o| o.id == op))
        {
            o.kind = next;
        }
    }
    Ok(true)
}

/// [`flush`] for every effector step in the scene (at open).
pub fn flush_all(scene: &mut Scene) {
    let steps: Vec<(u64, u64)> = scene
        .items
        .iter()
        .flat_map(|i| {
            i.mesh_stack
                .iter()
                .flat_map(|s| &s.ops)
                .filter(|o| crate::meshop_effector::takes_effector(o.kind.type_id()))
                .map(move |o| (i.id, o.id))
        })
        .collect();
    for (item, op) in steps {
        // A step that can't be flushed keeps its settings waiting; its
        // effector then reads as its defaults, as before.
        let _ = flush(scene, item, op);
    }
}

/// The deformer type effector `id` belongs to: its own kind, else the
/// type of the first step that links it.
pub fn kind_of(scene: &Scene, id: u64) -> Option<String> {
    let own = scene.item(id)?.common.effector.as_deref()?;
    if !own.kind.is_empty() {
        return Some(own.kind.clone());
    }
    let (mesh, op) = *scene.effector_users(id).first()?;
    let item = scene.item(mesh)?;
    let op = item.mesh_stack.as_ref()?.ops.iter().find(|o| o.id == op)?;
    Some(op.kind.type_id().to_owned())
}

/// The fields effector `id` shows and keys (none when its kind keeps
/// them on its step), with the type's defaults.
pub fn fields_of(scene: &Scene, id: u64) -> (Vec<Field>, Value) {
    match kind_of(scene, id).as_deref().and_then(moving_def) {
        Some(d) => (d.effector_settings().to_vec(), d.effector_defaults()),
        None => (Vec::new(), Value::Null),
    }
}

impl Scene {
    /// Effector `id`'s Enable and settings changed by `changes` (EFX-03),
    /// checked as its deformer type checks them. Returns whether anything
    /// changed.
    pub fn set_effector_settings(&mut self, id: u64, changes: &Map<String, Value>) -> Result<bool> {
        let kind = kind_of(self, id).ok_or("That item isn't an effector")?;
        let def = moving_def(&kind);
        let e = self
            .item(id)
            .and_then(|i| i.common.effector.as_deref())
            .ok_or("That item isn't an effector")?;
        let mut enabled = e.enabled;
        let mut settings = e.settings.clone();
        for (k, v) in changes {
            if k == ENABLE_KEY {
                enabled = v.as_bool().ok_or("Enable must be true or false")?;
                continue;
            }
            let def = def
                .as_ref()
                .ok_or("This effector has no settings of its own")?;
            if !def.effector_settings().iter().any(|f| f.key == k.as_str()) {
                return Err(format!("The effector has no setting {k}"));
            }
            settings.insert(k.clone(), v.clone());
        }
        if let Some(def) = &def {
            settings = def.check_effector_settings(&settings)?;
        }
        let e = self
            .item_mut(id)
            .and_then(|i| i.common.effector.as_deref_mut())
            .ok_or("That item isn't an effector")?;
        if e.enabled == enabled && e.settings == settings && !e.kind.is_empty() {
            return Ok(false);
        }
        e.enabled = enabled;
        e.settings = settings;
        e.kind = kind;
        Ok(true)
    }
}

/// `effector.<name>` → the setting's name, for an effector item's channel.
fn channel_key(name: &str) -> Option<&str> {
    name.strip_prefix(CHANNEL_PREFIX).filter(|k| !k.is_empty())
}

/// Effector `item`'s setting channels: `effector.enable`, then one per
/// number, whole-number or switch setting.
pub fn channel_names(scene: &Scene, item: u64) -> Vec<String> {
    if !scene.item(item).is_some_and(|i| i.is_effector()) {
        return Vec::new();
    }
    let (fields, _) = fields_of(scene, item);
    std::iter::once(ENABLE_KEY)
        .chain(fields.iter().filter(|f| keyable(&f.kind)).map(|f| &*f.key))
        .map(|k| format!("{CHANNEL_PREFIX}{k}"))
        .collect()
}
fn keyable(kind: &FieldKind) -> bool {
    matches!(
        kind,
        FieldKind::Distance
            | FieldKind::Angle
            | FieldKind::Percent
            | FieldKind::Number
            | FieldKind::Count { .. }
            | FieldKind::Choice(_)
            | FieldKind::Check
    )
}

/// The value of setting `key` of effector `id`, as a number (its default
/// when it has none set).
pub fn read_setting(scene: &Scene, id: u64, key: &str) -> Option<f64> {
    let e = scene.item(id)?.common.effector.as_deref()?;
    if key == ENABLE_KEY {
        return Some(f64::from(u8::from(e.enabled)));
    }
    let (fields, defaults) = fields_of(scene, id);
    fields.iter().find(|f| f.key == key)?;
    let v = number(e.settings.get(key).or_else(|| defaults.get(key)));
    v.is_finite().then_some(v)
}

/// Writes setting `key` of effector `id` (posing: no undo step), shaped
/// and checked as a Properties edit is.
pub fn write_setting(scene: &mut Scene, id: u64, key: &str, value: f64) -> Result<()> {
    let mut changes = Map::new();
    if key == ENABLE_KEY {
        changes.insert(key.into(), Value::Bool(value >= 0.5));
    } else {
        let (fields, defaults) = fields_of(scene, id);
        let (_, shaped) = from_reads(
            &[1., 1., value],
            &fields
                .into_iter()
                .filter(|f| f.key == key)
                .collect::<Vec<_>>(),
            &defaults,
        );
        let v = shaped
            .get(key)
            .cloned()
            .ok_or_else(|| format!("The effector has no setting {key}"))?;
        changes.insert(key.into(), v);
    }
    scene.set_effector_settings(id, &changes).map(|_| ())
}

/// Channel `name` of item `item`: `None` when it isn't an effector
/// setting channel; `Some(None)` when it is one without a number now.
pub fn read(scene: &Scene, item: u64, name: &str) -> Option<Option<f64>> {
    let key = channel_key(name)?;
    scene.item(item).filter(|i| i.is_effector())?;
    Some(read_setting(scene, item, key))
}

/// Writes channel `name` of item `item` (posing). `None` when it isn't
/// an effector setting channel.
pub fn write(scene: &mut Scene, item: u64, name: &str, value: f64) -> Option<Result<()>> {
    let key = channel_key(name)?;
    scene.item(item).filter(|i| i.is_effector())?;
    Some(write_setting(scene, item, key, value))
}

/// The field behind channel `name` of effector `item`, for its unit.
pub fn channel_field(scene: &Scene, item: u64, name: &str) -> Option<FieldKind> {
    let key = channel_key(name)?;
    if key == ENABLE_KEY {
        return Some(FieldKind::Check);
    }
    let (fields, _) = fields_of(scene, item);
    fields.into_iter().find(|f| f.key == key).map(|f| f.kind)
}

/// For a mesh's old op channel `op<op>.<key>` (meshop_channels.rs): the
/// effector and setting it now stands for, when step `op` of `item` moved
/// `key` onto its effector.
pub fn moved_channel(scene: &Scene, item: u64, op: u64, key: &str) -> Option<u64> {
    let kind = &scene
        .item(item)?
        .mesh_stack
        .as_ref()?
        .ops
        .iter()
        .find(|o| o.id == op)?
        .kind;
    let def = moving_def(kind.type_id())?;
    def.effector_settings().iter().find(|f| f.key == key)?;
    crate::meshop_effector::effector_of(kind).filter(|&fx| scene.item(fx).is_some())
}
