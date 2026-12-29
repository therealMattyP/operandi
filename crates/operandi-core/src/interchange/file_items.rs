//! `operandi.file_items`: what a file holds, read without importing it.
use crate::Result;
use crate::animation::script_anim;
use serde_json::{Value, json};

/// Every item `path` would import, read without importing it, for kit
/// Python that compares a file with the scene (`operandi.file_items`):
/// `{"items": [...], "notes": [...]}`. Each item has the `id`, `name`,
/// `kind`, `parent` and `tags` that `operandi.items()` gives, plus
/// `anim_data`'s fields. Ids are the file's own: they name no scene item.
pub fn file_items(path: &std::path::Path) -> Result<Value> {
    let imported = super::import(path)?;
    let scene = &imported.scene;
    let mut items = Vec::new();
    for item in scene.items.iter() {
        let mut entry = script_anim::anim_data(scene, item.id)?;
        let tags: serde_json::Map<String, Value> = item
            .common
            .extras
            .tags
            .iter()
            .map(|t| (t.kind.clone(), Value::String(t.value.clone())))
            .collect();
        let map = entry.as_object_mut().expect("anim_data is an object");
        map.insert("id".into(), json!(item.id));
        map.insert("name".into(), json!(item.name));
        map.insert(
            "kind".into(),
            json!(crate::scene_items::item_query::kind(item)),
        );
        map.insert("parent".into(), json!(item.parent));
        map.insert("tags".into(), Value::Object(tags));
        items.push(entry);
    }
    Ok(json!({"items": items, "notes": imported.notes}))
}
