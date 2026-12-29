//! Gaps found building a large animated scene over MCP and Python
//! (#1958, #1960, #1961, #1962, #1964, #1965): Instancer settings read back
//! and changed in part, materials made by material_set, material_get's
//! channel names in item.channel, numbers sent as text, many keys in one
//! call, and the undo memory budget's dropped steps reported.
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

fn command(b: &mut Bridge, name: &str, args: Value) -> Result<Value, String> {
    call(b, "command_run", json!({"command": name, "args": args}))
}

fn create(b: &mut Bridge, kind: &str) -> u64 {
    command(b, "item.create", json!({"type": kind})).unwrap();
    b.editor.scene.selection.item.expect("the new item")
}

fn undo_depth(b: &Bridge) -> usize {
    b.editor.history.undo.len()
}

/// An Instancer copying a cube onto a two-point cloud, Seed 7.
fn instancer() -> (Bridge, u64, u64, u64) {
    let mut b = Bridge::new();
    call(&mut b, "primitive_add", json!({"shape": "cube"})).unwrap();
    let cube = b.editor.scene.selection.item.unwrap();
    let cloud = create(&mut b, "mesh");
    let rep = create(&mut b, "replicator");
    command(
        &mut b,
        "operandi.replicator.set",
        json!({"item": rep, "settings": {"point_source": cloud, "prototype": cube, "seed": 7}}),
    )
    .unwrap();
    (b, rep, cloud, cube)
}

#[test]
fn item_get_reads_an_instancers_settings_and_merge_changes_one() {
    let (mut b, rep, cloud, cube) = instancer();
    let got = call(&mut b, "item_get", json!({"item": rep})).unwrap();
    let r = &got["replicator"];
    assert_eq!(r["point_source"], cloud);
    assert_eq!(r["prototype"], cube);
    assert_eq!(r["seed"], 7);
    // merge:true changes the time and keeps the rest.
    let depth = undo_depth(&b);
    command(
        &mut b,
        "operandi.replicator.set",
        json!({"item": rep, "merge": true, "settings": {"time": {"offset": 2.0}}}),
    )
    .unwrap();
    assert_eq!(undo_depth(&b), depth + 1, "one undo step");
    let r = call(&mut b, "item_get", json!({"item": rep})).unwrap()["replicator"].clone();
    assert_eq!(r["seed"], 7);
    assert_eq!(r["prototype"], cube);
    assert_eq!(r["time"]["offset"], 2.0);
    // Without merge, what's left out goes back to its default.
    command(
        &mut b,
        "operandi.replicator.set",
        json!({"item": rep, "settings": {"point_source": cloud, "prototype": cube}}),
    )
    .unwrap();
    let r = call(&mut b, "item_get", json!({"item": rep})).unwrap()["replicator"].clone();
    assert_ne!(r["seed"], 7);
    // The typed line takes merge too.
    let line = format!("operandi.replicator.set item:{rep} merge:true settings:{{{{\"seed\":9}}}}");
    operandi_core::command_line::run_line(&mut b.editor, &line)
        .expect("a command")
        .unwrap();
    let r = call(&mut b, "item_get", json!({"item": rep})).unwrap()["replicator"].clone();
    assert_eq!(r["seed"], 9);
    assert_eq!(r["prototype"], cube);
}

#[test]
fn material_set_makes_a_missing_material_in_one_step() {
    let mut b = Bridge::new();
    call(&mut b, "primitive_add", json!({"shape": "cube"})).unwrap();
    let err = call(
        &mut b,
        "material_get",
        json!({"material": "Exposed Concrete"}),
    )
    .unwrap_err();
    assert!(err.contains("material_set"), "{err}");
    let depth = undo_depth(&b);
    call(
        &mut b,
        "material_set",
        json!({"material": "Exposed Concrete", "roughness": 0.8, "diffuse_color": [0.5, 0.5, 0.48]}),
    )
    .unwrap();
    assert_eq!(
        undo_depth(&b),
        depth + 1,
        "the new material and its values: one step"
    );
    let m = call(
        &mut b,
        "material_get",
        json!({"material": "Exposed Concrete"}),
    )
    .unwrap();
    let close = |v: &Value, want: f64| (v.as_f64().unwrap() - want).abs() < 1e-9;
    assert!(close(&m["channels"]["roughness"], 0.8), "{m}");
    // Undo takes the material away again.
    call(&mut b, "undo", json!({})).unwrap();
    assert!(
        call(
            &mut b,
            "material_get",
            json!({"material": "Exposed Concrete"})
        )
        .is_err()
    );
    // A layer id that isn't a material is still an error, not a new one.
    assert!(
        call(
            &mut b,
            "material_set",
            json!({"layer": 999_999, "roughness": 0.1})
        )
        .is_err()
    );
}

#[test]
fn item_channel_takes_material_get_names_on_a_material_layer() {
    let mut b = Bridge::new();
    call(&mut b, "primitive_add", json!({"shape": "cube"})).unwrap();
    call(
        &mut b,
        "material_set",
        json!({"material": "Glass", "roughness": 0.1}),
    )
    .unwrap();
    let layer = call(&mut b, "material_get", json!({"material": "Glass"})).unwrap()["layer"]
        .as_u64()
        .expect("layer id");
    let set = |b: &mut Bridge, name: &str, value: &str| {
        command(
            b,
            "item.channel",
            json!({"layer": layer, "name": name, "value": value}),
        )
    };
    set(&mut b, "thin_walled", "true").unwrap();
    set(&mut b, "diffuse_color.r", "0.25").unwrap();
    set(&mut b, "diffuse_color.g", "0.5").unwrap();
    let m = call(&mut b, "material_get", json!({"layer": layer})).unwrap();
    assert_eq!(m["channels"]["thin_walled"], true, "{m}");
    let c = &m["channels"]["diffuse_color"];
    assert!((c[0].as_f64().unwrap() - 0.25).abs() < 1e-9, "{c}");
    assert!((c[1].as_f64().unwrap() - 0.5).abs() < 1e-9, "{c}");
    // Reading back with ? works by the same names.
    let read = set(&mut b, "diffuse_color.r", "?").unwrap();
    assert!(read.to_string().contains("0.25"), "{read}");
    // The whole colour as r,g,b and the stored name still work.
    set(&mut b, "diffuse_color", "0.1,0.2,0.3").unwrap();
    set(&mut b, "openpbr.thin_walled", "false").unwrap();
    let m = call(&mut b, "material_get", json!({"layer": layer})).unwrap();
    assert_eq!(m["channels"]["thin_walled"], false);
    assert!(set(&mut b, "diffuse_color.r", "red").is_err());
}

#[test]
fn camera_set_takes_whole_numbers_and_numbers_sent_as_text() {
    let mut b = Bridge::new();
    let cam = create(&mut b, "camera");
    for v in [json!(1.0), json!(1), json!("1.0")] {
        call(
            &mut b,
            "camera_set",
            json!({"item": cam, "angle_of_view": v}),
        )
        .unwrap();
        let got =
            call(&mut b, "item_get", json!({"item": cam})).unwrap()["camera"]["angle_of_view"]
                .as_f64()
                .unwrap();
        assert!((got - 1.0).abs() < 1e-6, "{v}: {got}");
    }
    let err = call(
        &mut b,
        "camera_set",
        json!({"item": cam, "angle_of_view": "wide"}),
    )
    .unwrap_err();
    assert!(err.contains("must be a number"), "{err}");
}

#[test]
fn key_add_many_writes_every_key_in_one_step() {
    let mut b = Bridge::new();
    call(&mut b, "primitive_add", json!({"shape": "cube"})).unwrap();
    let cube = b.editor.scene.selection.item.unwrap();
    let depth = undo_depth(&b);
    command(
        &mut b,
        "operandi.key.addMany",
        json!({"item": cube, "keys": {"pos.Y": [[0, 0], [12, 1], [18, 0.8], [24, 1]], "rot.Z": [[0, 0], [24, 0.5]]}, "slope": "linear"}),
    )
    .unwrap();
    assert_eq!(undo_depth(&b), depth + 1, "one undo step");
    let keys = |b: &Bridge, name: &str| {
        b.editor
            .scene
            .animation
            .channels
            .get(&operandi_core::animation::ChannelKey::new(cube, name))
            .map_or(0, |c| c.curve.keys.len())
    };
    assert_eq!((keys(&b, "pos.Y"), keys(&b, "rot.Z")), (4, 2));
    let y = b
        .editor
        .scene
        .animation
        .channels
        .get(&operandi_core::animation::ChannelKey::new(cube, "pos.Y"))
        .unwrap();
    assert!(
        y.curve
            .keys
            .iter()
            .all(|k| k.slope_in == operandi_core::anim_curve::Slope::Linear)
    );
    call(&mut b, "undo", json!({})).unwrap();
    assert_eq!(keys(&b, "pos.Y"), 0);
    // A bad channel or value changes nothing.
    let depth = undo_depth(&b);
    assert!(
        command(
            &mut b,
            "operandi.key.addMany",
            json!({"item": cube, "keys": {"pos.Y": [[0, 1]], "nonsense": [[0, 1]]}}),
        )
        .is_err()
    );
    assert!(
        command(
            &mut b,
            "operandi.key.addMany",
            json!({"item": cube, "keys": {"pos.Y": [[0, "high"]]}}),
        )
        .is_err()
    );
    assert!(
        command(
            &mut b,
            "operandi.key.addMany",
            json!({"item": cube, "keys": {}})
        )
        .is_err()
    );
    assert_eq!(undo_depth(&b), depth);
}

#[test]
fn scene_info_reports_undo_steps_the_memory_budget_dropped() {
    let mut b = Bridge::new();
    for _ in 0..4 {
        call(&mut b, "primitive_add", json!({"shape": "cube"})).unwrap();
    }
    let info = call(&mut b, "scene_info", json!({"brief": true})).unwrap();
    assert_eq!(info["undo_dropped"], 0, "{info}");
    let before = undo_depth(&b);
    b.editor.trim_undo_memory_to(0);
    assert_eq!(undo_depth(&b), 1, "the newest step stays");
    let info = call(&mut b, "scene_info", json!({"brief": true})).unwrap();
    assert_eq!(info["undo_dropped"], before - 1);
}

/// `item_get` says how many polygons a smoothed mesh is drawn and rendered
/// with, not only how many its cage has.
#[test]
fn item_get_counts_a_smoothed_mesh_as_drawn() {
    let mut b = Bridge::new();
    call(&mut b, "primitive_add", json!({"shape": "cube"})).unwrap();
    let mesh = |b: &mut Bridge| call(b, "item_get", json!({})).unwrap()["mesh"].clone();
    assert!(mesh(&mut b).get("smoothed").is_none());
    call(
        &mut b,
        "subdivision_set",
        json!({"polygon_type": "catmull_clark", "catmull_clark_level": 2,
               "catmull_clark_render_level": 3}),
    )
    .unwrap();
    let mesh = mesh(&mut b);
    assert_eq!(mesh["faces"], 6);
    // Four quads a side, then each in four.
    assert_eq!(
        mesh["smoothed"],
        json!({"view_faces": 96, "render_faces": 384})
    );
}
