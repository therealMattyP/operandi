//! The other items a kit item's drawing is made from (`draw_inputs` on
//! its `[[item]]`): `children` (every item below it, at any depth) and
//! `links` (the items its `item` and `items` values name).
//!
//! Each comes to the callback with what the drawing may read: its id,
//! name, kind, kit kind and values, parent, whether it is shown, its
//! placement relative to the drawn item and, for a mesh, a revision that
//! changes with its points. The list is part of the drawing's key, so a
//! change to any of these (an undo too) asks again; moving the drawn item
//! with its children doesn't. Such a drawing also gets the items above it
//! (`ancestors`), and is asked again when they change; a drawing without
//! `draw_inputs` is never asked again for a new parent.

use operandi_core::Item;
use operandi_core::kits::kit_items::{self, KitItemKind};
use operandi_core::kits::kit_manifest::DrawInput;
use serde_json::{Value, json};

/// At most this many input items are given; the rest are left out and
/// `inputs_cut` says so. A drawing made from more is not a preview.
pub(crate) const MAX_INPUTS: usize = 4096;

/// `item`'s inputs as the arguments' `inputs` list, in scene order, and
/// whether `MAX_INPUTS` cut it.
pub(crate) fn inputs(
    scene: &operandi_core::Scene,
    item: &Item,
    kind: &KitItemKind,
) -> (Value, bool) {
    if kind.draw_inputs.is_empty() {
        return (Value::Array(Vec::new()), false);
    }
    let ids = input_ids(scene, item, kind);
    let inverse = scene
        .world_matrix(item.id)
        .map(|world| world.inverse())
        .unwrap_or_default();
    let mut out = Vec::new();
    for other in scene.items.iter().filter(|other| ids.contains(&other.id)) {
        if out.len() == MAX_INPUTS {
            return (Value::Array(out), true);
        }
        out.push(describe(scene, other, inverse));
    }
    (Value::Array(out), false)
}

/// The ids `kind`'s `draw_inputs` name for `item` (never itself).
fn input_ids(
    scene: &operandi_core::Scene,
    item: &Item,
    kind: &KitItemKind,
) -> operandi_core::fxhash::FxHashSet<u64> {
    let mut ids = operandi_core::fxhash::FxHashSet::default();
    if kind.draw_inputs.contains(&DrawInput::Children) {
        // Scene order puts no parent before its children, so walk until
        // nothing more joins.
        let mut below = operandi_core::fxhash::FxHashSet::default();
        below.insert(item.id);
        loop {
            let before = below.len();
            for other in &scene.items {
                if other.parent.is_some_and(|parent| below.contains(&parent)) {
                    below.insert(other.id);
                }
            }
            if below.len() == before {
                break;
            }
        }
        below.remove(&item.id);
        ids.extend(below);
    }
    if kind.draw_inputs.contains(&DrawInput::Links)
        && let Some(data) = item.kit.as_deref()
    {
        let values = kit_items::values_with_defaults(data);
        for field in &kind.fields {
            match (field.kind.as_str(), values.get(&field.key)) {
                ("item", Some(Value::Number(id))) => ids.extend(id.as_u64()),
                ("items", Some(Value::Array(list))) => {
                    ids.extend(list.iter().filter_map(Value::as_u64));
                }
                _ => {}
            }
        }
    }
    ids.remove(&item.id);
    ids
}

/// The items above `item`, nearest first (`arguments["ancestors"]`): their
/// id, name, kind and, for a kit item, its kit kind. A kit whose items
/// nest (an object inside an object of the same kit) reads it to leave
/// the drawing to the outermost one.
pub(crate) fn ancestors(scene: &operandi_core::Scene, item: &Item) -> Value {
    let mut out = Vec::new();
    let mut next = item.parent;
    while let Some(id) = next {
        let Some(above) = scene.item(id) else {
            break;
        };
        let mut entry = json!({
            "id": above.id,
            "name": above.name,
            "kind": operandi_core::item_query::kind(above),
        });
        if let Some(data) = above.kit.as_deref() {
            entry["kit_kind"] = json!(data.kind);
        }
        out.push(entry);
        // A parent loop can't be made, but never follow one.
        if out.len() > scene.items.len() {
            break;
        }
        next = above.parent;
    }
    Value::Array(out)
}

/// What the key holds of `item`'s surroundings: its inputs and the items
/// above it.
pub(crate) fn key_text(scene: &operandi_core::Scene, item: &Item, kind: &KitItemKind) -> String {
    if kind.draw_inputs.is_empty() {
        return String::new();
    }
    json!([inputs(scene, item, kind).0, ancestors(scene, item)]).to_string()
}

/// One input as the callback reads it.
fn describe(scene: &operandi_core::Scene, other: &Item, inverse: glam::DMat4) -> Value {
    let matrix = scene
        .world_matrix(other.id)
        .ok()
        .map(|world| rows(inverse * world));
    let mut input = json!({
        "id": other.id,
        "name": other.name,
        "kind": operandi_core::item_query::kind(other),
        "parent": other.parent,
        "visible": scene.shows(other),
        "matrix": matrix,
    });
    if let Some(data) = other.kit.as_deref() {
        input["kit_kind"] = json!(data.kind);
        input["values"] = kit_items::values_with_defaults(data);
    }
    if operandi_core::item_query::kind(other) == "mesh" {
        input["mesh_revision"] = json!(format!("{:016x}", other.mesh.stamp()));
    }
    input
}

/// Rows 0-2 the axes, row 3 the position, as `operandi.scene.snapshot`.
fn rows(m: glam::DMat4) -> Value {
    let c = m.to_cols_array_2d();
    json!([
        [c[0][0], c[0][1], c[0][2]],
        [c[1][0], c[1][1], c[1][2]],
        [c[2][0], c[2][1], c[2][2]],
        [c[3][0], c[3][1], c[3][2]]
    ])
}
