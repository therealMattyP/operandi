//! Kit Python reads and edits one material by its tag, and reads a
//! file's materials without importing them (`operandi.material_get`,
//! `operandi.material_set`, `operandi.file_materials`).
//!
//! A material here is the Shader Tree's Material Group whose mask is that
//! material tag, and every layer inside it. Layers come in the shape the
//! scene file saves them, so a kit can compare them, change values and
//! write them back. A write keeps the structure: the same layers, in the
//! same places, of the same kinds, using the same images and locators.
use crate::shader_tree::{Node, NodeKind, ShaderTree, TagMask, TagType, TextureSource};
use crate::{Editor, Result, Scene};
use serde_json::{Map, Value, json};

/// The one top-level-or-nested Material Group masked to `tag`.
fn group<'a>(tree: &'a ShaderTree, tag: &str) -> Result<&'a Node> {
    let mut found = tree.nodes.iter().filter(|n| {
        matches!(&n.kind, NodeKind::Group(g)
            if g.tag_type == TagType::Material && g.tag == TagMask::Name(tag.to_owned()))
    });
    let node = found
        .next()
        .ok_or_else(|| format!("No Material Group for the material \"{tag}\""))?;
    if found.next().is_some() {
        return Err(format!(
            "More than one Material Group for the material \"{tag}\""
        ));
    }
    Ok(node)
}

/// The group's layers, every level, in Shader Tree order.
fn layers<'a>(tree: &'a ShaderTree, group: &Node) -> Vec<&'a Node> {
    tree.nodes
        .iter()
        .filter(|n| n.id != group.id && tree.is_within(n.id, group.id))
        .collect()
}

fn as_json(node: &Node) -> Result<Value> {
    serde_json::to_value(node).map_err(|e| e.to_string())
}

/// `{"group", "layers", "images", "locators"}` for the material `tag`:
/// the group and its layers as saved, the paths of the images its
/// texture layers use (by image id) and their Texture Locators' settings
/// and transforms (by item id).
pub fn material_data(scene: &Scene, tag: &str) -> Result<Value> {
    let tree = &scene.shader_tree;
    let group = group(tree, tag)?;
    let inside = layers(tree, group);
    let mut images = Map::new();
    let mut locators = Map::new();
    for node in &inside {
        let NodeKind::Texture(t) = &node.kind else {
            continue;
        };
        if let TextureSource::ImageMap {
            image: Some(id), ..
        } = &t.source
            && let Some(image) = scene.images.iter().find(|i| i.id == *id)
        {
            images.insert(id.to_string(), json!(image.path));
        }
        if let Some(id) = t.locator
            && let Some(item) = scene.item(id)
        {
            locators.insert(
                id.to_string(),
                json!({"texture": item.texture, "transform": item.transform}),
            );
        }
    }
    Ok(json!({
        "group": as_json(group)?,
        "layers": inside.into_iter().map(as_json).collect::<Result<Vec<_>>>()?,
        "images": images,
        "locators": locators,
    }))
}

/// Every material `path` would import, by tag, as [`material_data`]
/// gives them, plus the import's `notes`. The scene is untouched.
pub fn file_materials(path: &std::path::Path) -> Result<Value> {
    let imported = crate::interchange::import(path)?;
    let scene = &imported.scene;
    let mut out = Map::new();
    for node in &scene.shader_tree.nodes {
        if let NodeKind::Group(g) = &node.kind
            && g.tag_type == TagType::Material
            && let TagMask::Name(tag) = &g.tag
            && !out.contains_key(tag)
        {
            out.insert(tag.clone(), material_data(scene, tag)?);
        }
    }
    Ok(json!({"materials": out, "notes": imported.notes}))
}

/// The image and locator a texture layer uses: a write may not change them.
fn texture_links(node: &Node) -> Option<(Option<u64>, Option<u64>)> {
    let NodeKind::Texture(t) = &node.kind else {
        return None;
    };
    let image = match &t.source {
        TextureSource::ImageMap { image, .. } => *image,
        _ => None,
    };
    Some((image, t.locator))
}

/// Checks one written layer against the one it replaces.
fn check_same_place(old: &Node, new: &Node) -> Result<()> {
    let refuse = |what: &str| Err(format!("Layer {} {what}", old.id));
    if new.parent != old.parent {
        return refuse("can't move");
    }
    if std::mem::discriminant(&new.kind) != std::mem::discriminant(&old.kind) {
        return refuse("can't change its kind");
    }
    if texture_links(new) != texture_links(old) {
        return refuse("can't change its image or locator");
    }
    if let (NodeKind::Group(a), NodeKind::Group(b)) = (&old.kind, &new.kind)
        && (a.tag_type != b.tag_type || a.tag != b.tag)
    {
        return refuse("can't change its material tag");
    }
    Ok(())
}

/// The layers in `data` (`group` and/or `layers`, as [`material_data`]
/// gives them) checked against the material `tag`'s current ones.
fn replacements(tree: &ShaderTree, tag: &str, data: &Value) -> Result<Vec<Node>> {
    let group = group(tree, tag)?;
    let mut ours: Vec<u64> = layers(tree, group).iter().map(|n| n.id).collect();
    ours.push(group.id);
    let mut given: Vec<&Value> = data
        .get("layers")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |l| l.iter().collect());
    given.extend(data.get("group"));
    if given.is_empty() {
        return Err("Give the material's group or layers to write".into());
    }
    let mut out: Vec<Node> = Vec::with_capacity(given.len());
    for value in given {
        let node: Node = serde_json::from_value(value.clone())
            .map_err(|e| format!("Not a Shader Tree layer: {e}"))?;
        if !ours.contains(&node.id) {
            return Err(format!("Layer {} isn't part of \"{tag}\"", node.id));
        }
        if out.iter().any(|n| n.id == node.id) {
            return Err(format!("Layer {} is given twice", node.id));
        }
        check_same_place(tree.get(node.id).expect("listed above"), &node)?;
        out.push(node);
    }
    Ok(out)
}

impl Editor {
    /// Writes changed settings into the material `tag`'s layers as one
    /// undo step. Only layers already in it can be written, and each keeps
    /// its place, kind, image and locator.
    pub fn set_material_data(&mut self, tag: &str, data: &Value) -> Result<()> {
        let nodes = replacements(&self.scene.shader_tree, tag, data)?;
        self.anim_step("Set Material", move |e| {
            let tree = &mut e.scene.shader_tree;
            let mut changed = false;
            for node in nodes {
                let slot = tree
                    .nodes
                    .iter_mut()
                    .find(|n| n.id == node.id)
                    .expect("checked");
                changed |= *slot != node;
                *slot = node;
            }
            Ok(changed)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene_with_material() -> Editor {
        let mut e = Editor::default();
        crate::command_line::run_line(&mut e, "mesh.new")
            .expect("headless")
            .expect("mesh.new");
        e.scene
            .shader_tree
            .ensure_material("Red", &crate::Material::default())
            .unwrap();
        e
    }

    #[test]
    fn reads_and_writes_one_material() {
        let mut e = scene_with_material();
        let data = material_data(&e.scene, "Red").unwrap();
        let layers = data["layers"].as_array().unwrap();
        assert!(!layers.is_empty());
        let mut group = data["group"].clone();
        group["name"] = json!("Renamed");
        e.set_material_data("Red", &json!({"group": group}))
            .unwrap();
        assert_eq!(
            material_data(&e.scene, "Red").unwrap()["group"]["name"],
            "Renamed"
        );
        assert!(
            e.set_material_data("Blue", &json!({"group": group}))
                .is_err()
        );
    }

    #[test]
    fn refuses_moving_or_retagging() {
        let mut e = scene_with_material();
        let data = material_data(&e.scene, "Red").unwrap();
        let mut moved = data["layers"][0].clone();
        moved["parent"] = Value::Null;
        assert!(
            e.set_material_data("Red", &json!({"layers": [moved]}))
                .is_err()
        );
        let before = e.scene.shader_tree.clone();
        let mut group = data["group"].clone();
        group["kind"]["Group"]["tag"] = json!({"Name": "Blue"});
        assert!(
            e.set_material_data("Red", &json!({"group": group}))
                .is_err()
        );
        assert_eq!(e.scene.shader_tree, before);
    }
}
