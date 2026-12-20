//! Nodes by name in `graph.*` commands (node graph 1.9c, NG-362a):
//! wherever a command takes a node, a script may write `name:Camera 1`
//! instead of its key, in braces when the name has spaces:
//! `node:{name:Camera 1}`, `nodes:{name:Arm,piece:7}`,
//! `from:{name:Camera 1.pos.X}`. A name that matches no node, or several,
//! is refused with the matching keys. The line is recorded with keys
//! ([`recorded_line`]), so replaying it never depends on names.

use serde_json::Value;

use crate::Editor;
use crate::rig_schematic;
use crate::rigging::graph_groups;

type Args = serde_json::Map<String, Value>;

/// Arguments that name one node.
const NODE_ARGS: &[&str] = &["node", "target"];
/// Arguments that name a list of nodes.
const LIST_ARGS: &[&str] = &["nodes"];
/// Arguments that name a port, `<node>.<port>`.
const PORT_ARGS: &[&str] = &["from", "to", "port"];
/// What starts a node written by name.
const BY_NAME: &str = "name:";

/// The level's nodes, the scene's items and the groups, by name:
/// (key, name).
fn named(e: &Editor) -> Vec<(String, String)> {
    let model = rig_schematic::build_with_drivers(&e.scene, &e.eval.driver_catalog());
    let mut all: Vec<(String, String)> = model
        .nodes
        .iter()
        .map(|n| (n.key.clone(), n.label.clone()))
        .collect();
    // Every item can be a node on a page (NG-12), wired or not.
    for item in &e.scene.items {
        let key = format!("item:{}", item.id);
        if !all.iter().any(|(k, _)| *k == key) {
            all.push((key, item.name.clone()));
        }
    }
    all.extend(
        graph_groups::groups(&e.scene)
            .iter()
            .map(|g| (graph_groups::group_key(g.id), g.name.clone())),
    );
    all
}

/// A name as written: quotes around it are dropped.
fn unquote(name: &str) -> &str {
    let name = name.trim();
    name.strip_prefix('"')
        .and_then(|n| n.strip_suffix('"'))
        .unwrap_or(name)
}

/// The one key named `name`, or why not.
fn key_of(all: &[(String, String)], name: &str) -> Result<String, String> {
    let name = unquote(name);
    let keys: Vec<&str> = all
        .iter()
        .filter(|(_, n)| n == name)
        .map(|(k, _)| k.as_str())
        .collect();
    match keys.as_slice() {
        [key] => Ok((*key).to_owned()),
        [] => Err(format!("No node is named {name} on rig")),
        _ => Err(format!(
            "Several nodes are named {name}: {}; use a key",
            keys.join(", ")
        )),
    }
}

/// A port written `name:<node name>.<port>`: the longest node name the
/// text starts with, then its port. Names may hold dots.
fn port_of(all: &[(String, String)], text: &str) -> Result<String, String> {
    let named = unquote(text);
    let mut best: Option<&str> = None;
    for (_, name) in all {
        let fits = named.len() > name.len() + 1
            && named.starts_with(name.as_str())
            && named.as_bytes()[name.len()] == b'.';
        if fits && best.is_none_or(|b| name.len() > b.len()) {
            best = Some(name);
        }
    }
    let name = best.ok_or_else(|| {
        format!("No node name starts {named}: write a port as name:<node name>.<port>")
    })?;
    let key = key_of(all, name)?;
    Ok(format!("{key}{}", &named[name.len()..]))
}

/// `args` with every node written by name turned into its key; `None`
/// when no argument used a name.
pub fn resolve(e: &Editor, args: &Args) -> Result<Option<Args>, String> {
    let uses_name = |v: &Value| v.as_str().is_some_and(|s| s.contains(BY_NAME));
    let checked = NODE_ARGS.iter().chain(LIST_ARGS).chain(PORT_ARGS);
    if !checked.clone().any(|k| args.get(*k).is_some_and(uses_name)) {
        return Ok(None);
    }
    let all = named(e);
    let mut out = args.clone();
    for k in NODE_ARGS {
        if let Some(name) = text(args, k).and_then(|t| t.strip_prefix(BY_NAME)) {
            out.insert((*k).into(), Value::String(key_of(&all, name)?));
        }
    }
    for k in PORT_ARGS {
        if let Some(port) = text(args, k).and_then(|t| t.strip_prefix(BY_NAME)) {
            out.insert((*k).into(), Value::String(port_of(&all, port)?));
        }
    }
    for k in LIST_ARGS {
        if let Some(list) = text(args, k).filter(|t| t.contains(BY_NAME)) {
            let keys: Vec<String> = list
                .trim_matches(|c| c == '{' || c == '}')
                .split(',')
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(|n| match n.strip_prefix(BY_NAME) {
                    Some(name) => key_of(&all, name),
                    None => Ok(n.to_owned()),
                })
                .collect::<Result<_, _>>()?;
            out.insert(
                (*k).into(),
                Value::String(format!("{{{}}}", keys.join(","))),
            );
        }
    }
    Ok(Some(out))
}

fn text<'a>(a: &'a Args, k: &str) -> Option<&'a str> {
    a.get(k).and_then(Value::as_str).map(str::trim)
}

/// The line `command` with `args` as it is recorded: keys, never names
/// (NG-362a, NG-353). Values with spaces, commas or braces go in braces.
pub fn recorded_line(command: &str, args: &Args) -> String {
    let mut line = command.to_owned();
    for (k, v) in args {
        let value = match v {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        let plain = !value.is_empty() && !value.contains([' ', ',', '{', '}', '"'])
            || (value.starts_with('{') && value.ends_with('}'));
        if plain {
            line.push_str(&format!(" {k}:{value}"));
        } else {
            line.push_str(&format!(" {k}:{{{value}}}"));
        }
    }
    line
}
