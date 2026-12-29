//! Scene building over MCP (feature requests, 2026-12-13): environment_set
//! reaches the environment, and Python scripts get per-polygon mesh data,
//! Replicator clouds with per-point rotation and scale, import and export,
//! create_item and select_items.
use operandi_mcp::{Bridge, protocol};
use serde_json::{Value, json};

fn call(b: &mut Bridge, name: &str, arguments: Value) -> Result<Value, String> {
    let r = protocol::handle(
        b,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": name, "arguments": arguments}}),
    )
    .expect("a request gets a response");
    let result = &r["result"];
    if result["isError"] == json!(true) {
        Err(result["content"][0]["text"].as_str().unwrap().to_string())
    } else {
        Ok(result["structuredContent"].clone())
    }
}

/// A 2 x 1 PNG (red, blue).
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 123, 64, 232, 221, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 0, 4, 255, 1, 7,
    0, 1, 255, 226, 35, 158, 89, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn environment_set_is_listed() {
    let r = protocol::handle(
        &mut Bridge::new(),
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    )
    .unwrap();
    let tools = r["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "environment_set"));
}

#[test]
fn environment_set_sets_sky_intensity_and_fog_in_one_step() {
    let mut b = Bridge::new();
    let undo = b.editor.history.undo.len();
    let out = call(
        &mut b,
        "environment_set",
        json!({
            "type": "2 Color Gradient",
            "zenith_color": [0.1, 0.2, 0.8],
            "sky_color": [0.7, 0.8, 1.0],
            "intensity": 2.0,
            "visible_to_camera": false,
            "fog_type": "Linear",
            "fog_start": 5.0,
            "fog_end": 50.0,
        }),
    )
    .unwrap();
    assert_eq!(b.editor.history.undo.len(), undo + 1, "one undo step");
    let v = &out["environment"]["values"];
    assert_eq!(v["type"], "2 Color Gradient");
    assert_eq!(v["intensity"], 2.0);
    assert_eq!(v["visible_to_camera"], false);
    assert_eq!(v["fog_type"], "Linear");
    assert_eq!(v["fog_end"], 50.0);
    let sky: Vec<f64> = serde_json::from_value(v["sky_color"].clone()).unwrap();
    assert!((sky[1] - 0.8).abs() < 1e-9, "{sky:?}");
    // item_get reports the same environment.
    let id = out["environment"]["id"].as_u64().unwrap();
    let got = call(&mut b, "item_get", json!({"item": id})).unwrap();
    assert_eq!(got["kind"], "environment");
    assert_eq!(got["environment"]["fog_start"], 5.0);
    // Undo puts it all back at once.
    call(&mut b, "undo", json!({})).unwrap();
    let got = call(&mut b, "item_get", json!({"item": id}));
    assert!(got.map_or(true, |g| g["environment"]["intensity"] != 2.0));
}

#[test]
fn environment_set_refuses_bad_fields_and_changes_nothing() {
    let mut b = Bridge::new();
    let undo = b.editor.history.undo.len();
    let e = call(&mut b, "environment_set", json!({"sky": [1, 0, 0]})).unwrap_err();
    assert!(e.contains("environment_set has no argument \"sky\""), "{e}");
    let e = call(&mut b, "environment_set", json!({"sky_color": [1, 0]})).unwrap_err();
    assert!(e.contains("sky_color is [r, g, b]"), "{e}");
    let e = call(&mut b, "environment_set", json!({"type": "Starfield"})).unwrap_err();
    assert!(e.starts_with("type:"), "{e}");
    assert_eq!(b.editor.history.undo.len(), undo);
}

#[test]
fn environment_set_loads_an_image_as_the_sky() {
    let mut b = Bridge::new();
    let dir = temp_dir("env-image");
    let png = dir.join("sky.png");
    std::fs::write(&png, PNG).unwrap();
    let out = call(
        &mut b,
        "environment_set",
        json!({"image": png.to_string_lossy(), "intensity": 1.5}),
    )
    .unwrap();
    let image = out["environment"]["values"]["image"].as_str().unwrap();
    assert!(image.ends_with("sky.png"), "{image}");
    let e = call(
        &mut b,
        "environment_set",
        json!({"image": dir.join("none.png").to_string_lossy()}),
    )
    .unwrap_err();
    assert!(e.contains("can't read"), "{e}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn mesh_set_data_reaches_mcp_through_command_run() {
    let mut b = Bridge::new();
    call(
        &mut b,
        "command_run",
        json!({"command": "operandi.mesh.setData", "args": {
            "points": [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0]],
            "polygons": [[0, 1, 2, 3]],
            "materials": ["Tile"],
            "parts": ["Floor"],
            "uvs": {"Texture": [[[0, 0], [1, 0], [1, 1], [0, 1]]]},
        }}),
    )
    .unwrap();
    let mesh = call(&mut b, "mesh_get", json!({"uvs": true})).unwrap();
    assert_eq!(mesh["faces"][0]["material"], "Tile");
    assert_eq!(mesh["faces"][0]["part"], "Floor");
    assert!(mesh["uv_maps"]["Texture"].is_array(), "{mesh}");
}

#[cfg(feature = "python")]
fn python(b: &mut Bridge, code: &str) -> Result<String, String> {
    call(b, "python_run", json!({"code": code}))
        .map(|v| v["output"].as_str().unwrap_or_default().to_owned())
}

#[cfg(feature = "python")]
#[test]
fn python_mesh_set_takes_materials_parts_and_uvs() {
    let mut b = Bridge::new();
    python(
        &mut b,
        "import operandi
operandi.mesh_set([(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0), (2, 0, 0), (2, 1, 0)],
                  [[0, 1, 2, 3], [1, 4, 5, 2]],
                  materials=['Brick', 'Mortar'], parts=['Wall', None],
                  uvs={'Texture': [[(0, 0), (1, 0), (1, 1), (0, 1)], None]},
                  weights={'Moss': {0: 0.5}})",
    )
    .unwrap();
    let mesh = call(&mut b, "mesh_get", json!({"uvs": true})).unwrap();
    assert_eq!(mesh["faces"][1]["material"], "Mortar");
    assert_eq!(mesh["faces"][0]["part"], "Wall");
    assert!(mesh["uv_maps"]["Texture"].is_array(), "{mesh}");
}

#[cfg(feature = "python")]
#[test]
fn python_cloud_set_feeds_a_replicator_cloud() {
    let mut b = Bridge::new();
    python(
        &mut b,
        "import operandi, math
pts = [(math.cos(a / 10), 0, math.sin(a / 10)) for a in range(10)]
operandi.cloud_set(pts, rotations=[(0, -a / 10, 0) for a in range(10)], scales=[1 + a / 10 for a in range(10)])",
    )
    .unwrap();
    let id = b.editor.scene.selection.item.unwrap();
    let mesh = b.editor.scene.item(id).unwrap().mesh.open().clone();
    assert_eq!(mesh.vertices.len(), 10);
    let maps = &mesh.attributes.typed_maps;
    assert!(maps.contains_key(operandi_core::duplication::replicator::ROTATION_MAP));
    assert!(maps.contains_key(operandi_core::duplication::replicator::SCALE_MAP));
}

#[cfg(feature = "python")]
#[test]
fn python_exports_and_imports_files() {
    let mut b = Bridge::new();
    let dir = temp_dir("py-io");
    let obj = dir.join("quad.obj");
    let out = python(
        &mut b,
        &format!(
            "import operandi
operandi.mesh_set([(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)], [[0, 1, 2, 3]])
operandi.export_file({path:?})
print(operandi.import_file({path:?}))",
            path = obj.to_string_lossy()
        ),
    )
    .unwrap();
    assert!(obj.is_file(), "export wrote the OBJ");
    let ids: Vec<u64> = serde_json::from_str(out.trim()).unwrap();
    assert!(!ids.is_empty(), "{out}");
    let e = python(
        &mut b,
        "import operandi\noperandi.import_file('/no/such/file.obj')",
    )
    .unwrap_err();
    assert!(e.contains("No file at"), "{e}");
    std::fs::remove_dir_all(&dir).ok();
}

#[cfg(feature = "python")]
#[test]
fn python_create_item_names_parents_and_places_in_one_step() {
    let mut b = Bridge::new();
    let undo = b.editor.history.undo.len();
    let out = python(
        &mut b,
        "import operandi
group = operandi.create_item('locator', name='Roof')
tile = operandi.create_item('mesh', name='Tile', parent=group, position=(1, 2, 3), rotation=(0, 0.5, 0))
print(group, tile)",
    )
    .unwrap();
    let ids: Vec<u64> = out.split_whitespace().map(|s| s.parse().unwrap()).collect();
    let (group, tile) = (ids[0], ids[1]);
    let s = &b.editor.scene;
    assert_eq!(s.item(group).unwrap().name, "Roof");
    let t = s.item(tile).unwrap();
    assert_eq!(t.name, "Tile");
    assert_eq!(t.parent, Some(group));
    assert_eq!(t.transform.translation, glam::DVec3::new(1.0, 2.0, 3.0));
    assert_eq!(t.transform.rotation.y, 0.5);
    // A python_run is one undo step (UIC-227).
    assert_eq!(b.editor.history.undo.len(), undo + 1);
}

#[cfg(feature = "python")]
#[test]
fn python_select_items_then_merge() {
    let mut b = Bridge::new();
    python(
        &mut b,
        "import operandi
ids = []
for x in range(3):
    operandi.run('mesh.new')
    operandi.mesh_set([(x, 0, 0), (x + 1, 0, 0), (x, 1, 0)], [[0, 1, 2]])
    ids.append(operandi.mesh_get()['item'])
operandi.select_items(ids[:2])
assert operandi.selection()['items'] == ids[:2]
operandi.select_items(ids)
assert operandi.selection()['items'] == ids
operandi.select_items(ids[:2])
operandi.select_items(ids[2:], mode='add')
operandi.select_items(ids[:1], mode='remove')
operandi.run('layer.mergeMeshes')",
    )
    .unwrap();
    let meshes_left = b
        .editor
        .scene
        .items
        .iter()
        .filter(|i| i.is_mesh() && !i.mesh.open().faces.is_empty())
        .count();
    assert_eq!(meshes_left, 2, "two of the three merged into one");
    let e = python(
        &mut b,
        "import operandi\noperandi.select_items([])\noperandi.run('layer.mergeMeshes')",
    )
    .unwrap_err();
    assert!(e.contains("select two or more meshes"), "{e}");
}

#[cfg(feature = "python")]
#[test]
fn python_tags_are_item_metadata_set_read_and_queried() {
    let mut b = Bridge::new();
    let out = python(
        &mut b,
        "import operandi
item = operandi.create_item('mesh', name='Paver')
operandi.set_tag(item, 'CLAS', 'paving')
operandi.set_tag(item, 'LODS', '2')
print(sorted(operandi.tags(item).items()))
print(operandi.tag(item, 'CLAS'))
print([i['id'] == item for i in operandi.items(tag='CLAS', value='paving')])",
    )
    .unwrap();
    assert_eq!(
        out.trim(),
        "[('CLAS', 'paving'), ('LODS', '2')]\npaving\n[True]",
        "{out}"
    );
}

#[cfg(feature = "python")]
#[test]
fn put_items_sets_visibility_outright() {
    // item.visibility toggles; the documented way to set a state.
    let mut b = Bridge::new();
    let out = python(
        &mut b,
        "import operandi
item = operandi.create_item('mesh', name='Marker')
for _ in range(2):
    operandi.put_items([{'item': item, 'visible': False}])
print(item)",
    )
    .unwrap();
    let id: u64 = out.trim().parse().unwrap();
    assert!(!b.editor.scene.item(id).unwrap().visible);
}
