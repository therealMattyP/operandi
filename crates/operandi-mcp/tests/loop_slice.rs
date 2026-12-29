//! `tool_run poly.loopSlice` (#2006): Loop Slice cuts several loops across
//! each edge ring in one call, one undo step, from the selection's rings
//! or from `slice.rings`; a refusal leaves the mesh as it was.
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

fn loop_slice(b: &mut Bridge, slice: Value) -> Result<Value, String> {
    call(
        b,
        "tool_run",
        json!({"tool": "poly.loopSlice", "params": {"slice": slice}}),
    )
}

fn mesh(b: &mut Bridge) -> Value {
    call(b, "mesh_get", json!({})).unwrap()
}

fn faces(b: &mut Bridge) -> usize {
    mesh(b)["faces"].as_array().unwrap().len()
}

fn undo_len(b: &mut Bridge) -> usize {
    b.editor.history.undo.len()
}

/// A unit cube in Polygon mode with nothing selected; returns one of its
/// edges.
fn cube(b: &mut Bridge) -> [u64; 2] {
    call(
        b,
        "primitive_add",
        json!({"shape": "cube", "params": {"position": [0, 0, 0]}}),
    )
    .unwrap();
    call(b, "select", json!({"mode": "polygon"})).unwrap();
    let e = &mesh(b)["edges"][0];
    [e[0].as_u64().unwrap(), e[1].as_u64().unwrap()]
}

fn refused(result: Result<Value, String>, words: &str) {
    let text = result.expect_err("the call is refused");
    assert!(text.contains(words), "{text}");
}

/// Count 3 on a selected edge: the ring's four sides become four strips
/// each, in one undo step.
#[test]
fn count_cuts_three_loops_on_the_selected_ring() {
    let mut b = Bridge::new();
    let edge = cube(&mut b);
    call(&mut b, "select", json!({"mode": "edge", "edges": [edge]})).unwrap();
    let undo = undo_len(&mut b);
    loop_slice(&mut b, json!({"count": 3})).unwrap();
    assert_eq!(faces(&mut b), 2 + 4 * 4);
    assert_eq!(undo_len(&mut b), undo + 1);
    call(&mut b, "undo", json!({})).unwrap();
    assert_eq!(faces(&mut b), 6);
}

/// Explicit rings work with nothing selected; positions place the loops.
#[test]
fn rings_and_positions_need_no_selection() {
    let mut b = Bridge::new();
    let edge = cube(&mut b);
    loop_slice(&mut b, json!({"rings": [edge], "positions": [0.25, 0.75]})).unwrap();
    assert_eq!(faces(&mut b), 2 + 4 * 3);
    // The new loops sit a quarter in from each end of the ring's edges:
    // every new point has a coordinate at +-0.25 along the cut axis.
    let m = mesh(&mut b);
    let points = m["vertices"].as_array().unwrap();
    assert_eq!(points.len(), 8 + 2 * 4);
    let quarter = |p: &Value| (0..3).any(|i| (p[i].as_f64().unwrap().abs() - 0.25).abs() < 1e-9);
    assert_eq!(points.iter().filter(|p| quarter(p)).count(), 8);
}

/// Two rings that cross inside a polygon (a cube's top is in both) are
/// refused as the tool refuses them, and change nothing.
#[test]
fn crossing_rings_are_refused() {
    let mut b = Bridge::new();
    cube(&mut b);
    let m = mesh(&mut b);
    let points = m["vertices"].as_array().unwrap();
    let edges = m["edges"].as_array().unwrap();
    let index = |v: &Value| v.as_u64().unwrap();
    // An edge running along `axis` only.
    let along = |axis: usize| -> [u64; 2] {
        let e = edges
            .iter()
            .find(|e| {
                let (p, q) = (
                    &points[index(&e[0]) as usize],
                    &points[index(&e[1]) as usize],
                );
                (0..3).all(|i| (i == axis) != (p[i] == q[i]))
            })
            .unwrap();
        [index(&e[0]), index(&e[1])]
    };
    let rings = json!([along(0), along(2)]);
    let undo = undo_len(&mut b);
    refused(
        loop_slice(&mut b, json!({"rings": rings, "count": 1})),
        "can't cross",
    );
    assert_eq!(faces(&mut b), 6);
    assert_eq!(undo_len(&mut b), undo);
}

/// Uniform re-spaces whatever positions it is given.
#[test]
fn uniform_mode_spaces_the_loops_evenly() {
    let mut b = Bridge::new();
    let edge = cube(&mut b);
    loop_slice(
        &mut b,
        json!({"rings": [edge], "positions": [0.1, 0.2, 0.3], "mode": "uniform"}),
    )
    .unwrap();
    let m = mesh(&mut b);
    let at = |v: f64| {
        m["vertices"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| (0..3).any(|i| (p[i].as_f64().unwrap() - v).abs() < 1e-9))
            .count()
    };
    // Loops at -0.25, 0 and 0.25 across the unit cube.
    assert_eq!(at(-0.25), 4);
    assert_eq!(at(0.25), 4);
}

/// No ring, bad values and unknown keys are refused and change nothing.
#[test]
fn refusals_leave_the_mesh_as_it_was() {
    let mut b = Bridge::new();
    let edge = cube(&mut b);
    let before = mesh(&mut b);
    let undo = undo_len(&mut b);
    refused(loop_slice(&mut b, json!({"count": 2})), "needs a ring");
    refused(
        loop_slice(&mut b, json!({"rings": [edge], "count": 0})),
        "count must be 1 to 100",
    );
    refused(
        loop_slice(
            &mut b,
            json!({"rings": [edge], "count": 2, "positions": [0.5]}),
        ),
        "not both",
    );
    refused(
        loop_slice(&mut b, json!({"rings": [edge], "positions": [1.5]})),
        "between 0 and 1",
    );
    refused(
        loop_slice(&mut b, json!({"rings": [edge], "mode": "size"})),
        "free, uniform or symmetry",
    );
    refused(
        loop_slice(&mut b, json!({"rings": [[0, 9999]]})),
        "no longer in the mesh",
    );
    refused(
        loop_slice(&mut b, json!({"rings": [edge], "number": [1, 0, 0]})),
        "no slice option",
    );
    assert_eq!(mesh(&mut b), before);
    assert_eq!(undo_len(&mut b), undo);
}

#[test]
fn tool_run_lists_loop_slice() {
    let tools = Bridge::tool_definitions();
    let run = tools.iter().find(|t| t["name"] == "tool_run").unwrap();
    let ids = run["inputSchema"]["properties"]["tool"]["anyOf"][0]["enum"].to_string();
    assert!(ids.contains("poly.loopSlice"), "{ids}");
    let slice = &run["inputSchema"]["properties"]["params"]["properties"]["slice"];
    for key in ["rings", "count", "positions"] {
        assert!(slice["properties"].get(key).is_some(), "{key}");
    }
}

/// Python reaches it through operandi.tool_run, as one undo step.
#[cfg(feature = "python")]
#[test]
fn python_runs_loop_slice() {
    let mut b = Bridge::new();
    let edge = cube(&mut b);
    let undo = undo_len(&mut b);
    let code = format!(
        "import operandi\noperandi.tool_run('poly.loopSlice', {{'slice': {{'rings': [[{}, {}]], 'count': 2}}}})\n",
        edge[0], edge[1]
    );
    call(&mut b, "python_run", json!({"code": code})).unwrap();
    assert_eq!(faces(&mut b), 2 + 4 * 3);
    assert_eq!(undo_len(&mut b), undo + 1);
}
