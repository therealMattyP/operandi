//! `operandi.selection.query` (UIC-163): what is selected, as JSON, for
//! scripts and kits (docs/KITS.md). It reads what the person sees: every
//! active mesh's own components, the tag mode, and components picked on a
//! Mesh Stack's result, which number that result and not the mesh.
use crate::meshops::mesh_stack_selection::{StackLevel, StackSelection};
use crate::polygon_tags::PolygonTagKind;
use crate::{Mode, Selection};
use serde_json::{Map, Value, json};

/// The handler behind the registry entry: a query changes nothing.
pub fn run(
    _: &mut crate::Editor,
    _: &str,
    _: &Map<String, Value>,
) -> Result<Option<crate::Command>, String> {
    Ok(None)
}

/// `operandi.selection.query [item:<id>]`.
pub fn answer(
    e: &crate::Editor,
    name: &str,
    a: &Map<String, Value>,
) -> Option<Result<String, String>> {
    if name != "operandi.selection.query" {
        return None;
    }
    let item = match a.get("item") {
        None | Some(Value::Null) => None,
        Some(v) => match v.as_u64().filter(|&id| e.scene.item(id).is_some()) {
            Some(id) => Some(id),
            None => return Some(Err(format!("No item {v}"))),
        },
    };
    Some(Ok(selection(&e.scene, item).to_string()))
}

/// The whole selection, or with `item` that mesh's own lists.
fn selection(scene: &crate::Scene, item: Option<u64>) -> Value {
    let s = &scene.selection;
    let mesh = item.or(s.item);
    let mut out = components(s, mesh);
    out["mode"] = json!(mode_name(s.mode));
    out["tag_mode"] = json!(s.tag.as_ref().map(|t| tag_name(t.kind)));
    out["item"] = json!(mesh);
    out["items"] = json!(scene.selected_items());
    out["on_stack"] = json!(
        s.on_stack
            .as_deref()
            .filter(|on| Some(on.item) == mesh)
            .map(on_stack)
    );
    if item.is_none() {
        out["meshes"] = scene
            .active_meshes()
            .into_iter()
            .map(|id| {
                let mut mesh = components(s, Some(id));
                mesh["item"] = json!(id);
                mesh
            })
            .collect();
    }
    out
}

fn components(s: &Selection, mesh: Option<u64>) -> Value {
    match mesh {
        Some(id) => json!({
            "vertices": s.vertices_of(id),
            "edges": s.edges_of(id),
            "faces": s.faces_of(id),
        }),
        None => json!({"vertices": [], "edges": [], "faces": []}),
    }
}

/// Components picked on a stack's geometry: `level` is "top" (the whole
/// stack's result), "base", or the id of the operation whose result they
/// number.
fn on_stack(s: &StackSelection) -> Value {
    json!({
        "level": match s.level {
            StackLevel::Top => json!("top"),
            StackLevel::Base => json!("base"),
            StackLevel::Op(id) => json!(id),
        },
        "vertices": &s.vertices,
        "edges": &s.edges,
        "faces": &s.faces,
    })
}

/// The mode's word, as the bridge's `select` takes it.
pub fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Vertex => "vertex",
        Mode::Edge => "edge",
        Mode::Polygon => "polygon",
        Mode::Item => "item",
        Mode::Center => "center",
        Mode::Pivot => "pivot",
    }
}

fn tag_name(kind: PolygonTagKind) -> &'static str {
    match kind {
        PolygonTagKind::Material => "material",
        PolygonTagKind::Part => "part",
        PolygonTagKind::SmoothingGroup => "smoothing_group",
        PolygonTagKind::SelectionSet => "selection_set",
    }
}
