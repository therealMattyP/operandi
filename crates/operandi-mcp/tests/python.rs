//! `python_run` through the bridge (Python scripting): a script
//! keys a bouncing ball and builds a mesh, all one undo step; a Python
//! error is an error that leaves the scene as it was. Without the
//! `python` feature the tool says Python isn't in this build.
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

#[test]
fn python_run_is_listed() {
    let r = protocol::handle(
        &mut Bridge::new(),
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    )
    .unwrap();
    let tools = r["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "python_run"));
}

#[cfg(not(feature = "python"))]
#[test]
fn without_python_the_tool_says_so() {
    let e = call(
        &mut Bridge::new(),
        "python_run",
        json!({"code": "print(1)"}),
    )
    .unwrap_err();
    assert!(e.contains("Python isn't in this build"), "{e}");
}

#[cfg(feature = "python")]
#[test]
fn a_script_keys_a_ball_and_builds_a_mesh_in_one_step() {
    let mut b = Bridge::new();
    let undo = b.editor.history.undo.len();
    let out = call(
        &mut b,
        "python_run",
        json!({"code": "import operandi
operandi.run('mesh.new')
operandi.mesh_set([(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)], [[0, 1, 2, 3]])
ball = operandi.mesh_get()['item']
for frame, y in [(0, 2), (12, 0), (24, 2)]:
    operandi.set_time(frame)
    operandi.set_channel(ball, 'pos.Y', y)
    operandi.set_key(ball, 'pos.Y')
q = operandi.query('operandi.anim.query', frames='12')
print(q['channels'][0]['values']['12'])
"}),
    )
    .unwrap();
    assert_eq!(out["output"], "0.0\n");
    assert_eq!(
        b.editor.history.undo.len(),
        undo + 1,
        "the script is one step"
    );
}

#[cfg(feature = "python")]
#[test]
fn a_python_error_is_an_error_and_changes_nothing() {
    let mut b = Bridge::new();
    let before = b.editor.scene.clone();
    let e = call(
        &mut b,
        "python_run",
        json!({"code": "import operandi\nprint('made it here')\noperandi.run('mesh.new')\nraise RuntimeError('boom')"}),
    )
    .unwrap_err();
    assert!(
        e.contains("made it here") && e.contains("RuntimeError: boom"),
        "{e}"
    );
    assert_eq!(b.editor.scene, before);
    // And Python still runs.
    let ok = call(&mut b, "python_run", json!({"code": "print(2 + 2)"})).unwrap();
    assert_eq!(ok["output"], "4\n");
}

/// Agents reach the bridge's own calls from a script: they read a
/// transform, pick edges and run an interactive tool (Chamfer) without
/// leaving Python, and the whole script stays one undo step.
#[cfg(feature = "python")]
#[test]
fn a_script_reads_a_transform_picks_edges_and_chamfers() {
    let mut b = Bridge::new();
    let undo = b.editor.history.undo.len();
    let out = call(
        &mut b,
        "python_run",
        json!({"code": "import operandi
cube = operandi.put_items([{'kind': 'mesh', 'name': 'Cube', 'position': [1, 2, 3],
    'rotation': [0, 0.5, 0],
    'points': [(-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1)],
    'polygons': [[0,3,2,1],[4,5,6,7],[0,1,5,4],[2,3,7,6],[1,2,6,5],[0,4,7,3]]}])[0]
t = operandi.item_get(cube)['transform']
print(t['translation'], t['rotation'][1])
operandi.select('edge', item=cube, edges=[[4, 5], [5, 6], [6, 7], [7, 4]])
operandi.tool_run('edge.chamfer', {'chamfer': {'offset': 0.1}})
print(len(operandi.mesh_get(cube)['points']))
"}),
    )
    .unwrap();
    assert_eq!(out["output"], "[1.0, 2.0, 3.0] 0.5\n12\n");
    assert_eq!(b.editor.history.undo.len(), undo + 1, "one step");
}

/// A call scripts can't make is refused with the list of those they can.
#[cfg(feature = "python")]
#[test]
fn a_script_cannot_make_other_bridge_calls() {
    let e = call(
        &mut Bridge::new(),
        "python_run",
        json!({"code": "import operandi\noperandi._bridge('scene_new', {})"}),
    )
    .unwrap_err();
    assert!(e.contains("scene_new isn't a bridge call"), "{e}");
}
