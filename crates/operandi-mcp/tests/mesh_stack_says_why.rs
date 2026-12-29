//! Building with Mesh Operations through the bridge: a step whose
//! selection picks nothing says so, command_help knows the step and
//! selection types, and a refused polygon is explained. Found building
//! models through the bridge (skills test, 2026-12-24).
use operandi_mcp::Bridge;
use serde_json::{Value, json};

fn call(b: &mut Bridge, tool: &str, args: Value) -> Value {
    b.call(tool, &args)
        .unwrap_or_else(|e| panic!("{tool}: {e}"))
}

fn command(b: &mut Bridge, name: &str, args: Value) -> Value {
    call(b, "command_run", json!({"command": name, "args": args}))
}

/// A cube step and a Polygon Bevel step above it; their addresses.
fn cube_and_bevel(b: &mut Bridge) -> [String; 2] {
    command(b, "mesh.new", json!({}));
    command(b, "meshop.create", json!({"type": "prim.cube.item"}));
    command(b, "meshop.create", json!({"type": "poly.bevel.item"}));
    let steps = call(b, "item_get", json!({}))["mesh_stack"].clone();
    [0, 1].map(|n| steps[n]["op"].as_str().unwrap().to_owned())
}

/// The bevel step's status, as item_get answers it.
fn bevel_status(b: &mut Bridge) -> String {
    call(b, "item_get", json!({}))["mesh_stack"][1]["status"].to_string()
}

#[test]
fn a_rule_that_picks_nothing_is_reported() {
    let mut b = Bridge::new();
    let [_, bevel] = cube_and_bevel(&mut b);
    command(
        &mut b,
        "selop.create",
        json!({"type": "operandi.vertexCount.selop", "item": bevel}),
    );
    command(
        &mut b,
        "selop.edit",
        json!({"item": bevel, "index": 0, "values": {"min": 7, "max": 9}}),
    );
    let status = bevel_status(&mut b);
    assert!(status.contains("picks no polygons"), "{status}");
    // One that picks something says nothing.
    command(
        &mut b,
        "selop.edit",
        json!({"item": bevel, "index": 0, "values": {"min": 4, "max": 4}}),
    );
    let status = bevel_status(&mut b);
    assert!(!status.contains("picks no"), "{status}");
}

#[test]
fn a_group_the_source_step_does_not_make_is_named() {
    let mut b = Bridge::new();
    let [cube, bevel] = cube_and_bevel(&mut b);
    let source: u64 = cube.rsplit(':').next().unwrap().parse().unwrap();
    command(
        &mut b,
        "selop.create",
        json!({"type": "previous.selop", "item": bevel}),
    );
    let mut pick = |name: &str| {
        command(
            &mut b,
            "selop.edit",
            json!({"item": bevel, "index": 0, "values": {"source": source, "name": name}}),
        );
        bevel_status(&mut b)
    };
    let status = pick("Top");
    assert!(status.contains("“Top”"), "{status}");
    assert!(
        status.contains("caps") && status.contains("sides"),
        "{status}"
    );
    let status = pick("caps");
    assert!(!status.contains("picks no"), "{status}");
}

#[test]
fn command_help_knows_mesh_operation_types() {
    let mut b = Bridge::new();
    let help = call(&mut b, "command_help", json!({"command": "curve.sweep"}));
    assert_eq!(help["meshop_type"], "curve.sweep");
    let values = help["values"].as_array().unwrap();
    let flip = values.iter().find(|v| v["name"] == "flip").unwrap();
    assert_eq!(flip["type"], "boolean", "{help}");
    // Every type meshop.create lists has an entry.
    let all = call(&mut b, "command_help", json!({"command": "meshop.create"}));
    for t in all["types"].as_array().unwrap() {
        let one = call(&mut b, "command_help", json!({"command": t["type"]}));
        assert_eq!(one["meshop_type"], t["type"]);
    }
}

#[test]
fn command_help_knows_selection_types() {
    let mut b = Bridge::new();
    let all = call(&mut b, "command_help", json!({"command": "selop.create"}));
    let types = all["types"].as_array().unwrap();
    for id in [
        "index.selop.item",
        "previous.selop",
        "operandi.edgeAngle.selop",
        "operandi.group.selop",
    ] {
        assert_eq!(types.iter().filter(|t| t["type"] == id).count(), 1, "{id}");
    }
    for t in types {
        let one = call(&mut b, "command_help", json!({"command": t["type"]}));
        assert_eq!(one["selop_type"], t["type"]);
    }
    let angle = call(
        &mut b,
        "command_help",
        json!({"command": "operandi.edgeAngle.selop"}),
    );
    assert_eq!(angle["defaults"]["min"], 30.0);
    assert!(angle["about"].as_str().unwrap().contains("degrees"));
    let why = b
        .call("command_help", &json!({"command": "no.such.thing"}))
        .unwrap_err();
    assert!(why.contains("no.such.thing"), "{why}");
}

#[test]
fn a_refused_polygon_says_which_points_and_why() {
    let mut b = Bridge::new();
    command(&mut b, "mesh.new", json!({}));
    let mut refused = |points: Value, polygon: Value| {
        b.call(
            "command_run",
            &json!({"command": "operandi.mesh.setData",
                    "args": {"points": points, "polygons": [polygon]}}),
        )
        .unwrap_err()
    };
    let line = refused(json!([[0, 0, 0], [1, 0, 0], [2, 0, 0]]), json!([0, 1, 2]));
    assert!(line.contains("[0, 1, 2]"), "{line}");
    assert!(line.contains("one line"), "{line}");
    let same = refused(json!([[0, 0, 0], [1, 0, 0], [1, 0, 0]]), json!([0, 1, 2]));
    assert!(
        same.contains("points 1 and 2 are at the same place"),
        "{same}"
    );
    let missing = refused(json!([[0, 0, 0], [1, 0, 0], [0, 1, 0]]), json!([0, 1, 5]));
    assert!(missing.contains('5'), "{missing}");
}
