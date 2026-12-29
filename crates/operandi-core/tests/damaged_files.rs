//! Damaged model files are import errors, never a crash (code audit
//! 2026-12-24, item 6). Both glTF files here made the `gltf` crates panic.
use operandi_core::interchange;
use serde_json::{Value, json};

/// A glTF triangle, whole.
fn triangle() -> Value {
    use base64::Engine;
    let points = [[0f32, 0., 0.], [1., 0., 0.], [0., 1., 0.]];
    let mut bytes: Vec<u8> = points
        .as_flattened()
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    bytes.extend([0u32, 1, 2].iter().flat_map(|v| v.to_le_bytes()));
    let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
    json!({
        "asset": {"version": "2.0"},
        "buffers": [{
            "byteLength": bytes.len(),
            "uri": format!("data:application/octet-stream;base64,{data}")
        }],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 36},
            {"buffer": 0, "byteOffset": 36, "byteLength": 12}
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
             "min": [0., 0., 0.], "max": [1., 1., 0.]},
            {"bufferView": 1, "componentType": 5125, "count": 3, "type": "SCALAR"}
        ],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "nodes": [{"mesh": 0}],
        "scenes": [{"nodes": [0]}],
        "scene": 0
    })
}

fn import(name: &str, file: &Value) -> Result<interchange::Imported, String> {
    let dir = std::env::temp_dir().join(format!("operandi-damaged-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, file.to_string()).unwrap();
    interchange::import(&path)
}

#[test]
fn the_whole_triangle_imports() {
    let scene = import("whole.gltf", &triangle()).unwrap().scene;
    assert!(scene.items.iter().any(|i| i.mesh.faces.len() == 1));
}

/// The points named by a mesh aren't in the file.
#[test]
fn a_gltf_mesh_without_its_points_is_an_error() {
    let mut file = triangle();
    file["meshes"][0]["primitives"][0]["attributes"]["POSITION"] = json!(4_294_967_295u32);
    let why = import("points.gltf", &file).unwrap_err();
    assert!(why.contains("damaged"), "{why}");
}

/// Corner numbers stored as fractions.
#[test]
fn a_gltf_with_fractions_for_corner_numbers_is_an_error() {
    let mut file = triangle();
    file["accessors"][1]["componentType"] = json!(5126);
    let why = import("corners.gltf", &file).unwrap_err();
    assert!(why.contains("damaged"), "{why}");
}
