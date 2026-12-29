//! `tool_run`'s `slice` parameters for Curve Slice, Primitive Slice,
//! Polygon Axis Slice (Dice) (test bridge request BRQ-10) and Loop Slice
//! (#2006). Each call starts
//! the tool's options from their Reset values (BRQ-01), not the last used,
//! and sets only what it is given. Units: metres, radians.
use glam::DVec3;
use operandi_core::command_exec::{as_u32, boolean, num, vec3};
use operandi_core::slice_solid::outline_problem;
use operandi_core::{
    AxisSlice, AxisSliceMode, CurveSlice, LoopSlice, LoopSliceMode, PathCutter, PrimitiveShape,
    PrimitiveSlice, ShapePlace, SliceAxis, SliceOperation, SliceParameters, Tool,
};
use serde_json::{Map, Value};

pub type Result<T> = std::result::Result<T, String>;

/// The cutter keys every path slice takes.
const CUTTER_KEYS: [&str; 9] = [
    "operation",
    "axis",
    "vector",
    "front_face_only",
    "material",
    "select_sliced_edges",
    "edge_set",
    "negative_depth",
    "positive_depth",
];
const CURVE_KEYS: [&str; 6] = [
    "points",
    "closed",
    "steps",
    "auto_steps",
    "smooth_angle",
    "plane_normal",
];
const PRIMITIVE_KEYS: [&str; 18] = [
    "shape",
    "center",
    "normal",
    "half_size",
    "radius",
    "sides",
    "corner_radius",
    "corner_segments",
    "exponent",
    "heading",
    "pitch",
    "bank",
    "flip_x",
    "flip_y",
    "clone_x",
    "clone_y",
    "gap",
    "center_clones",
];
const AXIS_KEYS: [&str; 4] = ["mode", "number", "size", "offset"];
const LOOP_KEYS: [&str; 15] = [
    "cap_sections",
    "count",
    "distances",
    "gap",
    "inset",
    "keep_quads",
    "mode",
    "positions",
    "preserve_curvature",
    "rings",
    "select_new",
    "slice_ngon",
    "slice_selected",
    "split",
    "tension",
];
/// Loop Slice's Count limits, as its panel field has them.
const LOOP_COUNT_MAX: usize = 100;

/// The keys `slice` takes for `tool`, for the schema and refusals.
pub fn keys(tool: Tool) -> Vec<&'static str> {
    match tool {
        Tool::CurveSlice => CURVE_KEYS.iter().chain(&CUTTER_KEYS).copied().collect(),
        Tool::PrimitiveSlice => PRIMITIVE_KEYS.iter().chain(&CUTTER_KEYS).copied().collect(),
        Tool::AxisSlice => AXIS_KEYS.to_vec(),
        Tool::LoopSlice => LOOP_KEYS.to_vec(),
        _ => Vec::new(),
    }
}

/// `slice`'s JSON schema (all four tools' keys; each tool refuses the
/// others').
pub fn schema() -> Value {
    let v3 = serde_json::json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3});
    let mut schema = serde_json::json!({"type": "object", "description": "Curve Slice, Primitive Slice, poly.julienne (Polygon Axis Slice, the Edit panel's Dice) and poly.loopSlice (Loop Slice) options; each call starts from the tool's Reset values. Cutter (Curve and Primitive Slice): operation (core, tunnel, stencil, slice, union, intersect, subtract, add; default slice), axis (x, y, z, custom, action; Curve default y, Primitive default action = the placed face's normal), vector [x, y, z] (custom axis), front_face_only, material (Stencil, and new polygons of union, intersect, subtract, add), select_sliced_edges, edge_set (not with union, intersect, subtract, add), negative_depth and positive_depth (metres; union, intersect, subtract and add make the outline a solid reaching negative_depth along the axis, default 0, and positive_depth against it, default 1). Curve Slice: points [[x, y, z], ...] (world, the curve passes through them), closed, steps (default 24), auto_steps, smooth_angle (radians), plane_normal [x, y, z] (the Action Axis; default Y). Primitive Slice: shape (rectangle, circle, ellipse), center [x, y, z] (world; required), normal [x, y, z] (the face the shape sits on; default Y), half_size [x, y] (metres, default 0.5), radius (circle), sides (circle/ellipse, default 24), corner_radius, corner_segments, exponent (rounded corners: 0 round, higher squarer), heading/pitch/bank (radians), flip_x, flip_y, clone_x, clone_y, gap [x, y], center_clones. poly.julienne: mode (number or size), number [x, y, z] (cuts per axis), size [x, y, z] (spacing, metres), offset [x, y, z] (metres). poly.loopSlice cuts several loops across each edge ring at once: rings [[a, b], ...] (one edge per ring, point indices of the active mesh; default the selection's rings: selected edges, or the rings through selected polygons), count (1-100 evenly spaced loops, default 1), positions [t, ...] (each loop's place across the ring, 0-1; instead of count), mode (free, uniform, symmetry; default free), distances [[d, from_end], ...] (metres along each ring edge instead of positions), slice_selected, keep_quads, slice_ngon, preserve_curvature, tension (1 = 100 %), select_new (default true), inset (metres, positive digs a groove), split, gap (metres), cap_sections.",
        "properties": {
            "operation": {"type": "string"}, "axis": {"type": "string"}, "vector": v3,
            "front_face_only": {"type": "boolean"}, "material": {"type": "string"},
            "select_sliced_edges": {"type": "boolean"}, "edge_set": {"type": "string"},
            "points": {"type": "array", "items": v3}, "closed": {"type": "boolean"},
            "steps": {"type": "integer"}, "auto_steps": {"type": "boolean"},
            "smooth_angle": {"type": "number"}, "plane_normal": v3,
            "shape": {"enum": ["rectangle", "circle", "ellipse"]}, "center": v3, "normal": v3,
            "half_size": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
            "radius": {"type": "number"}, "sides": {"type": "integer"},
            "corner_radius": {"type": "number"}, "corner_segments": {"type": "integer"},
            "heading": {"type": "number"}, "pitch": {"type": "number"}, "bank": {"type": "number"},
            "flip_x": {"type": "boolean"}, "flip_y": {"type": "boolean"},
            "clone_x": {"type": "integer"}, "clone_y": {"type": "integer"},
            "gap": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
            "center_clones": {"type": "boolean"},
            "mode": {"enum": ["number", "size", "free", "uniform", "symmetry"]}, "number": {"type": "array", "items": {"type": "integer"}, "minItems": 3, "maxItems": 3},
            "size": v3, "offset": v3
        }, "additionalProperties": false});
    // The solids' keys and Loop Slice's join in here: one json! for all of them passes
    // the macro's recursion limit.
    if let Some(Value::Object(properties)) = schema.get_mut("properties") {
        for key in ["negative_depth", "positive_depth"] {
            properties.insert(key.into(), serde_json::json!({"type": "number"}));
        }
        let exponent = serde_json::json!({"type": "number", "minimum": 0});
        properties.insert("exponent".into(), exponent);
        properties.extend(loop_schema());
    }
    schema
}

/// Loop Slice's `slice` keys for the schema.
fn loop_schema() -> Map<String, Value> {
    let flag = serde_json::json!({"type": "boolean"});
    let number = serde_json::json!({"type": "number"});
    let mut keys = Map::new();
    keys.insert("rings".into(), serde_json::json!({"type": "array", "items": {"type": "array", "items": {"type": "integer"}, "minItems": 2, "maxItems": 2}}));
    keys.insert(
        "count".into(),
        serde_json::json!({"type": "integer", "minimum": 1, "maximum": LOOP_COUNT_MAX}),
    );
    keys.insert("positions".into(), serde_json::json!({"type": "array", "items": {"type": "number"}, "minItems": 1, "maxItems": LOOP_COUNT_MAX}));
    keys.insert("distances".into(), serde_json::json!({"type": "array", "items": {"type": "array", "minItems": 2, "maxItems": 2}}));
    for key in ["tension", "inset", "gap"] {
        keys.insert(key.into(), number.clone());
    }
    for key in [
        "slice_selected",
        "keep_quads",
        "slice_ngon",
        "preserve_curvature",
        "select_new",
        "split",
        "cap_sections",
    ] {
        keys.insert(key.into(), flag.clone());
    }
    keys
}

fn text(v: &Value, key: &str) -> Result<String> {
    v.as_str()
        .map(str::to_ascii_lowercase)
        .ok_or(format!("slice {key} is a name"))
}

fn pair(v: &Value, key: &str) -> Result<(f64, f64)> {
    match v.as_array().map(Vec::as_slice) {
        Some([x, y]) => Ok((num(x)?, num(y)?)),
        _ => Err(format!("slice {key} is [x, y]")),
    }
}

/// Sets the slice options `tool` reads from `given`, over Reset values.
pub fn apply(tool: Tool, p: &mut SliceParameters, given: &Value) -> Result<()> {
    let given = given.as_object().ok_or("slice is an object")?;
    let takes = keys(tool);
    if takes.is_empty() {
        return Err(format!("{} takes no slice options", tool.label()));
    }
    if let Some(k) = given.keys().find(|k| !takes.contains(&k.as_str())) {
        return Err(format!(
            "{} has no slice option \"{k}\"; it takes {}",
            tool.label(),
            takes.join(", ")
        ));
    }
    match tool {
        Tool::CurveSlice => {
            let mut o = CurveSlice::default();
            cutter(&mut o.cutter, given)?;
            for (key, v) in given {
                match key.as_str() {
                    "points" => {
                        o.points = v
                            .as_array()
                            .ok_or("slice points is a list of [x, y, z]")?
                            .iter()
                            .map(vec3)
                            .collect::<Result<_>>()?
                    }
                    "closed" => o.closed = boolean(v)?,
                    "steps" => o.steps = as_u32(v)?.max(1),
                    "auto_steps" => o.auto_steps = boolean(v)?,
                    "smooth_angle" => o.smooth_angle = num(v)?.to_degrees(),
                    "plane_normal" => o.plane_normal = vec3(v)?,
                    _ => {}
                }
            }
            if o.points.len() < 2 {
                return Err("Curve Slice needs at least two points".into());
            }
            if let Some(why) = outline_problem(&o.cutter, o.paths(), o.plane_normal) {
                return Err(why.into());
            }
            *p.curve_slice = o;
        }
        Tool::PrimitiveSlice => {
            let mut o = PrimitiveSlice::default();
            cutter(&mut o.cutter, given)?;
            let mut center = None;
            let mut normal = DVec3::Y;
            for (key, v) in given {
                match key.as_str() {
                    "shape" => {
                        o.shape = match text(v, key)?.as_str() {
                            "rectangle" => PrimitiveShape::Rectangle,
                            "circle" => PrimitiveShape::Circle,
                            "ellipse" => PrimitiveShape::Ellipse,
                            _ => return Err("slice shape is rectangle, circle or ellipse".into()),
                        }
                    }
                    "center" => center = Some(vec3(v)?),
                    "normal" => normal = vec3(v)?,
                    "half_size" => (o.half_x, o.half_y) = pair(v, key)?,
                    "radius" => o.radius = num(v)?,
                    "sides" => o.sides = as_u32(v)?,
                    "corner_radius" => o.corner_radius = num(v)?,
                    "corner_segments" => o.corner_segments = as_u32(v)?,
                    "exponent" => {
                        o.exponent = num(v)?;
                        if o.exponent < 0. {
                            return Err("slice exponent is 0 or more".into());
                        }
                    }
                    // Radians here; the tool keeps degrees.
                    "heading" => o.heading = num(v)?.to_degrees(),
                    "pitch" => o.pitch = num(v)?.to_degrees(),
                    "bank" => o.bank = num(v)?.to_degrees(),
                    "flip_x" => o.flip_x = boolean(v)?,
                    "flip_y" => o.flip_y = boolean(v)?,
                    "clone_x" => o.clone_x = as_u32(v)?.max(1),
                    "clone_y" => o.clone_y = as_u32(v)?.max(1),
                    "gap" => (o.gap_x, o.gap_y) = pair(v, key)?,
                    "center_clones" => o.center_clones = boolean(v)?,
                    _ => {}
                }
            }
            let center = center.ok_or("Primitive Slice needs a center")?;
            o.place = Some(ShapePlace::on(center, normal));
            // The bridge cuts at once: no Lazy Apply drag is held.
            o.held = false;
            if let Some(why) = outline_problem(&o.cutter, o.paths(), normal) {
                return Err(why.into());
            }
            *p.primitive_slice = o;
        }
        Tool::AxisSlice => {
            let mut o = AxisSlice::default();
            for (key, v) in given {
                match key.as_str() {
                    "mode" => {
                        o.mode = match text(v, key)?.as_str() {
                            "number" => AxisSliceMode::Number,
                            "size" => AxisSliceMode::Size,
                            _ => return Err("slice mode is number or size".into()),
                        }
                    }
                    "number" => {
                        let n = v
                            .as_array()
                            .filter(|a| a.len() == 3)
                            .ok_or("slice number is [x, y, z]")?;
                        o.number = [as_u32(&n[0])?, as_u32(&n[1])?, as_u32(&n[2])?];
                    }
                    "size" => o.size = vec3(v)?,
                    "offset" => o.offset = vec3(v)?,
                    _ => {}
                }
            }
            // A scripted call runs the tool, as a viewport click does
            // (#1694, AXR-07).
            o.started = true;
            *p.axis_slice = o;
        }
        Tool::LoopSlice => p.loop_slice = loop_slice(&p.loop_slice.rings, given)?,
        _ => unreachable!("keys() is empty for other tools"),
    }
    Ok(())
}

/// Loop Slice's options over its Reset values. Without `rings` it keeps
/// `selected`, the rings the tool took from the selection when it started.
fn loop_slice(selected: &[(u32, u32)], given: &Map<String, Value>) -> Result<LoopSlice> {
    let mut o = LoopSlice {
        rings: selected.to_vec(),
        ..LoopSlice::default()
    };
    for (key, v) in given {
        match key.as_str() {
            "rings" => o.rings = loop_rings(v)?,
            "mode" => {
                o.mode = match text(v, key)?.as_str() {
                    "free" => LoopSliceMode::Free,
                    "uniform" => LoopSliceMode::Uniform,
                    "symmetry" => LoopSliceMode::Symmetry,
                    _ => return Err("slice mode is free, uniform or symmetry".into()),
                }
            }
            "distances" => o.distances = loop_distances(v)?,
            "slice_selected" => o.slice_selected = boolean(v)?,
            "keep_quads" => o.keep_quads = boolean(v)?,
            "slice_ngon" => o.slice_ngon = boolean(v)?,
            "preserve_curvature" => o.preserve_curvature = boolean(v)?,
            "tension" => o.tension = num(v)?,
            "select_new" => o.select_new = boolean(v)?,
            "inset" => o.inset = num(v)?,
            "split" => o.split = boolean(v)?,
            "gap" => o.gap = num(v)?,
            "cap_sections" => o.cap_sections = boolean(v)?,
            // Count and positions are set below, after Mode.
            _ => {}
        }
    }
    match (given.get("count"), given.get("positions")) {
        (Some(_), Some(_)) => return Err("slice takes count or positions, not both".into()),
        (Some(n), None) => {
            let n = as_u32(n)? as usize;
            if !(1..=LOOP_COUNT_MAX).contains(&n) {
                return Err("slice count must be 1 to 100".into());
            }
            o.set_count(n);
        }
        (None, Some(list)) => o.positions = loop_positions(list)?,
        (None, None) => {}
    }
    // Mode spaces (Uniform) or mirrors (Symmetry) the slices as the panel
    // does when it changes.
    o.normalize(0);
    if o.rings.is_empty() {
        return Err(
            "Loop Slice needs a ring: select edges or polygons, or give slice rings".into(),
        );
    }
    Ok(o)
}

/// `rings`: one edge `[a, b]` per ring.
fn loop_rings(v: &Value) -> Result<Vec<(u32, u32)>> {
    let list = v
        .as_array()
        .ok_or("slice rings is a list of [a, b] edges")?;
    list.iter()
        .map(|e| match e.as_array().map(Vec::as_slice) {
            Some([a, b]) if a != b => Ok((as_u32(a)?, as_u32(b)?)),
            _ => Err("slice rings is a list of [a, b] edges".into()),
        })
        .collect()
}

/// `positions`: each slice's place across the ring, inside 0..1.
fn loop_positions(v: &Value) -> Result<Vec<f64>> {
    let list = v.as_array().ok_or("slice positions is a list of numbers")?;
    if list.is_empty() || list.len() > LOOP_COUNT_MAX {
        return Err("slice positions takes 1 to 100 numbers".into());
    }
    list.iter()
        .map(|t| {
            let t = num(t)?;
            if t > 0. && t < 1. {
                Ok(t)
            } else {
                Err("slice positions are between 0 and 1".into())
            }
        })
        .collect()
}

/// `distances`: `[d, from_end]` pairs, metres along each ring edge.
fn loop_distances(v: &Value) -> Result<Vec<(f64, bool)>> {
    let list = v
        .as_array()
        .ok_or("slice distances is a list of [d, from_end]")?;
    list.iter()
        .map(|d| match d.as_array().map(Vec::as_slice) {
            Some([d, from_end]) => {
                let d = num(d)?;
                if d.is_finite() && d >= 0. {
                    Ok((d, boolean(from_end)?))
                } else {
                    Err("slice distances are zero or more metres".into())
                }
            }
            _ => Err("slice distances is a list of [d, from_end]".into()),
        })
        .collect()
}

/// The shared cutter options.
fn cutter(c: &mut PathCutter, given: &Map<String, Value>) -> Result<()> {
    for (key, v) in given {
        match key.as_str() {
            "operation" => {
                let name = text(v, key)?;
                c.operation = SliceOperation::ALL
                    .into_iter()
                    .find(|o| o.label().eq_ignore_ascii_case(&name))
                    .ok_or("slice operation is core, tunnel, stencil, slice, union, intersect, subtract or add")?;
            }
            "axis" => {
                c.axis = match text(v, key)?.as_str() {
                    "x" => SliceAxis::X,
                    "y" => SliceAxis::Y,
                    "z" => SliceAxis::Z,
                    "custom" => SliceAxis::Custom,
                    "action" | "actionaxis" | "action axis" => SliceAxis::ActionAxis,
                    _ => return Err("slice axis is x, y, z, custom or action".into()),
                }
            }
            "vector" => c.vector = vec3(v)?,
            "front_face_only" => c.front_face_only = boolean(v)?,
            "material" => c.material = v.as_str().ok_or("slice material is a name")?.into(),
            "select_sliced_edges" => c.select_sliced_edges = boolean(v)?,
            "negative_depth" => c.negative_depth = num(v)?,
            "positive_depth" => c.positive_depth = num(v)?,
            "edge_set" => c.edge_set = v.as_str().ok_or("slice edge_set is a name")?.into(),
            _ => {}
        }
    }
    Ok(())
}
