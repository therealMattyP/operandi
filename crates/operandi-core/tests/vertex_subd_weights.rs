//! Vertex (corner) SubD weights against the reference's oracles
//! (`specifications/shift-w-edge-weights-2026-12-22/ORACLES-VERTEX-WEIGHTS.json`,
//! 52 cases on a cube, VW-04/05/06). Catmull-Clark cases match the
//! reference's points (unordered, nearest point, 1e-5); Subdivision (Tab)
//! cases equal the same cage with no vertex weights (VW-05).
use glam::DVec3;
use operandi_core::subdivision::SubdivisionSettings;
use operandi_core::*;
use serde_json::Value;

const TOLERANCE: f64 = 1e-5;
const ORACLES: &str = "specifications/shift-w-edge-weights-2026-12-22/ORACLES-VERTEX-WEIGHTS.json";

fn vec3(v: &Value) -> DVec3 {
    DVec3::new(
        v[0].as_f64().unwrap(),
        v[1].as_f64().unwrap(),
        v[2].as_f64().unwrap(),
    )
}

/// The input cube of every case, its polygons all of `kind`.
fn cage(input: &Value, kind: PolygonRepresentation) -> Mesh {
    let mut mesh = Mesh {
        vertices: input["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(vec3)
            .collect(),
        ..Default::default()
    };
    for p in input["polygons"].as_array().unwrap() {
        mesh.faces.push(Face {
            vertices: p
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u32)
                .collect(),
            uv: None,
            material: "Default".into(),
            smooth: true,
            part: None,
            material_label: None,
        });
    }
    let count = mesh.faces.len();
    mesh.attributes.representations = vec![kind; count];
    mesh
}

/// `case`'s cage with its edge and vertex weights.
fn weighted(input: &Value, case: &Value, kind: PolygonRepresentation, vertex: bool) -> Mesh {
    let mut mesh = cage(input, kind);
    let a = &mut mesh.attributes;
    for e in case["edge_weights"].as_array().unwrap() {
        let (p, q) = (e[0].as_u64().unwrap() as u32, e[1].as_u64().unwrap() as u32);
        a.creases.push(MeshCrease {
            a: p.min(q),
            b: p.max(q),
            weight: e[2].as_f64().unwrap(),
        });
    }
    a.creases.sort_by_key(|c| (c.a, c.b));
    if vertex {
        for (v, w) in case["vertex_weights"].as_object().unwrap() {
            a.vertex_weights
                .insert(v.parse().unwrap(), w.as_f64().unwrap());
        }
    }
    mesh.validate().unwrap();
    mesh
}

fn settings(kind: PolygonRepresentation, level: u8) -> SubdivisionSettings {
    let mut s = SubdivisionSettings::default();
    if kind == PolygonRepresentation::CatmullClark {
        s.catmull_clark_level = level;
    } else {
        s.subdivision_level = level;
    }
    s
}

/// Whether every point of `got` has one in `want` within the tolerance,
/// and the counts agree.
fn same_points(got: &[DVec3], want: &[DVec3]) -> Result<()> {
    if got.len() != want.len() {
        return Err(format!("{} points, want {}", got.len(), want.len()));
    }
    for g in got {
        let nearest = want
            .iter()
            .map(|w| w.distance(*g))
            .fold(f64::INFINITY, f64::min);
        if nearest > TOLERANCE {
            return Err(format!("{g} is {nearest} from the nearest wanted point"));
        }
    }
    Ok(())
}

fn check(input: &Value, case: &Value) -> Result<()> {
    let level = case["level"].as_u64().unwrap() as u8;
    let id = case["id"].as_str().unwrap();
    let result = |kind, vertex| {
        subdivision::subdivide(&weighted(input, case, kind, vertex), &settings(kind, level))
            .map(|m| m.vertices.clone())
    };
    let outcome = match case["polygon_kind"].as_str().unwrap() {
        "catmull-clark" => {
            let want: Vec<DVec3> = case["points_unordered"]
                .as_array()
                .unwrap()
                .iter()
                .map(vec3)
                .collect();
            same_points(&result(PolygonRepresentation::CatmullClark, true)?, &want)
        }
        // VW-05: no effect on the Subdivision kind.
        _ => same_points(
            &result(PolygonRepresentation::Subdivs, true)?,
            &result(PolygonRepresentation::Subdivs, false)?,
        ),
    };
    outcome.map_err(|e| format!("{id}: {e}"))
}

#[test]
fn vertex_weight_oracle_cases() {
    let path = std::path::Path::new(env!("OPERANDI_SPECS_DIR")).join(ORACLES);
    let data: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let cases = data["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 52);
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|c| check(&data["input"], c).err())
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
