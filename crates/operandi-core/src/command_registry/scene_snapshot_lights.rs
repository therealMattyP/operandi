//! The full snapshot's extra light keys (Kit hooks P1, B1): what the
//! render snapshot (ORS) says about a light, from the same core
//! description (`render_snapshot::light`), added to the keys
//! `operandi.scene.snapshot` has always given. The cheap `transforms:true`
//! answer doesn't carry them.
use crate::camera_light::LightKind;
use serde_json::{Map, Value, json};

/// ORS light keys the full snapshot adds, under the same names. A key a
/// kind doesn't use (an area light's `size`, a spot's `falloff`) is left
/// out, as in ORS.
const SHARED: [&str; 9] = [
    "intensity_unit",
    "dissolve",
    "size",
    "shape",
    "falloff",
    "visibility",
    "light_group",
    "links",
    "user_channels",
];

/// The keys `item`'s light adds to the full snapshot; empty when the core
/// description has none for it (no light, or no usable world frame).
pub(super) fn extra(scene: &crate::Scene, item: &crate::Item) -> Map<String, Value> {
    let mut out = Map::new();
    let (Some(l), Some(described)) = (
        item.light.as_ref(),
        crate::render_snapshot::light(scene, item, &mut Vec::new()),
    ) else {
        return out;
    };
    let Ok(Value::Object(mut ors)) = serde_json::to_value(described) else {
        return out;
    };
    for key in SHARED {
        if let Some(v) = ors.remove(key) {
            out.insert(key.into(), v);
        }
    }
    // Named as this answer's own `color` is.
    out.insert("shadow_color".into(), json!(l.stored.shadow_color));
    match l.kind {
        // The mesh item whose shape glows. A render draws it as this
        // light, not as itself: use the mesh or the light, never both.
        LightKind::Mesh => {
            let glowing = l
                .prototype
                .filter(|&id| scene.item(id).is_some_and(|i| i.is_mesh()));
            out.insert("mesh".into(), json!(glowing));
            out.insert(
                "use_mesh_transform".into(),
                json!(l.use_prototype_transform),
            );
        }
        // The even radiance it adds to the world, as ORS's
        // `world.dome_radiance` sums it (that also adds the Render item's
        // ambient light).
        LightKind::Dome => {
            let k = l.intensity * l.material_factor() * (1.0 - l.dissolve);
            out.insert("radiance".into(), json!(l.color.map(|c| c * k)));
        }
        _ => {}
    }
    out
}
