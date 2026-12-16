//! One store for the tools' last-used values (untangle E1).
//!
//! Each tool remembers the values of its last use (UIC-95): Cone's sizes,
//! Boolean's options, Subdivide's method ... These used to be one `Editor`
//! field per tool, so the editor named every tool's option type. Now each
//! tool file names a key type for its values (`impl PresetKey for
//! ConePreset { type Value = ConeParameters; }`) and the editor keeps one
//! `presets: ToolPresets`, read with `editor.presets.get::<ConePreset>()`.
//!
//! A key that was never written reads as its value type's `Default`, the
//! same value the old field started with, and two stores compare equal
//! when every key reads the same (a written default equals an unwritten
//! key), so `Editor`'s `PartialEq` sees what it saw before. Values are
//! shared between copies of the editor (it is copied for every command)
//! and copied only when one copy writes.
//!
//! Saved between launches (TLM-02, #1424): each key has a fixed `NAME`,
//! and `to_saved` / `read_saved` turn the store into one JSON object and
//! back (`tool_memory.rs` writes it to the user's data folder). A saved
//! value that no longer reads (an older build, a removed option) is left
//! out, so that key starts from its default.
use serde::{Serialize, de::DeserializeOwned};
use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

/// A tool's key into [`ToolPresets`]: usually an empty enum in the tool's
/// own file, naming the type of value it keeps.
pub trait PresetKey: 'static {
    /// The key's name in the saved tool memory. Never rename one: the
    /// saved values under the old name would be forgotten.
    const NAME: &'static str;
    type Value: Clone + Default + PartialEq + Send + Sync + Serialize + DeserializeOwned + 'static;
}

/// A stored value with its type erased.
trait Entry: Send + Sync {
    fn clone_entry(&self) -> Arc<dyn Entry>;
    fn same(&self, other: &dyn Entry) -> bool;
    fn is_default(&self) -> bool;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn to_json(&self) -> Option<serde_json::Value>;
    fn without_amounts(&self, paths: &[&str]) -> Option<Arc<dyn Entry>>;
}

impl<T: Clone + Default + PartialEq + Send + Sync + Serialize + DeserializeOwned + 'static> Entry
    for T
{
    fn clone_entry(&self) -> Arc<dyn Entry> {
        Arc::new(self.clone())
    }
    fn same(&self, other: &dyn Entry) -> bool {
        other.as_any().downcast_ref::<T>() == Some(self)
    }
    fn is_default(&self) -> bool {
        *self == T::default()
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn to_json(&self) -> Option<serde_json::Value> {
        serde_json::to_value(self).ok()
    }
    fn without_amounts(&self, paths: &[&str]) -> Option<Arc<dyn Entry>> {
        let kept = serde_json::to_value(self).ok()?;
        let factory = serde_json::to_value(T::default()).ok()?;
        let value: T = serde_json::from_value(without_amounts(kept, &factory, paths)).ok()?;
        (value != *self).then(|| Arc::new(value) as Arc<dyn Entry>)
    }
}

/// TLM3-02..05 (spec tool-memory-2026-12-16; Jason 2026-12-16 "amounts
/// reset, counts stay"): `kept` with the amounts at `paths` put back to
/// their factory values from `factory`. Everything else (counts, switches,
/// choice lists, profiles) stays as kept. A path is a dotted field path
/// ("chamfer.offset"); "" is the whole value. Where the factory value has
/// nothing at a path (an unset option), the amount goes to zero.
pub fn without_amounts(
    mut kept: serde_json::Value,
    factory: &serde_json::Value,
    paths: &[&str],
) -> serde_json::Value {
    for path in paths {
        let keys: Vec<&str> = path.split('.').filter(|k| !k.is_empty()).collect();
        let mut here = Some(&mut kept);
        let mut there = Some(factory);
        for key in &keys {
            here = here.and_then(|v| v.get_mut(*key));
            there = there.and_then(|f| f.get(*key));
        }
        // A path the value doesn't have (an unset option) has no amount.
        let Some(here) = here.filter(|v| !v.is_null()) else {
            continue;
        };
        *here = match there {
            Some(f) if !f.is_null() => f.clone(),
            _ => zero_like(here),
        };
    }
    kept
}

/// The same shape as `value` with every number at zero.
fn zero_like(value: &serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Value::Number(_) => Value::from(0.0),
        Value::Array(items) => Value::Array(items.iter().map(zero_like).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(k, v)| (k.clone(), zero_like(v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

#[derive(Clone, Default)]
pub struct ToolPresets {
    values: BTreeMap<TypeId, Slot>,
}

/// One written key: its saved name and value.
#[derive(Clone)]
struct Slot {
    name: &'static str,
    entry: Arc<dyn Entry>,
}

impl ToolPresets {
    /// The value `K` keeps: its last write, or `K::Value::default()`.
    pub fn get<K: PresetKey>(&self) -> &K::Value {
        match self.values.get(&TypeId::of::<K>()) {
            Some(slot) => downcast::<K>(slot.entry.as_ref()),
            None => default_of::<K>(),
        }
    }

    /// The value `K` keeps, to change in place.
    pub fn get_mut<K: PresetKey>(&mut self) -> &mut K::Value {
        let slot = self
            .values
            .entry(TypeId::of::<K>())
            .or_insert_with(|| Slot {
                name: K::NAME,
                entry: Arc::new(K::Value::default()),
            });
        let entry = &mut slot.entry;
        if Arc::get_mut(entry).is_none() {
            // Shared with another copy of the editor: copy it first.
            *entry = entry.clone_entry();
        }
        let entry = Arc::get_mut(entry).expect("a fresh copy is not shared");
        entry
            .as_any_mut()
            .downcast_mut::<K::Value>()
            .expect("a preset key always stores its own value type")
    }

    /// Replaces the value `K` keeps.
    pub fn set<K: PresetKey>(&mut self, value: K::Value) {
        self.values.insert(
            TypeId::of::<K>(),
            Slot {
                name: K::NAME,
                entry: Arc::new(value),
            },
        );
    }

    /// Forgets `K`'s value, so it reads as the default again (a fresh
    /// launch's, `Command::ResetToolAttributes`).
    pub fn forget<K: PresetKey>(&mut self) {
        self.values.remove(&TypeId::of::<K>());
    }

    /// Nothing was ever written (a new editor's store).
    /// Puts the amounts of the named keys back to their factory values and
    /// keeps everything else ([`without_amounts`]): `(key name, paths)`.
    pub fn reset_amounts(&mut self, amounts: &[(&str, &[&str])]) {
        for slot in self.values.values_mut() {
            if let Some((_, paths)) = amounts.iter().find(|(name, _)| *name == slot.name)
                && let Some(entry) = slot.entry.without_amounts(paths)
            {
                slot.entry = entry;
            }
        }
    }

    pub fn is_untouched(&self) -> bool {
        self.values.is_empty()
    }

    /// Every written key that differs from its default, by name, for the
    /// saved tool memory (TLM-02).
    pub fn to_saved(&self) -> serde_json::Map<String, serde_json::Value> {
        self.values
            .values()
            .filter(|slot| !slot.entry.is_default())
            .filter_map(|slot| Some((slot.name.to_string(), slot.entry.to_json()?)))
            .collect()
    }

    /// `K`'s value from saved tool memory, when it is there and still
    /// reads; otherwise `K` is left as it was.
    pub fn read_saved<K: PresetKey>(&mut self, saved: &serde_json::Map<String, serde_json::Value>) {
        if let Some(value) = saved
            .get(K::NAME)
            .and_then(|v| serde_json::from_value::<K::Value>(v.clone()).ok())
        {
            self.set::<K>(value);
        }
    }
}

impl PartialEq for ToolPresets {
    /// Equal when every key reads the same; an unwritten key reads as its
    /// default.
    fn eq(&self, other: &Self) -> bool {
        let matches = |a: &Self, b: &Self| {
            a.values.iter().all(|(id, x)| match b.values.get(id) {
                // Shared by two copies: the same value without a compare.
                Some(y) => Arc::ptr_eq(&x.entry, &y.entry) || x.entry.same(y.entry.as_ref()),
                None => x.entry.is_default(),
            })
        };
        matches(self, other) && matches(other, self)
    }
}

fn downcast<K: PresetKey>(entry: &dyn Entry) -> &K::Value {
    entry
        .as_any()
        .downcast_ref::<K::Value>()
        .expect("a preset key always stores its own value type")
}

/// `K::Value::default()`, made once per key and kept for the program's
/// life, so `get` can hand out a reference for an unwritten key.
fn default_of<K: PresetKey>() -> &'static K::Value {
    type Defaults = Mutex<HashMap<TypeId, &'static (dyn Any + Send + Sync)>>;
    static DEFAULTS: OnceLock<Defaults> = OnceLock::new();
    let mut defaults = DEFAULTS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let value: &'static (dyn Any + Send + Sync) = *defaults
        .entry(TypeId::of::<K>())
        .or_insert_with(|| Box::leak(Box::new(K::Value::default())));
    value
        .downcast_ref::<K::Value>()
        .expect("a preset key always stores its own value type")
}

#[cfg(test)]
mod tests {
    use super::*;

    enum Size {}
    impl PresetKey for Size {
        const NAME: &str = "Size";
        type Value = f64;
    }
    enum Name {}
    impl PresetKey for Name {
        const NAME: &str = "Name";
        type Value = Option<String>;
    }
    /// A second key with the same value type keeps its own value.
    enum OtherSize {}
    impl PresetKey for OtherSize {
        const NAME: &str = "OtherSize";
        type Value = f64;
    }

    #[test]
    fn an_unwritten_key_reads_as_its_default() {
        let p = ToolPresets::default();
        assert_eq!(*p.get::<Size>(), 0.0);
        assert_eq!(*p.get::<Name>(), None);
    }

    #[test]
    fn writes_are_kept_per_key() {
        let mut p = ToolPresets::default();
        p.set::<Size>(2.0);
        *p.get_mut::<OtherSize>() += 5.0;
        *p.get_mut::<Name>() = Some("cone".into());
        assert_eq!(*p.get::<Size>(), 2.0);
        assert_eq!(*p.get::<OtherSize>(), 5.0);
        assert_eq!(p.get::<Name>().as_deref(), Some("cone"));
        p.forget::<Size>();
        assert_eq!(*p.get::<Size>(), 0.0);
        assert_eq!(*p.get::<OtherSize>(), 5.0);
    }

    #[test]
    fn copies_are_independent() {
        let mut a = ToolPresets::default();
        a.set::<Size>(1.0);
        let mut b = a.clone();
        *b.get_mut::<Size>() = 3.0;
        assert_eq!(*a.get::<Size>(), 1.0);
        assert_eq!(*b.get::<Size>(), 3.0);
    }

    #[test]
    fn a_written_default_equals_an_unwritten_key() {
        let fresh = ToolPresets::default();
        let mut written = ToolPresets::default();
        written.set::<Size>(0.0);
        assert!(fresh == written && written == fresh);
        written.set::<Size>(1.0);
        assert!(fresh != written && written != fresh);
        let mut other = ToolPresets::default();
        other.set::<Size>(1.0);
        assert!(other == written);
        other.set::<Name>(Some(String::new()));
        assert!(other != written);
    }

    /// TLM-02: written values come back by name; defaults are left out,
    /// and a value that no longer reads leaves its key at the default.
    #[test]
    fn saved_values_read_back_by_name() {
        let mut p = ToolPresets::default();
        p.set::<Size>(2.5);
        p.set::<Name>(None);
        let saved = p.to_saved();
        assert_eq!(saved.len(), 1, "the default Name is not saved");
        let mut back = ToolPresets::default();
        back.read_saved::<Size>(&saved);
        back.read_saved::<Name>(&saved);
        assert!(back == p);
        let mut broken = serde_json::Map::new();
        broken.insert("Size".into(), serde_json::json!("not a number"));
        let mut fresh = ToolPresets::default();
        fresh.read_saved::<Size>(&broken);
        assert_eq!(*fresh.get::<Size>(), 0.0);
    }

    #[test]
    fn only_the_named_amounts_go_back_to_their_factory_values() {
        use serde_json::json;
        let factory = json!({"width": 0.0, "segments": [1, 1], "round": false,
            "bend": null, "angle": 89.5});
        let kept = json!({"width": 0.3, "segments": [3, 2], "round": true,
            "bend": {"angle": 30.0, "axis": 2}, "angle": 45.0});
        assert_eq!(
            without_amounts(kept, &factory, &["width", "bend.angle", "missing.path"]),
            json!({"width": 0.0, "segments": [3, 2], "round": true,
                "bend": {"angle": 0.0, "axis": 2}, "angle": 45.0})
        );
        assert_eq!(without_amounts(json!(2.5), &json!(0.0), &[""]), json!(0.0));
    }

    #[test]
    fn reset_amounts_touches_only_the_named_keys() {
        let mut p = ToolPresets::default();
        p.set::<Size>(2.5);
        p.set::<OtherSize>(4.0);
        p.reset_amounts(&[("Size", &[""])]);
        assert_eq!(*p.get::<Size>(), 0.0);
        assert_eq!(*p.get::<OtherSize>(), 4.0);
    }
}
