//! `scene_info`'s `references`: each Reference item's linked file, whether
//! it changed on disk since it was read (the signal to run
//! `reference.reload`), and what it shows (operandi_core::reference_item).
use operandi_core::reference_item;
use serde_json::{Value, json};

/// Every Reference item: id, name, parent, file, `state` ("ok" or
/// "missing", with the reason in `error`), `changed_on_disk`, and the
/// file's items (name, kind, parent as an index into that list).
pub fn references_json(scene: &operandi_core::Scene) -> Vec<Value> {
    scene
        .items
        .iter()
        .filter_map(|i| {
            let file = &i.reference.as_ref()?.file;
            let mut out = json!({
                "id": i.id,
                "name": i.name,
                "parent": i.parent,
                "file": file,
                "changed_on_disk": reference_item::changed_on_disk(file),
            });
            match reference_item::content(file) {
                Ok(content) => {
                    let index = |id: u64| content.items.iter().position(|m| m.id == id);
                    let items: Vec<Value> = content
                        .items
                        .iter()
                        .filter(|m| m.environment.is_none() && !m.is_texture_item())
                        .map(|m| {
                            json!({
                                "name": m.name,
                                "kind": operandi_core::item_query::kind(m),
                                "parent": m.parent.and_then(index),
                                "faces": m.mesh.faces.len(),
                            })
                        })
                        .collect();
                    out["state"] = json!("ok");
                    out["items"] = json!(items);
                }
                Err(e) => {
                    out["state"] = json!("missing");
                    out["error"] = json!(e);
                }
            }
            Some(out)
        })
        .collect()
}
