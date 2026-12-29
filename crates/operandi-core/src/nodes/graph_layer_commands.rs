//! The `operandi.graph.*` edits on a Node Material layer's MaterialX graph:
//! `level:mtlx:<graph id>`, or `level:mtlxgroup:<graph id>-n<k>` inside its
//! `k`th node graph (NG-360, NG-311a). Each runs one [`GraphEdit`], which
//! is what the Schematic sends too, so a script and the mouse get the same
//! result, the same undo step and the same refusals.
use super::graph_layer_edit::{Gesture, GraphEdit, NewPort};
use super::graph_layer_wires::ADD_LABEL;
use super::material_graph::OUTPUT_KEY;
use super::mtlx_graph::{self, Address, to_mtlx_place};
use super::mtlx_graph_query;
use crate::materialx::source::NodeAt;
use crate::shader_tree::{ShaderTree, ShaderTreeEdit};
use crate::{Command, Editor};
use serde_json::{Value, json};

type Args = serde_json::Map<String, Value>;

/// The level a line works on.
pub struct Level<'a> {
    tree: &'a ShaderTree,
    pub address: Address,
}

/// The level argument as a MaterialX graph's; `None` when it names another
/// kind of level.
pub fn level<'a>(tree: &'a ShaderTree, a: &Args) -> Option<Result<Level<'a>, String>> {
    let address = mtlx_graph_query::level_of(a)?;
    Some(address.map(|address| Level { tree, address }))
}

impl Level<'_> {
    /// The node a key names on this level: `free:<name>`, `group:<name>` for
    /// a node graph, `level:output` for the material. Inside a group
    /// `level:input` and `level:output` are the group's own ports.
    pub fn node(&self, key: &str) -> Result<NodeAt, String> {
        let (nodegraph, name) = mtlx_graph::locate(self.tree, &self.address, key)?;
        Ok(NodeAt { nodegraph, name })
    }

    /// `<key>.<port>` as a node and its port. MaterialX names have no dots.
    pub fn port(&self, text: &str) -> Result<(NodeAt, String), String> {
        let (key, port) = split_port(text)?;
        Ok((self.node(key)?, port.to_string()))
    }

    /// The graph's own level.
    fn top(&self) -> Self {
        Level {
            tree: self.tree,
            address: Address {
                graph: self.address.graph,
                path: Vec::new(),
            },
        }
    }
}

/// `<key>.<port>` in two.
fn split_port(text: &str) -> Result<(&str, &str), String> {
    text.trim()
        .split_once('.')
        .filter(|(n, p)| !n.is_empty() && !p.is_empty())
        .ok_or_else(|| format!("A port is <node>.<port>, such as free:Noise.amplitude, not {text}"))
}

/// A required text argument.
fn need<'a>(a: &'a Args, k: &str, what: &str) -> Result<&'a str, String> {
    a.get(k)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Give {k} ({what})"))
}

/// A value argument as MaterialX text: a number, `{0.5,0.5,0.5}`, a list of
/// numbers, true or false, or text.
fn value_text(v: &Value) -> Result<String, String> {
    Ok(match v {
        Value::String(s) => {
            let s = s.trim();
            s.strip_prefix('{')
                .and_then(|s| s.strip_suffix('}'))
                .unwrap_or(s)
                .to_string()
        }
        Value::Number(_) | Value::Bool(_) => v.to_string(),
        Value::Array(list) => list
            .iter()
            .map(value_text)
            .collect::<Result<Vec<_>, _>>()?
            .join(", "),
        _ => return Err("Give value (a number, {0.5,0.5,0.5}, true, false or text)".into()),
    })
}

/// A list argument, `{a,b}` or `a,b`.
fn list<'a>(a: &'a Args, k: &str, what: &str) -> Result<Vec<&'a str>, String> {
    let text = need(a, k, what)?;
    let text = text
        .strip_prefix('{')
        .and_then(|t| t.strip_suffix('}'))
        .unwrap_or(text);
    Ok(text
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect())
}

/// A list of numbers, one per node: a number, or `{1,2}`.
fn numbers(a: &Args, k: &str) -> Result<Vec<f64>, String> {
    if let Some(n) = a.get(k).and_then(Value::as_f64) {
        return Ok(vec![n]);
    }
    list(a, k, "one number per node")?
        .iter()
        .map(|t| t.parse().map_err(|_| format!("{k} is a number, not {t}")))
        .collect()
}

/// `graph.add kind:<category>:<type>`, as `graph.kinds` lists them.
fn add(a: &Args, at: &Level) -> Result<GraphEdit, String> {
    let kind = need(a, "kind", "a node kind, graph.kinds lists them")?;
    let kind = kind.strip_prefix("free:").unwrap_or(kind);
    let (category, ty) = kind
        .split_once(':')
        .ok_or_else(|| format!("A kind is <node>:<type>, such as noise3d:color3, not {kind}"))?;
    let place = match (a.get("along"), a.get("across")) {
        (None, None) => [0., 0.],
        (Some(_), Some(_)) => match (&numbers(a, "along")?[..], &numbers(a, "across")?[..]) {
            ([x], [y]) => to_mtlx_place([*x, *y]),
            _ => return Err("Give one along and one across".into()),
        },
        _ => return Err("Give both along and across, or neither".into()),
    };
    Ok(GraphEdit::Add {
        nodegraph: at.node(OUTPUT_KEY)?.nodegraph,
        category: category.into(),
        ty: ty.into(),
        name: a.get("name").and_then(Value::as_str).map(String::from),
        at: place,
    })
}

fn place(a: &Args, at: &Level) -> Result<GraphEdit, String> {
    let nodes = list(a, "nodes", "{free:Noise,free:Mix}")?;
    let (along, across) = (numbers(a, "along")?, numbers(a, "across")?);
    if along.len() != nodes.len() || across.len() != nodes.len() {
        return Err("Give one along and one across per node".into());
    }
    let places = nodes.iter().zip(along.iter().zip(&across));
    Ok(GraphEdit::Move(
        places
            .map(|(n, (x, y))| Ok((at.node(n)?, to_mtlx_place([*x, *y]))))
            .collect::<Result<_, String>>()?,
    ))
}

fn connect(a: &Args, at: &Level) -> Result<GraphEdit, String> {
    let (from, output) = at.port(need(a, "from", "an output, <node>.<port>")?)?;
    let (to, input) = at.port(need(a, "to", "an input, <node>.<port>")?)?;
    Ok(GraphEdit::Connect {
        from,
        output,
        to,
        input,
    })
}

/// A text argument that may be left out.
fn optional<'a>(a: &'a Args, k: &str) -> Option<&'a str> {
    let text = a.get(k)?.as_str()?.trim();
    (!text.is_empty()).then_some(text)
}

/// The `group` argument: a group's card on the graph's own level, also when
/// the line works inside it.
fn group(a: &Args, at: &Level) -> Result<NodeAt, String> {
    let key = need(a, "group", "group:<name>")?;
    if !key.starts_with("group:") {
        return Err(format!("A group is group:<name>, not {key}"));
    }
    at.top().node(key)
}

/// `graph.groupPortAdd`: which side of the group each end is on follows
/// from the port's.
fn port_add(a: &Args, at: &Level) -> Result<GraphEdit, String> {
    let group = group(a, at)?;
    let output = match optional(a, "side").unwrap_or("input") {
        "input" => false,
        "output" => true,
        s => return Err(format!("side is input or output, not {s}")),
    };
    let end = |text: &str, is_inside: bool| {
        if !is_inside {
            return at.top().port(text);
        }
        let (key, port) = split_port(text)?;
        let name = key.split_once(':').map_or(key, |(_, name)| name);
        Ok((NodeAt::inside(&group.name, name), port.to_string()))
    };
    let fed = if output { "targets" } else { "feeds" };
    let feeds = match a.get(fed) {
        None => Vec::new(),
        Some(_) => list(a, fed, "inputs, <node>.<port>")?
            .iter()
            .map(|t| end(t, !output))
            .collect::<Result<_, String>>()?,
    };
    let source = optional(a, "source").map(|t| end(t, output)).transpose()?;
    Ok(GraphEdit::AddPort {
        port: NewPort {
            output,
            name: optional(a, "name").map(String::from),
            ty: optional(a, "type").map(String::from),
            source,
            feeds,
        },
        group,
    })
}

/// The edit a line asks for on `at`.
fn edit(name: &str, a: &Args, at: &Level) -> Result<GraphEdit, String> {
    match name {
        "operandi.graph.set" => {
            let (node, input) = at.port(need(a, "port", "an input, <node>.<port>")?)?;
            let reset = a.get("reset").and_then(Value::as_bool).unwrap_or(false);
            let value = match a.get("value") {
                Some(_) if reset => return Err("Give value or reset:true, not both".into()),
                None if reset => None,
                None => return Err("Give value, or reset:true for the default".into()),
                Some(v) => Some(value_text(v)?),
            };
            Ok(GraphEdit::SetValue { node, input, value })
        }
        "operandi.graph.connect" => connect(a, at),
        "operandi.graph.disconnect" => {
            let ends = list(a, "to", "an input, <node>.<port>")?;
            let ends = ends.iter().map(|t| at.port(t)).collect::<Result<_, _>>()?;
            Ok(GraphEdit::Disconnect(ends))
        }
        "operandi.graph.add" => add(a, at),
        "operandi.graph.delete" => {
            let nodes = list(a, "nodes", "{free:Noise,free:Mix}")?;
            let nodes = nodes.iter().map(|n| at.node(n)).collect::<Result<_, _>>()?;
            Ok(GraphEdit::Delete(nodes))
        }
        "operandi.graph.place" => place(a, at),
        "operandi.graph.group" => {
            let nodes = list(a, "nodes", "{free:Noise,free:Mix}")?;
            let nodes = nodes.iter().map(|n| at.node(n)).collect::<Result<_, _>>()?;
            let name = optional(a, "name").map(String::from);
            Ok(GraphEdit::Group { nodes, name })
        }
        "operandi.graph.ungroup" => Ok(GraphEdit::Ungroup(group(a, at)?)),
        "operandi.graph.groupRename" => Ok(GraphEdit::RenameGroup {
            group: group(a, at)?,
            name: need(a, "name", "the group's new name")?.into(),
        }),
        "operandi.graph.groupPortAdd" => port_add(a, at),
        "operandi.graph.groupPortSet" => Ok(GraphEdit::SetPort {
            group: group(a, at)?,
            port: need(a, "port", "the port's name")?.into(),
            name: optional(a, "name").map(String::from),
            index: match a.get("index") {
                None => None,
                Some(v) => {
                    let n = v.as_u64().ok_or("index is a whole number from 0")?;
                    Some(usize::try_from(n).map_err(|e| e.to_string())?)
                }
            },
        }),
        "operandi.graph.groupPortRemove" => Ok(GraphEdit::RemovePort {
            group: group(a, at)?,
            port: need(a, "port", "the port's name")?.into(),
        }),
        _ => Err(format!(
            "{} isn't available on a material graph yet",
            name.trim_start_matches("operandi.graph.")
        )),
    }
}

/// Runs a `graph.*` edit on a MaterialX graph's level; `None` when the
/// level is another domain's.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Option<Result<(), String>> {
    let at = match level(&e.scene.shader_tree, a)? {
        Ok(at) => at,
        Err(reason) => return Some(Err(reason)),
    };
    let (graph, edit) = (at.address.graph, edit(name, a, &at));
    Some(edit.and_then(|edit| {
        let adds = matches!(edit, GraphEdit::Add { .. });
        let groups = matches!(edit, GraphEdit::Group { .. }).then(|| group_names(e, graph));
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Graph {
            graph,
            edit,
            gesture: Gesture::Once,
        }))?;
        if adds && let Some(step) = e.history.undo.last() {
            // The step is named after the node; its key goes to the caller.
            let name = step.label.trim_start_matches(ADD_LABEL);
            e.command_note = Some(format!("Added free:{name}"));
        }
        if let Some(before) = groups {
            let new = group_names(e, graph);
            let new = new.into_iter().find(|n| !before.contains(n));
            e.command_note = new.map(|n| format!("Added group:{n}"));
        }
        Ok(())
    }))
}

/// The groups of graph `graph`.
fn group_names(e: &Editor, graph: u64) -> Vec<String> {
    let stored = e.scene.shader_tree.node_graphs.get(graph);
    let mx = stored.and_then(|g| g.materialx.as_ref());
    let doc = mx.and_then(|m| m.document().ok());
    let groups = doc.iter().flat_map(|d| d.all("nodegraph"));
    groups.map(|g| g.name.clone()).collect()
}

/// `graph.canConnect` on a MaterialX graph's level: the wire is tried on a
/// copy of the graph, so the answer is the edit's own.
pub fn can_connect(e: &Editor, a: &Args) -> Option<Result<Value, String>> {
    let tree = &e.scene.shader_tree;
    let at = match level(tree, a)? {
        Ok(at) => at,
        Err(reason) => return Some(Err(reason)),
    };
    Some(connect(a, &at).map(|edit| {
        let text = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or_default().trim();
        match tree.clone().edit_graph(at.address.graph, &edit) {
            Ok(_) => json!({
                "ok": true,
                "line": format!(
                    "operandi.graph.connect level:{} from:{} to:{}",
                    text("level"),
                    text("from"),
                    text("to")
                ),
            }),
            Err(reason) => json!({ "ok": false, "reason": reason }),
        }
    }))
}

#[cfg(test)]
#[path = "graph_layer_commands_tests.rs"]
pub(crate) mod tests;
