//! The node graph's reading commands on a material level (node graph 3.1,
//! #1398): `operandi.graph.query`, `kinds` and `canConnect` with
//! `level:material:<group id>`, and the material levels `graph.levels`
//! lists. Built from [`material_graph::build`], the same board the canvas
//! draws, so a script sees what the user sees (NG-370). All quiet.

use serde_json::{Value, json};

use crate::Editor;
use crate::material_graph::{self, key_of, view_name};
use crate::node_view::{self, NodeEdit};
use crate::nodes::graph_model::{Direction, Node, NodeRole};
use crate::shader_tree::{NodeId, NodeKind, ShaderTree};

type Args = serde_json::Map<String, Value>;

/// The Material Group a `material:<id>` level names, `None` when the level
/// isn't a material level (the caller treats it as before). A material
/// level that names no Material Group is an error.
pub fn level_group(e: &Editor, a: &Args) -> Option<Result<NodeId, String>> {
    let text = a.get("level")?.as_str()?.trim();
    let id = text.strip_prefix("material:")?;
    Some(
        id.parse::<NodeId>()
            .ok()
            .filter(|g| is_group(&e.scene.shader_tree, *g))
            .ok_or_else(|| format!("No Material Group {id}: give material:<group layer id>")),
    )
}

fn is_group(tree: &ShaderTree, id: NodeId) -> bool {
    matches!(tree.get(id).map(|n| &n.kind), Some(NodeKind::Group(_)))
}

/// Every material level, for `graph.levels` (NG-50). A board is one page.
pub fn levels(e: &Editor) -> Vec<Value> {
    let tree = &e.scene.shader_tree;
    tree.nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::Group(_)))
        .map(|n| {
            let level = material_graph::level(n.id);
            json!({
                "level": level,
                "domain": "materials",
                "name": n.name,
                "pages": [format!("{level}/Workspace")],
            })
        })
        .collect()
}

fn role_word(role: NodeRole) -> &'static str {
    match role {
        NodeRole::Stored => "stored",
        NodeRole::Reference => "reference",
        NodeRole::Locked => "locked",
    }
}

fn ports_json(n: &Node, d: Direction) -> Vec<Value> {
    let key = n.key.to_string();
    n.ports
        .iter()
        .filter(|p| p.direction == d)
        .map(|p| {
            let mut v = json!({
                "name": p.name,
                "label": p.label,
                "type": p.ty.name(),
            });
            match p.channel() {
                Some(c) => {
                    v["bind"] = json!("channel");
                    v["channel"] = json!(format!("{key}.{c}"));
                }
                None => v["bind"] = json!("domain"),
            }
            v
        })
        .collect()
}

/// What a node stands for (NG-14): a layer, or the level for locked ones.
fn target_json(n: &Node) -> String {
    match n.kind.as_str() {
        "mix" | "output" => "level".into(),
        _ => n.key.to_string(),
    }
}

/// `operandi.graph.query` on a material level.
pub fn query(e: &Editor, group: NodeId, a: &Args) -> Result<Value, String> {
    let tree = &e.scene.shader_tree;
    let graph = material_graph::build(tree, group).ok_or("Not a Material Group")?;
    let views = tree.group_nodes(group);
    let only: Option<Vec<String>> = a.get("nodes").and_then(Value::as_str).map(|t| {
        t.trim_matches(|c| c == '{' || c == '}')
            .split(',')
            .map(|k| key_of(&view_name(k)))
            .filter(|k| !k.is_empty())
            .collect()
    });
    let wanted = |k: &str| only.as_ref().is_none_or(|ks| ks.iter().any(|x| x == k));
    let board = tree.board(group).unwrap_or_default();
    let nodes: Vec<Value> = graph
        .nodes
        .iter()
        .filter(|n| wanted(&n.key.to_string()))
        .map(|n| {
            let view = view_name(&n.key.to_string());
            let b = board.get(&view);
            let removed = views.is_some_and(|g| g.removed.contains(&view));
            let mut state = vec![if b.is_some_and(|b| b.dimmed) {
                "dimmed"
            } else {
                "enabled"
            }];
            if b.is_some_and(|b| b.hidden) {
                state.push("hidden");
            }
            let mut v = json!({
                "key": n.key.to_string(),
                "kind": n.kind,
                "role": role_word(n.role),
                "name": n.label,
                "target": target_json(n),
                "state": state,
                "onPage": !removed,
                "inputs": ports_json(n, Direction::Input),
                "outputs": ports_json(n, Direction::Output),
                "parent": "top",
            });
            if let Some(at) = b.and_then(|b| b.at) {
                v["layout"] = json!({ "x": at[0], "y": at[1] });
            }
            v
        })
        .collect();
    // The stack's wires are the tree's (NE-05): locked.
    let locked = |from: &str, to: &str| {
        board.links.iter().any(|l| {
            l.locked
                && format!("{}.{}", key_of(&l.from), l.output) == from
                && format!("{}.{}", key_of(&l.to), l.input) == to
        })
    };
    let wires: Vec<Value> = graph
        .wires
        .iter()
        .filter(|w| wanted(&w.from.node.to_string()) || wanted(&w.to.node.to_string()))
        .map(|w| {
            json!({
                "from": w.from.to_string(),
                "to": w.to.to_string(),
                "locked": locked(&w.from.to_string(), &w.to.to_string()),
            })
        })
        .collect();
    Ok(json!({
        "level": material_graph::level(group),
        "domain": "materials",
        "readOnly": false,
        "nodes": nodes,
        "wires": wires,
        "groups": [],
        "nodegraphPorts": [],
        "refusals": [],
    }))
}

/// `operandi.graph.kinds` on a material level (NG-170): layers are added
/// in the Shader Tree and referenced here; the free nodes come from the
/// Add menu, each with the ports a new one has.
pub fn kinds() -> Value {
    let mut list = vec![json!({
        "kind": "layer",
        "name": "Layer",
        "note": "A reference to a Shader Tree layer of this Material Group (NG-12): add the layer in the Shader Tree; its channels are the ports.",
    })];
    list.extend(node_view::CATALOG.iter().map(free_kind));
    list.extend(kit_kinds());
    Value::Array(list)
}

/// A free node of the Add menu, with the ports a new one has.
pub(crate) fn free_kind(k: &node_view::Kind) -> Value {
    let inputs: Vec<Value> = crate::nodes::graph_add_list::definition(k)
        .map(|d| {
            d.inputs
                .iter()
                .map(|p| json!({ "name": p.name, "type": material_graph::port_type(&p.ty).name() }))
                .collect()
        })
        .unwrap_or_default();
    json!({
        "kind": format!("free:{}:{}", k.category, k.ty),
        "name": k.label,
        "menu": k.menu,
        "inputs": inputs,
        "outputs": [{ "name": "out", "type": material_graph::port_type(k.ty).name() }],
    })
}

/// The turned-on kits' material kinds (#1412): layers added with
/// `operandi.shader.create <kit>.<name>`, whose kit ports and, for a node
/// kind, output show on the board.
fn kit_kinds() -> Vec<Value> {
    crate::shader_tree::ShaderTree::kit_kinds()
        .into_iter()
        .map(|k| {
            let inputs: Vec<Value> = k
                .fields
                .iter()
                .filter_map(|f| {
                    let ty = f.port.as_deref()?;
                    Some(json!({ "name": crate::kit_links::kit_channel(&f.key), "type": ty }))
                })
                .collect();
            let outputs: Vec<Value> = k
                .output
                .iter()
                .map(|ty| json!({ "name": "out", "type": ty }))
                .collect();
            json!({
                "kind": "layer",
                "name": k.label,
                "create": format!("operandi.shader.create {}", k.id),
                "node": k.output.is_some(),
                "inputs": inputs,
                "outputs": outputs,
            })
        })
        .collect()
}

/// A port address `<node>.<port>` as a board name and port. The node ends
/// at the first dot: a part follows its port (`free:Noise.out.g`), and a
/// texture setting's key has a dot of its own (`layer:5.texture.color`).
fn split(text: &str) -> Result<(String, String), String> {
    let (node, port) = text
        .trim()
        .split_once('.')
        .filter(|(n, p)| !n.is_empty() && !p.is_empty())
        .ok_or_else(|| format!("A port is <node>.<port>, such as free:Noise.out, not {text}"))?;
    Ok((view_name(node), port.to_owned()))
}

/// `operandi.graph.canConnect` on a material level (NG-22, NG-34): the
/// connect is tried on a copy of the Shader Tree, so the answer and the
/// reason are the board's own (NG-403).
pub fn can_connect(e: &Editor, group: NodeId, a: &Args) -> Result<Value, String> {
    let text = |k: &str| {
        a.get(k)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("Give {k} (<node>.<port>)"))
    };
    let (from, output) = split(text("from")?)?;
    let (to_node, input) = split(text("to")?)?;
    let target = crate::node_view_commands::parse_target(&format!("{to_node}.{input}"))?;
    let tree = &e.scene.shader_tree;
    let old = tree
        .group_nodes(group)
        .and_then(|g| g.wire_into(&target))
        .map(|w| format!("{}.{}", key_of(&w.from), w.output));
    let same = old.as_deref() == Some(&format!("{}.{output}", key_of(&from)));
    if same {
        return Ok(json!({ "ok": false, "reason": "Those ports are already wired" }));
    }
    let line = format!(
        "operandi.nodes.connect group:{group} from:{} to:{}",
        key_of(&from),
        crate::node_view_commands::target_text(&target)
    );
    let mut scratch = tree.clone();
    Ok(
        match scratch.edit_nodes(
            group,
            NodeEdit::Connect {
                from,
                output,
                to: target,
            },
        ) {
            Ok(_) => json!({ "ok": true, "line": line, "replaces": old }),
            Err(reason) => json!({ "ok": false, "reason": reason }),
        },
    )
}

/// The reading commands' answers on a material level; `None` when the
/// level isn't one (the rig answers).
pub fn answer(e: &Editor, name: &str, a: &Args) -> Option<Result<Value, String>> {
    let group = match level_group(e, a)? {
        Ok(g) => g,
        Err(err) => return Some(Err(err)),
    };
    Some(match name {
        "operandi.graph.query" => query(e, group, a),
        "operandi.graph.kinds" => Ok(kinds()),
        "operandi.graph.canConnect" => can_connect(e, group, a),
        _ => return None,
    })
}
