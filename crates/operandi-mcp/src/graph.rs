//! The node graph's read tools (node graph 1.9c, NG-392): `graph_query`,
//! `graph_kinds`, `graph_types` and `graph_can_connect` answer what the
//! `operandi.graph.*` reading commands answer, as JSON, so an agent can
//! read a graph, check a wire and then make it with `command_run`
//! (`operandi.graph.connect`, one undo step).

use crate::bridge::Result;
use operandi_core::Editor;
use serde_json::{Map, Value, json};

/// Each tool and the command it reads, with its arguments.
const TOOLS: [(&str, &str, &[&str]); 4] = [
    (
        "graph_can_connect",
        "operandi.graph.canConnect",
        &["level", "from", "to"],
    ),
    ("graph_kinds", "operandi.graph.kinds", &["level"]),
    (
        "graph_query",
        "operandi.graph.query",
        &["level", "page", "nodes", "live"],
    ),
    ("graph_types", "operandi.graph.types", &["level"]),
];

/// Whether `name` is one of these tools.
pub fn is_graph_tool(name: &str) -> bool {
    TOOLS.iter().any(|(tool, _, _)| *tool == name)
}

/// Answers one graph read tool; the scene and history stay as they were.
pub fn call(e: &Editor, name: &str, args: &Map<String, Value>) -> Result<Value> {
    let (_, command, keys) = TOOLS
        .iter()
        .find(|(tool, _, _)| *tool == name)
        .ok_or_else(|| format!("Unknown tool {name}"))?;
    crate::commands::check_keys(name, args, keys)?;
    let answer = operandi_core::command_exec::answer(e, command, args)
        .ok_or_else(|| format!("{command} gave no answer"))??;
    serde_json::from_str(&answer).map_err(|err| err.to_string())
}

fn def(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({"name": name, "description": description, "inputSchema": {
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    }})
}

/// The tools' definitions for tools/list.
pub fn definitions() -> Vec<Value> {
    let level = json!({"type": "string", "description": "The level: rig (the only one so far)."});
    let port = |what: &str| json!({"type": "string", "description": format!("The {what} port, <node>.<port> (item:3.pos.X, piece:7.A), or {{name:<node name>.<port>}}.")});
    vec![
        def(
            "graph_query",
            "Read a node graph level: its nodes (key, kind, name, state, parent group, typed input and output ports with their channel and own value), its wires as <node>.<port> pairs, its groups and nodegraph ports. page (a page name, rig/<name> or its id) adds each node's place and the ports that lead to other pages; nodes reads only those nodes and their wires; live adds each port's value at the current frame. The same answer as command_run operandi.graph.query.",
            json!({
                "level": level,
                "page": {"type": "string", "description": "A page: its name, rig/<name> or its id."},
                "nodes": {"type": "string", "description": "Only these nodes: {item:3,piece:7} or {name:Arm}."},
                "live": {"type": "boolean", "description": "Add each port's live value."},
            }),
            &[],
        ),
        def(
            "graph_kinds",
            "The kinds of node a level's Add menu makes (operandi.graph.add kind:), with the inputs and outputs a new one has and their types.",
            json!({"level": level}),
            &[],
        ),
        def(
            "graph_types",
            "A level's port types: their parts and what each connects to.",
            json!({"level": level}),
            &[],
        ),
        def(
            "graph_can_connect",
            "Check a wire without making it: ok, the line it would run and the wire it would replace, or the reason it is refused, in the Schematic's own words. Make it with command_run operandi.graph.connect.",
            json!({"level": level, "from": port("output"), "to": port("input")}),
            &["from", "to"],
        ),
    ]
}
