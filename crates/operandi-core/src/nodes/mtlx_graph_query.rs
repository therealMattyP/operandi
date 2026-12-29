//! The node graph's reading commands on a Node Material's graph:
//! `operandi.graph.query`, `kinds` and `canConnect` with
//! `level:mtlx:<graph id>` or `level:mtlxgroup:<graph id>-n<k>`, and the
//! graphs `operandi.graph.levels` lists (NG-370..373). Built from
//! [`mtlx_graph::build`], so a script sees what the Schematic draws.

use serde_json::{Value, json};

use crate::Editor;
use crate::nodes::graph_layer_commands;
use crate::nodes::graph_model::{Direction, Node, NodeKey, NodeRole, PortRef};
use crate::nodes::mtlx_graph::{self, Address, GraphLevel, value_json};

type Args = serde_json::Map<String, Value>;

/// The graph level the arguments name; `None` when they name another kind.
pub fn level_of(a: &Args) -> Option<Result<Address, String>> {
    Address::parse(a.get("level")?.as_str()?)
}

/// Every graph a layer uses, for `graph.levels` (NG-50).
pub fn levels(e: &Editor) -> Vec<Value> {
    let tree = &e.scene.shader_tree;
    tree.node_graphs
        .graphs
        .iter()
        .filter(|g| !mtlx_graph::used_by(tree, g.id).is_empty())
        .map(|g| {
            let level = Address {
                graph: g.id,
                path: Vec::new(),
            };
            json!({
                "level": level.to_string(),
                "domain": "materials",
                "name": g.material.name,
                "pages": [format!("{level}/Workspace")],
            })
        })
        .collect()
}

fn ports_json(level: &GraphLevel, n: &Node, d: Direction) -> Vec<Value> {
    n.ports
        .iter()
        .filter(|p| p.direction == d)
        .map(|p| {
            let end = PortRef::new(n.key.clone(), &p.name);
            let mut v = json!({
                "name": p.name,
                "label": p.label,
                "type": p.ty.name(),
            });
            match p.channel() {
                Some(_) => {
                    v["bind"] = json!("channel");
                    v["channel"] = json!(end.to_string());
                }
                None => v["bind"] = json!("domain"),
            }
            if d == Direction::Input {
                let driven = level.graph.wires.iter().any(|w| w.to.whole() == end);
                v["driven"] = json!(driven);
                if let Some(own) = level.values.get(&end) {
                    v["value"] = value_json(&p.ty, &own.text);
                    v["set"] = json!(own.set);
                    if let Some(c) = &own.colorspace {
                        v["colorspace"] = json!(c);
                    }
                }
            }
            v
        })
        .collect()
}

fn node_json(level: &GraphLevel, n: &Node) -> Value {
    let locked = n.role == NodeRole::Locked;
    let mut v = json!({
        "key": n.key.to_string(),
        "kind": n.kind,
        "role": if locked { "locked" } else { "stored" },
        "name": n.label,
        "target": if locked { "level".into() } else { n.key.to_string() },
        "state": [if n.broken { "broken" } else { "enabled" }],
        "inputs": ports_json(level, n, Direction::Input),
        "outputs": ports_json(level, n, Direction::Output),
        "parent": "top",
    });
    if let Some(d) = &n.detail {
        v["detail"] = json!(d);
    }
    if let Some(reason) = level.broken.get(&n.key) {
        v["reason"] = json!(reason);
    }
    if let Some([x, y]) = level.places.get(&n.key) {
        v["layout"] = json!({ "x": x, "y": y });
    }
    v
}

/// `operandi.graph.query` on a graph level.
fn query(e: &Editor, address: &Address, a: &Args) -> Result<Value, String> {
    let level = mtlx_graph::build(&e.scene.shader_tree, address)?;
    let only: Option<Vec<NodeKey>> = a.get("nodes").and_then(Value::as_str).map(|t| {
        t.trim_matches(|c| c == '{' || c == '}')
            .split(',')
            .filter_map(|k| NodeKey::parse(k.trim()).ok())
            .collect()
    });
    let wanted = |k: &NodeKey| only.as_ref().is_none_or(|ks| ks.contains(k));
    let nodes: Vec<Value> = level
        .graph
        .nodes
        .iter()
        .filter(|n| wanted(&n.key))
        .map(|n| node_json(&level, n))
        .collect();
    let wires: Vec<Value> = level
        .graph
        .wires
        .iter()
        .filter(|w| wanted(&w.from.node) || wanted(&w.to.node))
        .map(|w| json!({ "from": w.from.to_string(), "to": w.to.to_string(), "locked": false }))
        .collect();
    let problems: Vec<Value> = level
        .problems
        .iter()
        .map(|p| json!({ "node": p.node.as_ref().map(NodeKey::to_string), "reason": p.reason }))
        .collect();
    let mut out = json!({
        "level": level.graph.level,
        "domain": "materials",
        "name": level.name,
        "readOnly": level.read_only.is_some(),
        "usedBy": level.used_by.iter().map(|id| format!("layer:{id}")).collect::<Vec<_>>(),
        "problems": problems,
        "nodes": nodes,
        "wires": wires,
        "groups": [],
        "nodegraphPorts": [],
        "refusals": [],
    });
    if let Some(reason) = &level.read_only {
        out["readOnlyReason"] = json!(reason);
    }
    Ok(out)
}

/// The nodes the Add menu offers.
fn kinds() -> Value {
    crate::nodes::graph_add_list::graph_kinds()
        .map(crate::nodes::material_graph_query::free_kind)
        .collect()
}

/// The reading commands' answers on a graph level; `None` for a level or a
/// command that isn't answered here.
pub fn answer(e: &Editor, name: &str, a: &Args) -> Option<Result<Value, String>> {
    let address = match level_of(a)? {
        Ok(at) => at,
        Err(err) => return Some(Err(err)),
    };
    Some(match name {
        "operandi.graph.query" => query(e, &address, a),
        "operandi.graph.kinds" => Ok(kinds()),
        "operandi.graph.canConnect" => return graph_layer_commands::can_connect(e, a),
        _ => return None,
    })
}
