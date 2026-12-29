//! What a kit keeps in the scene (`operandi.scene_data`, kit platform
//! design 2.4): JSON values by name, one set per kit.
//!
//! It is part of the scene like anything else: saved with it, undone with
//! it, and kept as it is while the kit is off or not installed (KIT-1).
use crate::{Editor, Result, Scene, Shared};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Each kit's values, by kit id. A kit with none has no entry.
pub type KitSceneData = Shared<BTreeMap<String, Map<String, Value>>>;

pub(crate) fn has_kit_scene_data(scene: &Scene) -> bool {
    !scene.kit_data.is_empty()
}

/// Everything kit `kit` keeps in `scene`.
pub fn all(scene: &Scene, kit: &str) -> Map<String, Value> {
    scene.kit_data.get(kit).cloned().unwrap_or_default()
}

impl Editor {
    /// Keeps `value` under `key` for `kit`, as one undo step; `None`
    /// forgets the key. Nothing happens when it is that already. `kit` must
    /// be a kit's id (`kit_manifest::check_id`).
    pub fn set_kit_scene_data(
        &mut self,
        kit: &str,
        key: String,
        value: Option<Value>,
    ) -> Result<()> {
        if key.is_empty() {
            return Err("Give the value a name".into());
        }
        let now = self.scene.kit_data.get(kit).and_then(|kept| kept.get(&key));
        if now == value.as_ref() {
            return Ok(());
        }
        self.anim_step("Change Kit Data", |e| {
            let data = &mut *e.scene.kit_data;
            let kept = data.entry(kit.to_owned()).or_default();
            match value {
                Some(value) => kept.insert(key, value),
                None => kept.remove(&key),
            };
            if kept.is_empty() {
                data.remove(kit);
            }
            Ok(true)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::{decode, encode};
    use serde_json::json;

    fn set(e: &mut Editor, kit: &str, key: &str, value: Option<Value>) {
        e.set_kit_scene_data(kit, key.into(), value).unwrap();
    }

    #[test]
    fn values_are_undone_and_saved_with_the_scene() {
        let mut e = Editor::default();
        let plain = encode(&e.scene).unwrap();
        set(&mut e, "toy", "seed", Some(json!(7)));
        set(&mut e, "toy", "none", Some(Value::Null));
        set(&mut e, "other", "seed", Some(json!([1.5, "a"])));
        let steps = e.history.undo.len();
        set(&mut e, "toy", "seed", Some(json!(7)));
        set(&mut e, "toy", "missing", None);
        assert_eq!(e.history.undo.len(), steps, "no change, no step");

        // No kit is installed here: the values are kept all the same.
        let read = decode(&encode(&e.scene).unwrap()).unwrap();
        assert_eq!(read.kit_data, e.scene.kit_data);
        assert_eq!(all(&read, "toy").len(), 2);
        assert_eq!(all(&read, "other")["seed"], json!([1.5, "a"]));

        e.dispatch(crate::Command::Undo).unwrap();
        assert!(all(&e.scene, "other").is_empty());
        e.dispatch(crate::Command::Redo).unwrap();
        assert_eq!(all(&e.scene, "other").len(), 1);
        set(&mut e, "other", "seed", None);
        set(&mut e, "toy", "seed", None);
        set(&mut e, "toy", "none", None);
        assert_eq!(encode(&e.scene).unwrap(), plain, "nothing stays behind");
    }

    #[test]
    fn an_empty_name_changes_nothing() {
        let mut e = Editor::default();
        let steps = e.history.undo.len();
        let set = e.set_kit_scene_data("toy", String::new(), Some(json!(1)));
        assert!(set.is_err());
        assert!(!has_kit_scene_data(&e.scene));
        assert_eq!(e.history.undo.len(), steps);
    }
}
