//! `mesh_check`: a health report for each shown mesh and a warning for
//! parts that almost touch, without changing anything. Unlike
//! `layout_check` it needs no layout, so an agent can run it after every
//! step to see its own mistakes: a leak, a flipped polygon, a stray piece,
//! a handle that ends just off its mug.
//!
//! The checks follow Bob (github.com/bndrwe/bob, MIT), which reports them
//! after every part it builds; no code was copied. The geometry is in
//! `operandi_core::geometry::{mesh_report, near_miss}`.
use glam::DVec3;
use operandi_core::geometry::mesh_report::{self, MeshReport};
use operandi_core::geometry::near_miss::{self, Relation};
use operandi_core::{Editor, Result};
use serde_json::{Map, Value, json};

/// Metres to millimetres in answers.
const MM: f64 = 1000.0;
/// Near-miss checks one call may run in all (each pair is also capped by
/// `near_miss::PAIR_BUDGET`); past it the remaining pairs are counted as
/// skipped, so a huge scene answers quickly.
const CALL_BUDGET: usize = 40_000_000;
/// Most meshes and near misses one answer lists, so a big scene with one
/// systematic mistake (every crate off its shelf) doesn't flood the
/// agent's context; the totals still count them all.
const MAX_LISTED: usize = 50;

/// One checked mesh item, world space.
struct Checked {
    id: u64,
    name: String,
    report: MeshReport,
    part: near_miss::Part,
    /// The selected UV map's name and layout, with `uvs`.
    uvs: Option<Value>,
}

/// The `mesh_check` tool: `items`, `gap`, `all`, `uvs`.
pub fn mesh_check(editor: &Editor, args: &Map<String, Value>) -> Result<Value> {
    crate::commands::check_keys("mesh_check", args, &["items", "gap", "all", "uvs"])?;
    let items = match args.get("items") {
        None | Some(Value::Null) => None,
        Some(Value::Array(a)) => Some(
            a.iter()
                .map(|v| v.as_u64().ok_or("items is a list of item ids".to_string()))
                .collect::<Result<Vec<u64>>>()?,
        ),
        Some(_) => return Err("items is a list of item ids".into()),
    };
    let gap = match args.get("gap") {
        None | Some(Value::Null) => None,
        Some(v) => match v.as_f64() {
            Some(g) if g > 0.0 => Some(g),
            _ => return Err("gap is a distance in metres above 0".into()),
        },
    };
    let all = match args.get("all") {
        None | Some(Value::Null) => items.is_some(),
        Some(v) => v.as_bool().ok_or("all is true or false")?,
    };
    let uvs = match args.get("uvs") {
        None | Some(Value::Null) => false,
        Some(v) => v.as_bool().ok_or("uvs is true or false")?,
    };
    let checked = checked_meshes(editor, items.as_deref(), uvs)?;
    Ok(answer(&checked, gap, all || uvs))
}

/// Every shown mesh item (or the given items and their children), as the
/// view shows it, Mesh Stacks applied and references' files included.
fn checked_meshes(editor: &Editor, items: Option<&[u64]>, uvs: bool) -> Result<Vec<Checked>> {
    let shown = editor.before_replicators(operandi_core::evaluate::Purpose::Final);
    let scene: &operandi_core::Scene = &shown;
    let wanted = |item: &operandi_core::Item| {
        let Some(ids) = items else { return true };
        let mut at =
            Some(operandi_core::reference_item::member_reference(item.id).unwrap_or(item.id));
        while let Some(id) = at {
            if ids.contains(&id) {
                return true;
            }
            at = scene.item(id).and_then(|i| i.parent);
        }
        false
    };
    let mut out = Vec::new();
    for item in &scene.items {
        if item.mesh.faces.is_empty() || !wanted(item) || !scene.shows(item) {
            continue;
        }
        let world = scene.world_matrix(item.id)?;
        let report = mesh_report::report(&item.mesh, world);
        let mesh = &item.mesh;
        let polygons: Vec<&[u32]> = (0..mesh.faces.len())
            .filter(|&f| !mesh.is_polyline(f))
            .map(|f| mesh.faces[f].vertices.as_slice())
            .collect();
        let points = mesh
            .vertices
            .iter()
            .map(|p| world.transform_point3(*p))
            .collect();
        let part = near_miss::Part::from_polygons(points, &polygons, report.closed);
        out.push(Checked {
            id: item.id,
            name: item.name.clone(),
            report,
            part,
            uvs: uvs.then(|| uv_json(mesh)),
        });
    }
    if out.is_empty() {
        return Err("Nothing to check: no shown mesh with polygons".into());
    }
    Ok(out)
}

/// The selected UV map's layout, or why there is none to report.
fn uv_json(mesh: &operandi_core::Mesh) -> Value {
    let Some(map) = operandi_core::uv_maps::current_map(mesh) else {
        return json!({"map": null});
    };
    let r = operandi_core::uv_errors::report(mesh, &map).unwrap_or_default();
    json!({
        "map": map,
        "islands": r.islands,
        "overlapping": r.overlapping,
        "flipped": r.flipped,
        "zero_area": r.zero_area,
        "outside_tile": r.outside_tile,
        "without_uvs": r.without_uvs,
    })
}

fn answer(checked: &[Checked], gap: Option<f64>, all: bool) -> Value {
    let (near, skipped) = near_misses(checked, gap);
    let listed: Vec<&Checked> = checked
        .iter()
        .filter(|c| all || !issues(&c.report).is_empty())
        .collect();
    let closed = checked.iter().filter(|c| c.report.closed).count();
    let mut out = json!({
        "checked": checked.len(),
        "closed": closed,
        "with_issues": checked.iter().filter(|c| !issues(&c.report).is_empty()).count(),
        "meshes": listed.iter().take(MAX_LISTED).map(|c| mesh_json(c)).collect::<Vec<_>>(),
        "near_misses_total": near.len(),
        "near_misses": near.into_iter().take(MAX_LISTED).collect::<Vec<_>>(),
    });
    if listed.len() > MAX_LISTED || out["near_misses_total"].as_u64() > Some(MAX_LISTED as u64) {
        out["truncated"] = json!(format!(
            "lists show the first {MAX_LISTED}; pass items to check a part of the scene"
        ));
    }
    if !all {
        out["note"] = json!(
            "meshes lists only meshes with issues; pass all:true (or items) for every mesh's report"
        );
    }
    if skipped > 0 {
        out["near_miss_pairs_skipped"] = json!(skipped);
    }
    out
}

/// Plain words for what looks wrong, for the agent to read.
fn issues(r: &MeshReport) -> Vec<String> {
    let mut out = Vec::new();
    if r.open_edges > 0 {
        out.push(format!(
            "open: {} edges used by one polygon only",
            r.open_edges
        ));
    }
    if r.nonmanifold_edges > 0 {
        out.push(format!(
            "non-manifold: {} edges used by 3+ polygons or by two facing opposite ways",
            r.nonmanifold_edges
        ));
    }
    if r.inside_out {
        out.push("inside out: closed, but its polygons face inwards".into());
    }
    if r.pieces > 1 {
        out.push(format!("{} separate pieces in one mesh", r.pieces));
    }
    if r.loose_points > 0 {
        out.push(format!("{} points no polygon uses", r.loose_points));
    }
    out
}

fn mesh_json(c: &Checked) -> Value {
    let r = &c.report;
    let mut m = json!({
        "id": c.id,
        "name": c.name,
        "closed": r.closed,
        "open_edges": r.open_edges,
        "nonmanifold_edges": r.nonmanifold_edges,
        "pieces": r.pieces,
        "holes": r.holes,
        "volume": r.volume.map(|v| round(v, 1e9)),
        "area": round(r.area, 1e6),
        "points": r.points,
        "polygons": r.polygons,
        "issues": issues(r),
    });
    if let Some((lo, hi)) = r.bounds {
        m["bounds"] = json!([v3(lo), v3(hi)]);
    }
    if let Some(p) = r.open_at {
        m["open_at"] = v3(p);
    }
    if r.inside_out {
        m["inside_out"] = json!(true);
    }
    if r.lines > 0 {
        m["lines"] = json!(r.lines);
    }
    if let Some(uvs) = &c.uvs {
        m["uvs"] = uvs.clone();
    }
    m
}

/// Pairs that almost touch, smallest gap first, and how many pairs were
/// too big to check.
fn near_misses(checked: &[Checked], gap: Option<f64>) -> (Vec<Value>, usize) {
    let mut found = Vec::new();
    let mut skipped = 0;
    let mut spent = 0usize;
    for (i, a) in checked.iter().enumerate() {
        for b in &checked[i + 1..] {
            let g = gap
                .unwrap_or_else(|| near_miss::gap_for(&a.part, &b.part, near_miss::DEFAULT_SHARE));
            if spent > CALL_BUDGET {
                skipped += 1;
                continue;
            }
            spent += a.part.triangles.len().min(b.part.triangles.len());
            match near_miss::relation(&a.part, &b.part, g) {
                Relation::NearMiss { gap: d, at_a, at_b } => found.push((d, a, b, at_a, at_b, g)),
                Relation::Skipped => skipped += 1,
                Relation::Apart | Relation::Joined => {}
            }
        }
    }
    found.sort_by(|x, y| x.0.total_cmp(&y.0));
    let out = found
        .into_iter()
        .map(|(d, a, b, at_a, at_b, g)| {
            json!({
                "a": {"id": a.id, "name": a.name, "at": v3(at_a)},
                "b": {"id": b.id, "name": b.name, "at": v3(at_b)},
                "gap_mm": round(d * MM, 10.0),
                "limit_mm": round(g * MM, 10.0),
                "hint": "almost touching but not joined: move one onto the other, or apart",
            })
        })
        .collect();
    (out, skipped)
}

fn round(x: f64, per_unit: f64) -> f64 {
    (x * per_unit).round() / per_unit
}

fn v3(p: DVec3) -> Value {
    json!([round(p.x, 1e4), round(p.y, 1e4), round(p.z, 1e4)])
}

/// `mesh_check`'s tool definition.
pub fn definition() -> Value {
    json!({
        "name": "mesh_check",
        "description": "Check meshes for mistakes, changing nothing; no layout needed, so run it after each step. For each shown mesh (or the given items and their children), as the view shows it with its Mesh Stack applied, in world space: closed (a solid with no open or non-manifold edge), open_edges, nonmanifold_edges (3+ polygons on one edge, or a flipped polygon), pieces (separate parts in one mesh), holes (handles through a closed solid: a ring has 1), volume (m³, closed only), area (m²), bounds, open_at (the middle of the first leaking edge), inside_out (closed but facing inwards) and issues in plain words. meshes lists only meshes with issues unless all is true or items is given. near_misses lists pairs of meshes closer than gap without touching or overlapping (a leg a few mm under a table top, a handle just off its mug), smallest first (near_misses_total counts them all), with gap_mm, the nearest point on each and limit_mm. uvs:true adds each mesh's selected UV map: its islands, and how many polygons overlap, are flipped (mirrored), have zero area, lie outside the 0-1 tile or have no UVs (overlaps between meshes aren't counted). Each list shows at most 50 entries. The default gap is 2% of the smaller mesh's bounding-box diagonal; gaps are measured from each mesh's points to the other's polygons, so two edges passing close mid-span are not seen. An open mesh can be meant (a floor plane, a cloth): read issues, then decide.",
        "inputSchema": {"type": "object", "properties": {
            "items": {"type": "array", "items": {"type": "integer"}, "description": "Item ids to check (an item covers its children, a Reference item its file); default every shown mesh."},
            "gap": {"type": "number", "description": "Near-miss distance in metres, for every pair; default 2% of the smaller mesh's bounding-box diagonal."},
            "all": {"type": "boolean", "description": "List every checked mesh, not only those with issues (default true when items or uvs is given)."},
            "uvs": {"type": "boolean", "description": "Report each mesh's UV layout too (default false)."}
        }, "additionalProperties": false}
    })
}
