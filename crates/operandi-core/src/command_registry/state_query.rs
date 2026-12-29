//! What a tool works with, as JSON for scripts and kits (UIC-163,
//! docs/KITS.md): the open tool, the Action Center, the work plane,
//! Symmetry, the falloff's weights, the picked vertex maps and what a ray
//! hits. Each answer comes
//! from the code the tools themselves ask, and reading changes nothing.
use crate::active_task::ActiveTask;
use crate::kit_tool::{FaceFilter, WorldRay};
use crate::{ActionFrame, Editor, Falloff, Result, ShapeParameters, Tool};
use glam::{DMat3, DVec3};
use serde_json::{Map, Value, json};

/// The handler behind the registry entries: a query changes nothing.
pub fn run(_: &mut Editor, _: &str, _: &Map<String, Value>) -> Result<Option<crate::Command>> {
    Ok(None)
}

pub fn answer(e: &Editor, name: &str, a: &Map<String, Value>) -> Option<Result<String>> {
    let value = match name {
        "operandi.tool.query" => Ok(tool(e)),
        "operandi.actionCenter.query" => Ok(action_center(e)),
        "operandi.workPlane.query" => Ok(work_plane(e)),
        "operandi.symmetry.query" => Ok(symmetry(e)),
        "operandi.falloff.weights" => falloff_weights(e, a),
        "operandi.scene.raycast" => raycast(e, a),
        "operandi.vertexMap.query" => vertex_maps(e, a),
        _ => return None,
    };
    Some(value.map(|v| v.to_string()))
}

/// The open tool, or null. `values` are the ones its Properties show.
fn tool(e: &Editor) -> Value {
    let Some(task) = e.session.active_task() else {
        return Value::Null;
    };
    let (label, values) = open_tool(e, task);
    json!({
        "name": tool_name(task),
        "label": label,
        "preset": e.session.preset.as_ref().map(|p| p.row().id.clone()),
        "armed": e.is_armed(),
        "error": e.session.live.as_ref().and_then(|l| l.preview_error.as_deref()),
        "values": values,
        "falloffs": falloffs(e),
        "action_center": action_center(e),
        "symmetry": symmetry(e),
    })
}

/// The open tool's name and values, for telling when they change.
pub(crate) fn tool_and_values(e: &Editor) -> Option<(String, Value)> {
    let task = e.session.active_task()?;
    Some((tool_name(task), open_tool(e, task).1))
}

/// The tool's name in scripts. A live tool keeps the name its values are
/// remembered under, which stays the same when its label is reworded.
fn tool_name(task: ActiveTask) -> String {
    match task {
        ActiveTask::Live(tool) => crate::tool_memory::memory_name(tool),
        ActiveTask::Shape(kind) => kind.label().to_owned(),
        other => format!("{other:?}"),
    }
}

/// The tool's label and its values; null for a tool that keeps none.
fn open_tool(e: &Editor, task: ActiveTask) -> (&'static str, Value) {
    let s = &e.session;
    match task {
        ActiveTask::Live(tool) => (
            e.live_tool_label().unwrap_or(tool.label()),
            json!(s.live.as_ref().map(|l| &l.params)),
        ),
        ActiveTask::Cone => ("Cone", json!(s.cone.as_ref().map(|t| &t.requested))),
        ActiveTask::Ellipsoid => (
            "Ellipsoid",
            json!(s.ellipsoid.as_ref().map(|t| &t.requested)),
        ),
        ActiveTask::Shape(kind) => (
            kind.label(),
            s.shape
                .as_ref()
                .map_or(Value::Null, |t| shape_values(&t.requested)),
        ),
        ActiveTask::Spike => (
            "Spikey",
            json!({"strength": s.spike.as_ref().map(|t| t.requested)}),
        ),
        ActiveTask::Bridge => ("Bridge", json!(s.bridge.as_ref().map(|t| &t.requested))),
        ActiveTask::Reduction => (
            "Polygon Reduction",
            s.reduction.as_ref().map_or(Value::Null, |r| {
                json!({
                    "number": r.parameters.number,
                    "boundary_weight": r.parameters.boundary_weight,
                    "material_border_weight": r.parameters.material_border_weight,
                })
            }),
        ),
        ActiveTask::ChannelHaul => ("Channel Haul", Value::Null),
        ActiveTask::Pen => ("Pen", json!(s.pen_draft.as_ref().map(|p| p.options()))),
        ActiveTask::SolidSketch => (
            "Solid Sketch",
            json!(s.solid_sketch.as_ref().map(|k| k.options())),
        ),
    }
}

fn shape_values(p: &ShapeParameters) -> Value {
    match p {
        ShapeParameters::Torus(p) => json!(p),
        ShapeParameters::Capsule(p) => json!(p),
        ShapeParameters::Arc(p) => json!(p),
        ShapeParameters::Tube(p) => json!(p),
        ShapeParameters::Text(p) => json!(p),
        ShapeParameters::Teapot(p) => json!(p),
    }
}

/// The falloff stack in order, each with how it mixes with the ones
/// before it.
fn falloffs(e: &Editor) -> Vec<Value> {
    let first = e.spatial_falloff.map(|f| (f, e.spatial_falloff_mix));
    first
        .into_iter()
        .chain(e.added_falloffs.iter().copied())
        .map(|(falloff, mix)| json!({"type": falloff_type(&falloff), "mix": mix, "values": falloff_values(&falloff)}))
        .collect()
}

/// serde writes a falloff as `{"Radial": {...}}`, or the name alone when
/// it has no settings.
fn falloff_type(falloff: &Falloff) -> Option<String> {
    match json!(falloff) {
        Value::String(name) => Some(name),
        Value::Object(o) => o.into_iter().next().map(|(name, _)| name),
        _ => None,
    }
}

fn falloff_values(falloff: &Falloff) -> Value {
    match json!(falloff) {
        Value::Object(o) => o.into_iter().next().map_or(Value::Null, |(_, v)| v),
        _ => json!({}),
    }
}

/// The Action Center, and where it lands: the open transform tool's own
/// pivots, or the ones Move would start with on this selection.
fn action_center(e: &Editor) -> Value {
    let context = e.action_context;
    let mut out = json!({
        "name": context.named_mode().map(|m| m.name),
        "center_mode": context.centre_name(),
        "axis_mode": context.axis_name(),
        "center": null,
        "axes": null,
        "groups": [],
        "reason": null,
    });
    let resolved = match e.live_pivots() {
        Some(live) => live,
        None => {
            let scene = e.component_pivot_scene(&e.scene, Tool::Move);
            e.pivot_request(&scene, Tool::Move)
                .resolve()
                .map(std::sync::Arc::new)
        }
    };
    let resolved = match resolved {
        Ok(resolved) => resolved,
        Err(reason) => {
            out["reason"] = json!(reason);
            return out;
        }
    };
    out["center"] = json!(resolved.handle.center.to_array());
    out["axes"] = axes(resolved.handle.basis);
    let meshes = resolved
        .items
        .iter()
        .flat_map(|i| i.groups.iter().map(|g| frame(i.item, &g.frame)));
    let items = resolved
        .item_targets
        .iter()
        .map(|t| frame(t.item, &t.frame));
    out["groups"] = meshes.chain(items).collect();
    out
}

fn frame(item: u64, frame: &ActionFrame) -> Value {
    json!({
        "item": item,
        "center": frame.center.to_array(),
        "axes": axes(frame.basis),
    })
}

/// The X, Y and Z axes, each a world direction.
fn axes(basis: DMat3) -> Value {
    json!([
        basis.x_axis.to_array(),
        basis.y_axis.to_array(),
        basis.z_axis.to_array(),
    ])
}

/// The work plane. While it is automatic each view picks its own, so
/// there is no one frame to give.
fn work_plane(e: &Editor) -> Value {
    let plane = &e.scene.workplane;
    if !plane.fixed || !plane.is_valid() {
        return json!({"automatic": true, "center": null, "axes": null, "normal": null});
    }
    json!({
        "automatic": false,
        "center": plane.center.to_array(),
        "axes": axes(plane.frame()),
        "normal": plane.normal().to_array(),
    })
}

/// The Symmetry setting in effect: the plane is `normal · p = offset`.
fn symmetry(e: &Editor) -> Value {
    let s = e.active_symmetry();
    json!({
        "on": s.axis.is_some(),
        "axis": e.symmetry.axis.map(|a| ["x", "y", "z"].get(a).copied().unwrap_or("arbitrary")),
        "normal": s.normal().map(|n| n.to_array()),
        "offset": s.offset,
        "work_plane": s.work_plane,
        "topology": s.topology,
    })
}

/// A weight per point of a mesh; null with no falloff.
fn falloff_weights(e: &Editor, a: &Map<String, Value>) -> Result<Value> {
    let id = match a.get("item") {
        None | Some(Value::Null) => e
            .scene
            .active()
            .map(|i| i.id)
            .ok_or("No active mesh; give item:")?,
        Some(v) => item_id(e, v)?,
    };
    Ok(json!(e.falloff_weights(&e.scene, id)?))
}

/// The maps edits go to. Weight, morph and colour maps are picked by name
/// for every mesh; each mesh keeps its own UV map.
fn vertex_maps(e: &Editor, a: &Map<String, Value>) -> Result<Value> {
    let item = match a.get("item") {
        None | Some(Value::Null) => e.scene.active(),
        Some(v) => e.scene.item(item_id(e, v)?),
    };
    Ok(json!({
        "weight": e.selected_weight_map,
        "morphs": e.picked_morphs,
        "colors": e.picked_color_maps,
        "item": item.map(|i| i.id),
        "uv": item.and_then(|i| crate::uv_maps::current_map(&i.mesh)),
    }))
}

fn item_id(e: &Editor, v: &Value) -> Result<u64> {
    v.as_u64()
        .filter(|&id| e.scene.item(id).is_some())
        .ok_or_else(|| format!("No item {v}"))
}

/// The nearest visible polygon a world ray crosses, or null.
fn raycast(e: &Editor, a: &Map<String, Value>) -> Result<Value> {
    let point = |key: &str| -> Result<DVec3> {
        let v = a.get(key).ok_or_else(|| format!("Give {key}: [x, y, z]"))?;
        crate::command_exec::vec3(v).map_err(|error| format!("{key}: {error}"))
    };
    let distance = |key: &str, default: f64| -> Result<f64> {
        match a.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(v) => v
                .as_f64()
                .ok_or_else(|| format!("{key} takes a distance in metres")),
        }
    };
    let only: Option<Vec<u64>> = match a.get("items") {
        None | Some(Value::Null) => None,
        Some(Value::Array(ids)) => Some(ids.iter().map(|v| item_id(e, v)).collect::<Result<_>>()?),
        Some(_) => return Err("items takes a list of item ids".into()),
    };
    let direction = point("direction")?
        .try_normalize()
        .ok_or("direction has no length")?;
    let ray = WorldRay::new(
        point("origin")?,
        direction,
        distance("near", 0.)?,
        distance("far", f64::MAX)?,
    )
    .ok_or("near and far must be 0 or more, far not less than near")?;
    let filter = FaceFilter {
        only: only.as_deref(),
        selectable_only: false,
    };
    let hidden_faces = |item: &crate::Item| {
        crate::Protection::of(&item.mesh, &item.elements).map_or_else(Vec::new, |p| p.face_hidden)
    };
    let hit = crate::kit_tool::raycast(&e.scene, ray, filter, hidden_faces);
    Ok(hit.map_or(Value::Null, |hit| {
        json!({
            "item": hit.item,
            "face": hit.face,
            "distance": hit.distance,
            "position": (ray.origin() + ray.direction() * hit.distance).to_array(),
            "normal": hit.normal.to_array(),
        })
    }))
}
