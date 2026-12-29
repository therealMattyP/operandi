//! The measured corners where three or more rounded strips meet
//! (specifications/edge-bevel-smooth-corner-2026-12-29, EBK-10..13, issue
//! #2838), compared point by point.
use glam::DVec3;
use operandi_core::*;
use serde_json::Value;

/// How far a point may lie from the measured one, in Insets: the inside of
/// the patch is our approximation (EBK-12), looser with Depth.
fn allowed(depth: f64) -> f64 {
    if depth == 100. { 0.015 } else { 0.05 }
}

fn cases() -> Vec<Value> {
    let text = std::fs::read_to_string(concat!(
        env!("OPERANDI_SPECS_DIR"),
        "/specifications/edge-bevel-smooth-corner-2026-12-29/corner-cases.json"
    ))
    .unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    doc["cases"].as_array().unwrap().clone()
}

fn points(v: &Value) -> Vec<DVec3> {
    let points: Vec<[f64; 3]> = serde_json::from_value(v.clone()).unwrap();
    points.into_iter().map(DVec3::from).collect()
}

fn mesh_of(points: Vec<DVec3>, polygons: Vec<Vec<u32>>) -> Mesh {
    let polygon = |vertices| Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let faces: Vec<Face> = polygons.into_iter().map(polygon).collect();
    Mesh {
        vertices: points,
        faces: faces.into(),
        ..Default::default()
    }
}

/// The farthest any point of one list lies from the nearest of the other.
fn farthest(a: &[DVec3], b: &[DVec3]) -> f64 {
    let gap = |p: &DVec3, to: &[DVec3]| {
        let gaps = to.iter().map(|q| p.distance(*q));
        gaps.fold(f64::MAX, f64::min)
    };
    let there = a.iter().map(|p| gap(p, b));
    there.chain(b.iter().map(|p| gap(p, a))).fold(0., f64::max)
}

#[test]
fn corners_match_the_measured_ones() {
    let mut wrong = Vec::new();
    let mut checked = 0;
    for case in cases() {
        let name = case["case"].as_str().unwrap();
        // The corners whose rim we draw as measured. The others' inside is
        // checked on the measured rims, in `edge_bevel_corner_surface.rs`;
        // mixed corners keep our own surface.
        if !(name == "cube corner" || name.starts_with("inner corner")) {
            continue;
        }
        let polygons: Vec<Vec<u32>> =
            serde_json::from_value(case["input_polygons"].clone()).unwrap();
        let mesh = mesh_of(points(&case["input_points"]), polygons);
        let edges: Vec<(u32, u32)> = serde_json::from_value(case["edges"].clone()).unwrap();
        let inset = case["inset"].as_f64().unwrap();
        let depth = case["depth_percent"].as_f64().unwrap();
        let rows = case["segments"].as_u64().unwrap() as u32;
        let settings = EdgeBevelSettings {
            width: inset,
            rows,
            depth,
            chamfer: false,
            options: EdgeBevelOptions::default(),
        };
        let out = edge_bevel_with(&mesh, &edges, &settings, None)
            .unwrap()
            .mesh;
        let measured = points(&case["points"]);
        let count = case["polygons"].as_array().unwrap().len();
        let off = farthest(&out.vertices, &measured) / inset;
        checked += 1;
        if off > allowed(depth) || out.vertices.len() != measured.len() || out.faces.len() != count
        {
            wrong.push(format!(
                "{name}, {rows} segments, Depth {depth}: off by {off}"
            ));
        }
    }
    assert!(checked >= 13, "only {checked} cases");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
