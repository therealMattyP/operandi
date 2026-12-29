//! Single Instancer copies over MCP (RP2-Q13): item_get lists the copies
//! and the picked ones, pickCopies picks them, tool_run moves the picked
//! copies, and replicator.set merge changes one copy's override.
use glam::DVec3;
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

/// A cube copied onto three points along X, 2 m apart.
fn instancer() -> (Bridge, u64, u64) {
    let mut b = Bridge::new();
    call(&mut b, "primitive_add", json!({"shape": "cube"})).unwrap();
    let cube = b.editor.scene.selection.item.unwrap();
    let cloud = create(&mut b, "mesh");
    b.editor.scene.item_mut(cloud).unwrap().mesh = operandi_core::Mesh {
        vertices: vec![DVec3::ZERO, DVec3::new(2., 0., 0.), DVec3::new(4., 0., 0.)],
        ..Default::default()
    }
    .into();
    let rep = create(&mut b, "replicator");
    command(
        &mut b,
        "operandi.replicator.set",
        json!({"item": rep, "settings": {"point_source": cloud, "prototype": cube}}),
    )
    .unwrap();
    (b, rep, cube)
}

fn copies(b: &mut Bridge, rep: u64) -> Value {
    call(b, "item_get", json!({"item": rep, "copies": true})).unwrap()
}

#[test]
fn item_get_lists_the_copies_and_the_pick() {
    let (mut b, rep, cube) = instancer();
    let got = copies(&mut b, rep);
    assert_eq!(got["copies"]["count"], 3);
    let list = got["copies"]["list"].as_array().unwrap();
    assert_eq!(list[1]["id"], 1);
    assert_eq!(list[1]["source"], cube);
    assert_eq!(list[1]["position"], json!([2.0, 0.0, 0.0]));
    assert_eq!(got["picked_copies"], json!([]));
    command(
        &mut b,
        "operandi.replicator.pickCopies",
        json!({"item": rep, "ids": [1, 2]}),
    )
    .unwrap();
    assert_eq!(copies(&mut b, rep)["picked_copies"], json!([1, 2]));
    // Not an Instancer: copies is refused, not ignored.
    let err = call(&mut b, "item_get", json!({"item": cube, "copies": true})).unwrap_err();
    assert!(err.contains("Instancer"), "{err}");
}

#[test]
fn tool_run_moves_the_picked_copy_and_merge_sets_an_override() {
    let (mut b, rep, _) = instancer();
    command(
        &mut b,
        "operandi.replicator.pickCopies",
        json!({"item": rep, "ids": [2]}),
    )
    .unwrap();
    call(
        &mut b,
        "tool_run",
        json!({"tool": "TransformMove", "params": {"delta": [0.0, 1.0, 0.0]}}),
    )
    .unwrap();
    let got = copies(&mut b, rep);
    let list = got["copies"]["list"].as_array().unwrap();
    assert_eq!(list[2]["position"], json!([4.0, 1.0, 0.0]));
    assert_eq!(list[0]["position"], json!([0.0, 0.0, 0.0]));
    // One copy's override by script: hide copy 0.
    command(
        &mut b,
        "operandi.replicator.set",
        json!({"item": rep, "merge": true, "settings": {"overrides": {"0": {"hidden": true}}}}),
    )
    .unwrap();
    let got = copies(&mut b, rep);
    assert_eq!(got["copies"]["count"], 2);
    let list = got["copies"]["list"].as_array().unwrap();
    assert!(
        list.iter()
            .any(|c| c["id"] == 0 && c["hidden"] == json!(true))
    );
}

/// Python reaches the same: list the copies, pick one, move it, and set
/// another copy's override.
#[cfg(feature = "python")]
#[test]
fn a_script_lists_picks_moves_and_overrides_copies() {
    let (mut b, rep, _) = instancer();
    let code = format!(
        "import operandi
rep = {rep}
print(len(operandi.instancer_copies(rep)))
operandi.pick_copies(rep, [1])
operandi.tool_run('TransformMove', {{'delta': [0, 0, 2]}})
operandi.copy_set(rep, 0, scale=[2, 2, 2])
c = operandi.instancer_copies(rep)
print(c[1]['position'], c[0]['scale'], operandi.item_get(rep)['picked_copies'])
"
    );
    let out = call(&mut b, "python_run", json!({ "code": code })).unwrap();
    assert_eq!(
        out["output"], "3\n[2.0, 0.0, 2.0] [2.0, 2.0, 2.0] [1]\n",
        "{out}"
    );
}

/// The point stream reaches the list: a cloud's colour map and a
/// `time_offset` weight map show on each copy, as named attributes too.
#[test]
fn item_get_lists_each_copys_point_values() {
    let (mut b, rep, _) = instancer();
    let cloud = b
        .editor
        .scene
        .item(rep)
        .unwrap()
        .replicator
        .as_ref()
        .unwrap()
        .point_source;
    let mesh = &mut b.editor.scene.item_mut(cloud).unwrap().mesh;
    mesh.attributes
        .point_weights
        .insert("time_offset".into(), [(1, 0.5)].into_iter().collect());
    mesh.attributes.point_colors.insert(
        "color".into(),
        [(2, glam::DVec4::new(1., 0., 0., 1.))]
            .into_iter()
            .collect(),
    );
    let got = copies(&mut b, rep);
    let list = got["copies"]["list"].as_array().unwrap();
    assert!(list[0].get("time_offset").is_none(), "{}", list[0]);
    assert_eq!(list[1]["time_offset"], 0.5);
    assert_eq!(list[1]["time_scale"], 1.0);
    assert_eq!(list[2]["color"], json!([1.0, 0.0, 0.0]));
    assert_eq!(list[2]["attributes"]["color"], json!([1.0, 0.0, 0.0]));
    let random = list[0]["random"].as_f64().unwrap();
    assert!((0.0..=1.0).contains(&random));
}
