//! The `pymeshop_*` tools (Python Mesh Ops, operandi-core
//! meshop_python.rs): list, get, validate, set_code, channels, presets.
//! Without the `python` feature the code is still written and the op
//! says Python isn't in this build; with it, the whole loop runs: write,
//! see the error, fix, see the counts.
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

/// A bridge whose active mesh is a cube.
fn cube() -> Bridge {
    let mut b = Bridge::new();
    call(
        &mut b,
        "tool_run",
        json!({"tool": "prim.cube", "params": {"size": [1, 1, 1]}}),
    )
    .unwrap();
    b
}

#[test]
fn the_tools_are_listed_and_the_reading_ones_edit_nothing() {
    let r = protocol::handle(
        &mut Bridge::new(),
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    )
    .unwrap();
    let names: Vec<&str> = r["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for t in [
        "pymeshop_channels",
        "pymeshop_get",
        "pymeshop_list",
        "pymeshop_presets",
        "pymeshop_set_code",
        "pymeshop_validate",
    ] {
        assert!(names.contains(&t), "{t} missing");
    }
    for t in [
        "pymeshop_get",
        "pymeshop_list",
        "pymeshop_presets",
        "pymeshop_validate",
    ] {
        assert!(protocol::NON_EDITING_TOOLS.contains(&t), "{t}");
    }
}

#[test]
fn presets_list_and_fetch() {
    let mut b = Bridge::new();
    let all = call(&mut b, "pymeshop_presets", json!({})).unwrap();
    let names: Vec<&str> = all["presets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"Pyramid") && names.contains(&"Fish Scales"),
        "{names:?}"
    );
    let p = call(&mut b, "pymeshop_presets", json!({"name": "pyramid"})).unwrap();
    assert!(
        p["code"]
            .as_str()
            .unwrap()
            .contains("def run(mesh, channels):")
    );
    assert_eq!(p["channels"][0]["name"], "width");
    let e = call(&mut b, "pymeshop_presets", json!({"name": "nope"})).unwrap_err();
    assert!(e.contains("No preset"), "{e}");
}

#[test]
fn set_code_adds_an_op_with_its_channels_in_one_undo_step() {
    let mut b = cube();
    let undo = b.editor.history.undo.len();
    let out = call(&mut b, "pymeshop_set_code", json!({"preset": "Pyramid"})).unwrap();
    assert_eq!(out["created"], true);
    assert_eq!(out["approved"], true);
    assert_eq!(out["channels_added"], json!(["width", "height", "sides"]));
    assert_eq!(b.editor.history.undo.len(), undo + 1, "one undo step");
    let op = out["op"].as_str().unwrap().to_owned();
    // It is listed, and get shows code and channels.
    let list = call(&mut b, "pymeshop_list", json!({})).unwrap();
    assert_eq!(list["ops"][0]["op"], op);
    assert_eq!(
        list["ops"][0]["channels"],
        json!(["width", "height", "sides"])
    );
    let got = call(
        &mut b,
        "pymeshop_get",
        json!({"op": op, "include_help": true}),
    )
    .unwrap();
    assert!(got["code"].as_str().unwrap().contains("Pyramid"));
    assert_eq!(got["channels"][2]["value"], 4);
    assert!(
        got["help"]
            .as_str()
            .unwrap()
            .contains("run(mesh, channels)")
    );
    // A second call works on the same op (the only one on the mesh).
    let again = call(
        &mut b,
        "pymeshop_set_code",
        json!({"code": "def run(mesh, channels):\n    return mesh\n"}),
    )
    .unwrap();
    assert_eq!(again["op"], op);
    assert_eq!(again["created"], false);
    // Undo takes the whole first call back: no op.
    call(&mut b, "undo", json!({"count": 2})).unwrap();
    let list = call(&mut b, "pymeshop_list", json!({})).unwrap();
    assert_eq!(list["ops"], json!([]));
}

#[test]
fn approve_false_leaves_the_script_waiting() {
    let mut b = cube();
    let out = call(
        &mut b,
        "pymeshop_set_code",
        json!({"preset": "Jitter", "approve": false}),
    )
    .unwrap();
    assert_eq!(out["approved"], false);
    assert!(
        out["error"].as_str().unwrap().contains("Not approved"),
        "{out}"
    );
    assert_eq!(out["result"]["points"], 8, "the cube passes through");
    // Approving the code that is there.
    let out = call(&mut b, "pymeshop_set_code", json!({"approve": true})).unwrap();
    assert_eq!(out["approved"], true);
}

#[test]
fn channels_are_set_changed_and_removed() {
    let mut b = cube();
    let op = call(&mut b, "pymeshop_set_code", json!({"preset": "Pyramid"})).unwrap()["op"]
        .as_str()
        .unwrap()
        .to_owned();
    let out = call(
        &mut b,
        "pymeshop_channels",
        json!({"op": op, "set": [
            {"name": "sides", "value": 6},
            {"name": "offset", "type": "xyz", "value": [0, 1, 0], "label": "Offset"}
        ], "remove": ["height"]}),
    )
    .unwrap();
    let names: Vec<&str> = out["channels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["width", "sides", "offset"]);
    assert_eq!(out["channels"][1]["value"], 6);
    // Wrong values are refused and change nothing.
    let e = call(
        &mut b,
        "pymeshop_channels",
        json!({"op": op, "set": [{"name": "sides", "value": 2.5}]}),
    )
    .unwrap_err();
    assert!(e.contains("whole number"), "{e}");
    let e = call(
        &mut b,
        "pymeshop_channels",
        json!({"op": op, "remove": ["nope"]}),
    )
    .unwrap_err();
    assert!(e.contains("no channel"), "{e}");
    // sync brings back what the header declares and drops the rest.
    let out = call(&mut b, "pymeshop_channels", json!({"op": op, "sync": true})).unwrap();
    let names: Vec<&str> = out["channels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["width", "sides", "height"]);
}

#[test]
fn an_unknown_or_missing_op_is_a_clear_error() {
    let mut b = cube();
    let e = call(&mut b, "pymeshop_get", json!({})).unwrap_err();
    assert!(e.contains("has no Python Mesh Op"), "{e}");
    let e = call(&mut b, "pymeshop_get", json!({"op": "op:1:99"})).unwrap_err();
    assert!(e.contains("isn't a Python Mesh Op"), "{e}");
}

#[cfg(not(feature = "python"))]
#[test]
fn without_python_the_code_is_kept_and_the_op_says_why_it_cannot_run() {
    let mut b = cube();
    let out = call(&mut b, "pymeshop_set_code", json!({"preset": "Pyramid"})).unwrap();
    assert_eq!(out["checked"], false);
    assert!(
        out["error"]
            .as_str()
            .unwrap()
            .contains("Python isn't in this build"),
        "{out}"
    );
    let e = call(&mut b, "pymeshop_validate", json!({"code": "x"})).unwrap_err();
    assert!(e.contains("Python isn't in this build"), "{e}");
    let list = call(&mut b, "pymeshop_list", json!({})).unwrap();
    assert_eq!(list["python"]["available"], false);
}

#[cfg(feature = "python")]
#[test]
fn the_loop_write_see_the_error_fix_see_the_counts() {
    let mut b = cube();
    // A refused script changes nothing.
    let undo = b.editor.history.undo.len();
    let e = call(
        &mut b,
        "pymeshop_set_code",
        json!({"code": "import os\ndef run(mesh, channels):\n    pass\n"}),
    )
    .unwrap_err();
    assert!(
        e.contains("import 'os'") && e.contains("not written"),
        "{e}"
    );
    assert_eq!(b.editor.history.undo.len(), undo);
    // validate says the same without writing.
    let v = call(
        &mut b,
        "pymeshop_validate",
        json!({"code": "import os\ndef run(mesh, channels):\n    return channels['size']\n"}),
    )
    .unwrap();
    assert_eq!(v["refused"], true);
    assert_eq!(v["channels_used"], json!(["size"]));
    // A runtime error comes back with its traceback; the cube passes through.
    let out = call(
        &mut b,
        "pymeshop_set_code",
        json!({"code": "def run(mesh, channels):\n    return mesh.points[100]\n"}),
    )
    .unwrap();
    assert_eq!(out["ok"], false);
    let error = out["error"].as_str().unwrap();
    assert!(
        error.contains("line 2") && error.contains("IndexError"),
        "{error}"
    );
    assert_eq!(out["result"]["points"], 8);
    // Fixed: the pyramid's counts, and what it printed.
    let code = format!(
        "{}\nprint('sides', 4)\n",
        operandi_core::meshop_python::preset("Pyramid")
            .unwrap()
            .code
    );
    let out = call(&mut b, "pymeshop_set_code", json!({"code": code})).unwrap();
    assert_eq!(out["ok"], true, "{out}");
    assert_eq!(out["input"], json!({"points": 8, "polygons": 6}));
    assert_eq!(out["result"], json!({"points": 5, "polygons": 5}));
    assert_eq!(out["printed"], "sides 4");
    // A channel change re-runs it.
    let out = call(
        &mut b,
        "pymeshop_channels",
        json!({"set": [{"name": "sides", "value": 8}]}),
    )
    .unwrap();
    assert_eq!(out["result"], json!({"points": 9, "polygons": 9}));
    assert_eq!(out["ok"], true);
}

#[test]
fn help_lists_notes_reads_one_and_searches() {
    let mut b = Bridge::new();
    let all = call(&mut b, "pymeshop_help", json!({})).unwrap();
    assert!(
        all["help"]
            .as_str()
            .unwrap()
            .contains("run(mesh, channels)")
    );
    assert!(all["help"].as_str().unwrap().contains("Sandbox"));
    assert_eq!(
        all["notes"],
        json!(["api", "channels", "lessons", "motion"])
    );
    let motion = call(&mut b, "pymeshop_help", json!({"note": "motion"})).unwrap();
    assert!(motion["text"].as_str().unwrap().contains("state_reset"));
    let note = call(&mut b, "pymeshop_help", json!({"note": "Channels"})).unwrap();
    assert!(note["text"].as_str().unwrap().contains("# channels:"));
    let hits = call(&mut b, "pymeshop_help", json!({"query": "winding closed"})).unwrap();
    assert!(!hits["hits"].as_array().unwrap().is_empty());
    let e = call(&mut b, "pymeshop_help", json!({"note": "nope"})).unwrap_err();
    assert!(e.contains("No note"), "{e}");
}

#[test]
fn set_code_links_input_items() {
    let mut b = cube();
    let cube_item = b.editor.scene.selection.item.unwrap();
    // A second mesh to read.
    call(&mut b, "command_run", json!({"command": "mesh.new"})).unwrap();
    let other = b.editor.scene.selection.item.unwrap();
    assert_ne!(other, cube_item);
    let out = call(
        &mut b,
        "pymeshop_set_code",
        json!({"item": cube_item, "preset": "Replicator Merge", "inputs": [other]}),
    )
    .unwrap();
    let got = call(&mut b, "pymeshop_get", json!({"op": out["op"]})).unwrap();
    assert_eq!(got["op"], out["op"]);
    let values = &b
        .editor
        .scene
        .item(cube_item)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops[0]
        .kind
        .values();
    assert_eq!(values["sources"], json!([other]));
    // Not itself, not a missing item.
    let e = call(
        &mut b,
        "pymeshop_set_code",
        json!({"op": out["op"], "inputs": [cube_item]}),
    )
    .unwrap_err();
    assert!(e.contains("isn't another mesh item"), "{e}");
}
