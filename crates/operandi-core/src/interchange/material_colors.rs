//! One colour per material for the formats that carry no more than that
//! here (OBJ's .mtl, FBX, 3MF), read from the Shader Tree as renders do.
use super::gltf_material::{Flat, average, flat};
use crate::shader_eval::{Context, Input, Principled};
use crate::{Material, Scene};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Each material's plain values by tag, for the visible meshes of `scene`,
/// and a note naming those whose picture or pattern couldn't come along.
/// `None` for scenes whose stored materials are what renders show (older
/// files, plain imports).
pub(super) fn from_shader_tree(scene: &Scene) -> Option<(BTreeMap<String, Material>, Vec<String>)> {
    if matches!(scene.render_shader_tree(), Cow::Owned(_)) {
        return None;
    }
    let tree = scene.shading_tree();
    let mut materials = scene.materials.to_owned_value();
    let mut seen: BTreeMap<String, bool> = BTreeMap::new();
    for item in scene.items.iter().filter(|i| i.visible && i.is_mesh()) {
        let mut frames = None;
        for (f, face) in item.mesh.faces.iter().enumerate() {
            // A material looks the same on all its polygons unless a group
            // masks parts or sets too; its first polygon decides.
            if item.mesh.is_polyline(f) || seen.contains_key(face.material.as_str()) {
                continue;
            }
            let (ancestors, locators) = frames.get_or_insert_with(|| {
                (scene.item_ancestors(item.id), scene.locator_frames(item.id))
            });
            let sets: Vec<&str> = (item.mesh.attributes.polygon_sets.iter())
                .filter(|(_, faces)| faces.contains(&(f as u32)))
                .map(|(name, _)| name.as_str())
                .collect();
            let ctx = Context {
                item: item.id,
                ancestors,
                material: &face.material,
                part: face.part.as_deref(),
                sets: &sets,
                locators,
            };
            let surface = tree.evaluate(&ctx).principled();
            let (material, plain) = plain_values(&surface);
            materials.insert(face.material.to_string(), material);
            seen.insert(face.material.to_string(), plain);
        }
    }
    let reduced: Vec<&str> = (seen.iter().filter(|(_, plain)| !**plain))
        .map(|(tag, _)| if tag.is_empty() { "Default" } else { tag })
        .collect();
    let notes = if reduced.is_empty() {
        Vec::new()
    } else {
        vec![format!(
            "Pictures and patterns on the colour aren't written, only an average colour: {} (glTF \
             and USD carry pictures)",
            reduced.join(", ")
        )]
    };
    Some((materials, notes))
}

/// The surface as a stored material, and whether its colour is exact.
fn plain_values(surface: &Principled) -> (Material, bool) {
    let input = |which: Input| {
        (surface.inputs.iter())
            .find(|(i, _)| *i == which)
            .map(|(_, e)| e)
    };
    let start = Material::default();
    let (color, plain) = match input(Input::BaseColor) {
        None => (start.color, true),
        Some(e) => match flat(e) {
            Some(Flat::Const(c)) => (c, true),
            _ => (average(e), false),
        },
    };
    let specular = input(Input::SpecularIorLevel).map_or(start.specular, |e| average(e)[0]);
    let material = Material {
        color: color.map(|c| c.clamp(0., 1.)),
        diffuse: 1.,
        specular: specular.clamp(0., 1.),
        ..start
    };
    (material, plain)
}
