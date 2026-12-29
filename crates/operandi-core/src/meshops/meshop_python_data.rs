//! What a Python Mesh Op script sees besides points and polygons, and how
//! what it hands back lands on the mesh (meshop_python.rs): vertex maps
//! (weights, colours, UVs, morphs), edge weights (subdivision creases),
//! polygon parts and kinds, the op's selection, its falloff weights and
//! its input items.
//!
//! Everything travels as one JSON object (`extra`), the same on the way
//! in and out:
//!
//! - `weights`: {map: {point: w}}; `colors`: {map: {point: [r, g, b, a]}};
//!   `morphs`: {map: {point: [dx, dy, dz]}}
//! - `uvs`: {map: [per polygon: [per corner: [u, v] or null] or null]}
//! - `creases`: [[a, b, weight], ...]
//! - `parts`: [per polygon: name or null]
//! - `kinds`: [per polygon: "face", "subdiv", "catmull_clark", "patch",
//!   "line", "curve", "bspline", "bezier", the line kinds with "closed_"]
//! - `rotations`, `scales`: {point: [x, y, z]}, the replica maps a
//!   Replicator reads from a point cloud (rotation as XYZ angles in
//!   radians, as item rotations); {} when the mesh has none
//! - `members`: {point: index}, which of a Replicator's variants (or its
//!   prototype group's members) the copy on that point shows; {} when the
//!   mesh has none
//! - in only: `selected` (polygon indices, or null for the whole mesh),
//!   `falloff` (a weight per point, or null), `inputs` ([{item, name,
//!   points, polygons, materials} plus the maps above] in this item's
//!   space).
//!
//! On the way back a map the script left as it was keeps the input's own
//! data untouched (identities, records); one it changed replaces the
//! input's map of that kind and name; one it dropped is removed.
use crate::duplication::replicator::{MEMBER_MAP, ROTATION_MAP, SCALE_MAP};
use crate::meshop_types::OpContext;
use crate::{CurveKind, Mesh, MeshCrease, PolygonRepresentation, Result, TypedMap};
use glam::{DVec2, DVec3, DVec4};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// A polygon kind's script name.
pub fn kind_name(r: &PolygonRepresentation) -> String {
    match r {
        PolygonRepresentation::Face => "face".into(),
        PolygonRepresentation::Subdivs => "subdiv".into(),
        PolygonRepresentation::CatmullClark => "catmull_clark".into(),
        PolygonRepresentation::Patch => "patch".into(),
        PolygonRepresentation::Polyline { closed, curve } => {
            let base = match curve {
                CurveKind::Line => "line",
                CurveKind::Curve { .. } => "curve",
                CurveKind::BSpline => "bspline",
                CurveKind::Bezier => "bezier",
            };
            if *closed {
                format!("closed_{base}")
            } else {
                base.into()
            }
        }
    }
}

/// The kinds, for errors and help.
pub const KIND_NAMES: &str = "face, subdiv, catmull_clark, patch, line, curve, bspline or bezier; the line kinds also as closed_...";

/// The kind a script name means, `mesh_get`'s own spellings
/// (`subdivision`, `catmullClark`, `polyline`) included.
pub fn kind_from_name(name: &str) -> Option<PolygonRepresentation> {
    let (closed, base) = match name.strip_prefix("closed_") {
        Some(b) => (true, b),
        None => (false, name),
    };
    let curve = match base {
        "face" | "subdiv" | "subdivision" | "catmull_clark" | "catmullClark" | "patch"
            if closed =>
        {
            return None;
        }
        "face" => return Some(PolygonRepresentation::Face),
        "subdiv" | "subdivision" => return Some(PolygonRepresentation::Subdivs),
        "catmull_clark" | "catmullClark" => return Some(PolygonRepresentation::CatmullClark),
        "patch" => return Some(PolygonRepresentation::Patch),
        "line" | "polyline" => CurveKind::Line,
        "curve" => CurveKind::Curve {
            start_control: false,
            end_control: false,
        },
        "bspline" => CurveKind::BSpline,
        "bezier" => CurveKind::Bezier,
        _ => return None,
    };
    Some(PolygonRepresentation::Polyline { closed, curve })
}

fn kinds_json(m: &Mesh) -> Value {
    let reps = &m.attributes.representations;
    json!(
        (0..m.faces.len())
            .map(|f| kind_name(reps.get(f).unwrap_or(&PolygonRepresentation::Face)))
            .collect::<Vec<_>>()
    )
}

fn sparse<T>(maps: &BTreeMap<String, BTreeMap<u32, T>>, value: impl Fn(&T) -> Value) -> Value {
    Value::Object(
        maps.iter()
            .map(|(name, m)| {
                let points: Map<String, Value> =
                    m.iter().map(|(p, v)| (p.to_string(), value(v))).collect();
                (name.clone(), Value::Object(points))
            })
            .collect(),
    )
}

/// The maps of `m` as the script sees them.
pub(crate) fn maps_json(m: &Mesh) -> Map<String, Value> {
    let a = &m.attributes;
    let mut out = Map::new();
    out.insert("weights".into(), sparse(&a.point_weights, |w| json!(w)));
    out.insert(
        "colors".into(),
        sparse(&a.point_colors, |c| json!([c.x, c.y, c.z, c.w])),
    );
    out.insert(
        "morphs".into(),
        sparse(&a.relative_morphs, |d| json!([d.x, d.y, d.z])),
    );
    out.insert(
        "uvs".into(),
        Value::Object(
            m.uv_maps
                .iter()
                .map(|(name, polys)| {
                    let polys: Vec<Value> = (0..m.faces.len())
                        .map(|f| match polys.get(f) {
                            Some(corners) if corners.iter().any(Option::is_some) => json!(
                                corners
                                    .iter()
                                    .map(|c| c.map(|uv| json!([uv.x, uv.y])))
                                    .collect::<Vec<_>>()
                            ),
                            _ => Value::Null,
                        })
                        .collect();
                    (name.clone(), json!(polys))
                })
                .collect(),
        ),
    );
    out.insert(
        "creases".into(),
        json!(
            a.creases
                .iter()
                .map(|c| json!([c.a.min(c.b), c.a.max(c.b), c.weight]))
                .collect::<Vec<_>>()
        ),
    );
    out.insert(
        "parts".into(),
        json!(m.faces.iter().map(|f| f.part).collect::<Vec<_>>()),
    );
    out.insert("kinds".into(), kinds_json(m));
    out.insert("rotations".into(), replica_json(m, ROTATION_MAP));
    out.insert("scales".into(), replica_json(m, SCALE_MAP));
    out.insert("members".into(), members_json(m));
    out
}

/// The member map (one whole number per point) as {point: index}; {}
/// when the mesh has none.
fn members_json(m: &Mesh) -> Value {
    let Some(t) = m.attributes.typed_maps.get(MEMBER_MAP) else {
        return json!({});
    };
    Value::Object(
        t.points
            .iter()
            .filter_map(|(p, v)| {
                let i = *v.first()?;
                (i.is_finite() && i >= 0.).then(|| (p.to_string(), json!(i as u64)))
            })
            .collect(),
    )
}

/// A replica map (three numbers per point) as {point: [x, y, z]}; {} when
/// the mesh has no such map.
fn replica_json(m: &Mesh, map: &str) -> Value {
    let Some(t) = m.attributes.typed_maps.get(map) else {
        return json!({});
    };
    Value::Object(
        t.points
            .iter()
            .filter(|(_, v)| v.len() == 3)
            .map(|(p, v)| (p.to_string(), json!(v)))
            .collect(),
    )
}

/// A mesh as an input item's entry: its points, polygons and materials,
/// and the same maps the op's own mesh carries (parts, kinds, UVs, point
/// maps, creases), so a script can copy a whole input.
fn input_json(item: u64, name: &str, m: &Mesh) -> Value {
    let mut out = maps_json(m);
    out.insert("item".into(), json!(item));
    out.insert("name".into(), json!(name));
    out.insert(
        "points".into(),
        json!(
            m.vertices
                .iter()
                .map(|p| [p.x, p.y, p.z])
                .collect::<Vec<_>>()
        ),
    );
    out.insert(
        "polygons".into(),
        json!(
            m.faces
                .iter()
                .map(|f| f.vertices.clone())
                .collect::<Vec<_>>()
        ),
    );
    out.insert(
        "materials".into(),
        json!(m.faces.iter().map(|f| f.material).collect::<Vec<_>>()),
    );
    Value::Object(out)
}

/// Everything besides points and polygons the script gets. Input items
/// that didn't resolve are left out with a note on the op's row.
pub fn input_extra(ctx: &OpContext) -> Value {
    let mut out = maps_json(ctx.input);
    out.insert(
        "selected".into(),
        ctx.selection.map_or(Value::Null, |s| json!(s)),
    );
    out.insert(
        "falloff".into(),
        ctx.point_weights().map_or(Value::Null, |w| json!(w)),
    );
    let mut inputs = Vec::new();
    for l in ctx.links {
        match &l.source {
            Ok(s) => {
                let mut one = input_json(s.item, &s.name, &s.local_mesh());
                one["particles"] = crate::meshops::meshop_python_particles::particles_json(s);
                inputs.push(one);
            }
            Err(why) => ctx.note(crate::meshop_types::OpNote {
                item: l.item,
                text: format!("Input {} left out: {why}", l.item),
                problem: true,
            }),
        }
    }
    out.insert("inputs".into(), json!(inputs));
    Value::Object(out)
}

// ---- back onto the mesh ----

fn index(v: &str, count: usize, what: &str, map: &str) -> Result<u32> {
    let i: u32 = v
        .parse()
        .map_err(|_| format!("{what} map “{map}”: “{v}” isn't a point index"))?;
    if i as usize >= count {
        return Err(format!(
            "{what} map “{map}” names point {i}, but there are only {count} points"
        ));
    }
    Ok(i)
}

fn numbers<const N: usize>(v: &Value, what: &str, map: &str) -> Result<[f64; N]> {
    let bad = || format!("{what} map “{map}”: {v} isn't {N} numbers");
    let list = v.as_array().filter(|a| a.len() == N).ok_or_else(bad)?;
    let mut out = [0.0; N];
    for (o, x) in out.iter_mut().zip(list) {
        *o = x.as_f64().filter(|x| x.is_finite()).ok_or_else(bad)?;
    }
    Ok(out)
}

fn sparse_back<T>(
    v: &Value,
    count: usize,
    what: &str,
    value: impl Fn(&Value, &str) -> Result<T>,
) -> Result<BTreeMap<String, BTreeMap<u32, T>>> {
    let maps = v
        .as_object()
        .ok_or_else(|| format!("{what} maps are a dict of name: {{point: value}}"))?;
    let mut out = BTreeMap::new();
    for (name, points) in maps {
        let points = points
            .as_object()
            .ok_or_else(|| format!("{what} map “{name}” is a dict of point: value"))?;
        let mut m = BTreeMap::new();
        for (p, x) in points {
            m.insert(index(p, count, what, name)?, value(x, name)?);
        }
        out.insert(name.clone(), m);
    }
    Ok(out)
}

/// Puts what the script handed back in `extra` onto `out`. `input` is
/// the mesh the script got; `same` says `out` keeps its polygons, so maps
/// the script left as they were keep the input's own data.
pub fn apply_extra(input: &Mesh, out: &mut Mesh, extra: &Value, same: bool) -> Result<()> {
    let Some(extra) = extra.as_object() else {
        return Ok(());
    };
    let before = maps_json(input);
    let points = out.vertices.len();
    let faces = out.faces.len();
    // Unchanged on a mesh with the same polygons: nothing to do.
    let changed = |key: &str| -> Option<&Value> {
        let v = extra.get(key).filter(|v| !v.is_null())?;
        (!same || before.get(key) != Some(v)).then_some(v)
    };
    let mut a = (*out.attributes).clone();
    if let Some(v) = changed("weights") {
        a.point_weights = sparse_back(v, points, "weight", |x, map| {
            x.as_f64()
                .filter(|x| x.is_finite())
                .ok_or_else(|| format!("weight map “{map}”: {x} isn't a number"))
        })?;
    }
    if let Some(v) = changed("colors") {
        a.point_colors = sparse_back(v, points, "color", |x, map| {
            // (r, g, b) or (r, g, b, a).
            let x = match x.as_array() {
                Some(c) if c.len() == 3 => json!([c[0], c[1], c[2], 1.0]),
                _ => x.clone(),
            };
            Ok(DVec4::from_array(numbers::<4>(&x, "color", map)?))
        })?;
    }
    if let Some(v) = changed("morphs") {
        a.relative_morphs = sparse_back(v, points, "morph", |x, map| {
            Ok(DVec3::from_array(numbers::<3>(x, "morph", map)?))
        })?;
    }
    if let Some(v) = changed("creases") {
        let list = v.as_array().ok_or("creases are a list of (a, b, weight)")?;
        let mut creases = Vec::new();
        for c in list {
            let [p, q, w] = numbers::<3>(c, "crease", "creases")?;
            let (p, q) = (p as u32, q as u32);
            if p as usize >= points || q as usize >= points || p == q {
                return Err(format!(
                    "crease ({p}, {q}) doesn't name an edge of {points} points"
                ));
            }
            creases.push(MeshCrease {
                a: p.min(q),
                b: p.max(q),
                weight: w,
            });
        }
        a.creases = creases;
    }
    if let Some(v) = changed("kinds") {
        let list = v.as_array().ok_or("kinds is a list, one per polygon")?;
        let old = &input.attributes.representations;
        let mut reps = Vec::with_capacity(faces);
        for f in 0..faces {
            let name = list.get(f).and_then(Value::as_str).unwrap_or("face");
            let r = match old.get(f) {
                // Same polygon, same kind: keep its details (curve controls).
                Some(r) if same && kind_name(r) == name => *r,
                _ => kind_from_name(name).ok_or_else(|| {
                    format!("polygon {f}: “{name}” isn't a polygon kind (use {KIND_NAMES})")
                })?,
            };
            reps.push(r);
        }
        if reps.iter().all(|r| *r == PolygonRepresentation::Face) {
            reps.clear();
        }
        a.representations = reps;
    }
    if let Some(v) = changed("uvs") {
        let maps = v
            .as_object()
            .ok_or("uvs are a dict of name: per-polygon corner lists")?;
        let mut uv_maps = BTreeMap::new();
        for (name, polys) in maps {
            let polys = polys
                .as_array()
                .ok_or_else(|| format!("UV map “{name}” is a list, one entry per polygon"))?;
            let mut out_polys = Vec::with_capacity(faces);
            for f in 0..faces {
                let corners = out.faces[f].vertices.len();
                let entry = polys.get(f).filter(|v| !v.is_null());
                let list = match entry {
                    None => vec![None; corners],
                    Some(e) => {
                        let e = e.as_array().filter(|e| e.len() == corners).ok_or_else(|| {
                            format!("UV map “{name}”, polygon {f}: give one (u, v) per corner ({corners})")
                        })?;
                        e.iter()
                            .map(|c| {
                                if c.is_null() {
                                    Ok(None)
                                } else {
                                    numbers::<2>(c, "UV", name).map(|[u, v]| Some(DVec2::new(u, v)))
                                }
                            })
                            .collect::<Result<Vec<_>>>()?
                    }
                };
                out_polys.push(list);
            }
            // A map the script didn't touch keeps its records.
            let kept = same && input.uv_maps.get(name) == Some(&out_polys);
            if !kept {
                a.uv_records.remove(name);
            }
            uv_maps.insert(name.clone(), out_polys);
        }
        a.uv_records.retain(|n, _| uv_maps.contains_key(n));
        if a.current_uv_map
            .as_ref()
            .is_some_and(|c| !uv_maps.contains_key(c))
        {
            a.current_uv_map = None;
        }
        out.uv_maps = crate::Shared::new(uv_maps);
    }
    for (key, map) in [("rotations", ROTATION_MAP), ("scales", SCALE_MAP)] {
        if let Some(v) = changed(key) {
            replica_back(&mut a.typed_maps, v, points, map)?;
        }
    }
    if let Some(v) = changed("members") {
        members_back(&mut a.typed_maps, v, points)?;
    }
    if let Some(v) = changed("parts") {
        let list = v.as_array().ok_or("parts is a list, one per polygon")?;
        for (f, face) in out.faces.iter_mut().enumerate() {
            face.part = list
                .get(f)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(Into::into);
        }
    }
    out.attributes = crate::Shared::new(a);
    Ok(())
}

/// Writes a script's {point: index} member map back as the typed map
/// the Replicator's Point Map pick reads; an empty dict removes it.
fn members_back(maps: &mut BTreeMap<String, TypedMap>, v: &Value, count: usize) -> Result<()> {
    let points = v.as_object().ok_or("members are a dict of point: index")?;
    if points.is_empty() {
        maps.remove(MEMBER_MAP);
        return Ok(());
    }
    let mut values = BTreeMap::new();
    for (p, x) in points {
        let i = x
            .as_u64()
            .ok_or_else(|| format!("member of point {p}: {x} isn't a whole number from 0 up"))?;
        values.insert(index(p, count, "member", MEMBER_MAP)?, vec![i as f64]);
    }
    maps.insert(
        MEMBER_MAP.into(),
        TypedMap {
            kind: "weight1".into(),
            dimension: 1,
            zero_default: false,
            points: values,
            corners: Vec::new(),
        },
    );
    Ok(())
}

/// Writes a script's {point: [x, y, z]} replica map back as the typed
/// map the Replicator reads; an empty dict removes the map.
fn replica_back(
    maps: &mut BTreeMap<String, TypedMap>,
    v: &Value,
    count: usize,
    map: &str,
) -> Result<()> {
    let what = if map == ROTATION_MAP {
        "rotation"
    } else {
        "scale"
    };
    let points = v
        .as_object()
        .ok_or_else(|| format!("{what}s are a dict of point: (x, y, z)"))?;
    if points.is_empty() {
        maps.remove(map);
        return Ok(());
    }
    let mut values = BTreeMap::new();
    for (p, x) in points {
        values.insert(
            index(p, count, what, map)?,
            numbers::<3>(x, what, map)?.to_vec(),
        );
    }
    maps.insert(
        map.into(),
        TypedMap {
            kind: "vector3".into(),
            dimension: 3,
            zero_default: false,
            points: values,
            corners: Vec::new(),
        },
    );
    Ok(())
}
