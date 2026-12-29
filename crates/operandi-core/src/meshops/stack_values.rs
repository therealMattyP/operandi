//! Step values as ports on a Mesh Stack level, and the wires that drive
//! them (node graph plan 4.10 and 6.1; NG-288b..288d).
//!
//! Every number, count, angle, percentage, choice or switch of a step is
//! already a channel of its mesh, `op<id>.<key>` (meshop_channels.rs), so
//! a value wire is a **rig link** into that channel: driven
//! `<mesh>:op<id>.<key>`, driver an item's channel or another step's
//! value. The rig evaluates first and the stack then reads the driven
//! values, as it already does for links made anywhere else. The wire is
//! drawn on the stack level and on the rig page: one wire, two views.
//!
//! A step's mapped value ports are saved in its mesh's node map
//! (`Rig::node_maps`, rig_node_maps.rs) as `op<id>.<key>`, so the same
//! port shows on the step and on the mesh's rig node. An item on the
//! level (`item:<id>`) gives values only: its outputs are the channels
//! mapped as outputs on its node map and the ones driving this stack.
//!
//! Plain reads of the scene, and the command lines a level edit records;
//! nothing here changes the scene.

use super::stack_level::{StackGraph, StackNode, StackPort, StackWire, item_key, op_key};
use crate::Scene;
use crate::meshops::meshop_channels::{self, OpUnit};
use crate::nodes::graph_model::PortType;
use crate::rigging::rig_node_maps::{live, map_of};

/// The rig piece kind a value wire is.
const LINK: &str = "link";

/// A step channel's prefix, `op<id>.`.
fn prefix(op: u64) -> String {
    format!("op{op}.")
}

/// `op<id>.<key>` → (id, key).
pub fn split(channel: &str) -> Option<(u64, &str)> {
    let rest = channel.strip_prefix("op")?;
    let (id, key) = rest.split_once('.')?;
    (!key.is_empty()).then_some((id.parse().ok()?, key))
}

/// Step `op`'s channel for value `key`.
pub fn channel(op: u64, key: &str) -> String {
    format!("op{op}.{key}")
}

/// One rig link: driver channel into driven channel.
struct Link<'a> {
    driver: u64,
    driver_channel: &'a str,
    driven: u64,
    driven_channel: &'a str,
}

fn links(scene: &Scene) -> impl Iterator<Item = Link<'_>> {
    scene
        .animation
        .rig
        .pieces
        .iter()
        .filter(|p| p.kind == LINK)
        .filter_map(|p| {
            Some(Link {
                driver: *p.targets.first()?,
                driver_channel: p.names.get("driver")?.as_str(),
                driven: p.item,
                driven_channel: p.names.get("driven")?.as_str(),
            })
        })
}

/// Whether `channel` of `item` is a value of one of the level's steps.
fn on_level(item: u64, channel: &str, mesh: u64, ops: &[u64]) -> bool {
    item == mesh && split(channel).is_some_and(|(op, _)| ops.contains(&op))
}

/// The type a step value's port carries (NG-288c): counts and choices
/// are `integer`, switches `boolean`, every other value a `number`.
pub fn value_type(scene: &Scene, mesh: u64, channel: &str) -> PortType {
    match meshop_channels::unit(scene, mesh, channel) {
        Some(OpUnit::Whole) => PortType::Integer,
        Some(OpUnit::Switch) => PortType::Boolean,
        _ => PortType::Number,
    }
}

/// Whether a port is a value port (not `mesh`, `curve`, `selection` or
/// `falloff`).
pub fn is_value(p: &StackPort) -> bool {
    !matches!(
        p.ty,
        PortType::Mesh | PortType::Curve | PortType::Selection | PortType::Falloff
    )
}

/// Whether a value of type `from` may feed one of type `to`: numbers,
/// counts and switches feed each other, as rig links convert them.
pub fn fits(from: &PortType, to: &PortType) -> bool {
    let number =
        |t: &PortType| matches!(t, PortType::Number | PortType::Integer | PortType::Boolean);
    from == to || number(from) && number(to)
}

fn push(list: &mut Vec<String>, c: &str) {
    if !list.iter().any(|x| x == c) {
        list.push(c.to_owned());
    }
}

/// Step `op`'s value ports on mesh `mesh`'s level: (inputs, outputs).
/// Mapped values first, in the order mapped, then wired ones (NG-288c).
pub fn step_ports(scene: &Scene, mesh: u64, op: u64) -> (Vec<StackPort>, Vec<StackPort>) {
    let own = prefix(op);
    let mut ins = Vec::new();
    let mut outs = Vec::new();
    if let Some(m) = map_of(scene, mesh) {
        // This step's own values first: telling whether a channel is live
        // reads it, and a mesh can have many mapped.
        let mine = |list: &[String]| -> Vec<String> {
            list.iter()
                .filter(|c| c.starts_with(&own))
                .cloned()
                .collect()
        };
        live(scene, mesh, &mine(&m.inputs)).for_each(|c| push(&mut ins, c));
        live(scene, mesh, &mine(&m.outputs)).for_each(|c| push(&mut outs, c));
    }
    for l in links(scene) {
        if l.driven == mesh && l.driven_channel.starts_with(&own) {
            push(&mut ins, l.driven_channel);
        }
        if l.driver == mesh && l.driver_channel.starts_with(&own) {
            push(&mut outs, l.driver_channel);
        }
    }
    let port = |c: &String| {
        StackPort::one(
            c.strip_prefix(&own).unwrap_or(c),
            value_type(scene, mesh, c),
        )
    };
    (
        ins.iter().map(port).collect(),
        outs.iter().map(port).collect(),
    )
}

/// Item `item`'s value outputs on mesh `mesh`'s level (NG-288d): its
/// channels mapped as outputs, then the ones driving the level's steps.
pub fn item_ports(scene: &Scene, mesh: u64, ops: &[u64], item: u64) -> Vec<StackPort> {
    let mut outs = Vec::new();
    if let Some(m) = map_of(scene, item) {
        live(scene, item, &m.outputs).for_each(|c| push(&mut outs, c));
    }
    for l in links(scene) {
        if l.driver == item && on_level(l.driven, l.driven_channel, mesh, ops) {
            push(&mut outs, l.driver_channel);
        }
    }
    outs.iter()
        .map(|c| {
            StackPort::one(
                c,
                crate::rigging::rig_port_types::item_channel_type(scene, item, c),
            )
        })
        .collect()
}

/// The value wires into the level's steps, and the items they bring onto
/// the level. A step's value driving another step's is drawn step to
/// step; any other driver is its item's node.
pub fn wires(scene: &Scene, mesh: u64, ops: &[u64]) -> (Vec<StackWire>, Vec<u64>) {
    let mut out = Vec::new();
    let mut items = Vec::new();
    for l in links(scene) {
        if !on_level(l.driven, l.driven_channel, mesh, ops) {
            continue;
        }
        let (op, key) = split(l.driven_channel).expect("on the level");
        let (from, from_port) = match split(l.driver_channel) {
            Some((k, key)) if on_level(l.driver, l.driver_channel, mesh, ops) => {
                (op_key(k), key.to_owned())
            }
            _ => {
                if !items.contains(&l.driver) {
                    items.push(l.driver);
                }
                (item_key(l.driver), l.driver_channel.to_owned())
            }
        };
        out.push(StackWire {
            from,
            from_port,
            to: op_key(op),
            to_port: key.to_owned(),
        });
    }
    (out, items)
}

/// A step's value that drives something outside the level (NG-467): the
/// step's channel, then the item and channel it drives.
#[derive(Clone, Debug, PartialEq)]
pub struct Outside {
    pub channel: String,
    pub item: u64,
    pub driven: String,
}

/// Every link from one of the level's step values to a channel that
/// isn't one of them.
pub fn outside(scene: &Scene, mesh: u64, ops: &[u64]) -> Vec<Outside> {
    links(scene)
        .filter(|l| on_level(l.driver, l.driver_channel, mesh, ops))
        .filter(|l| !on_level(l.driven, l.driven_channel, mesh, ops))
        .map(|l| Outside {
            channel: l.driver_channel.to_owned(),
            item: l.driven,
            driven: l.driven_channel.to_owned(),
        })
        .collect()
}

/// The item and channel a node's value port stands for: a step's value
/// is its mesh's `op<id>.<key>`, an item's port its own channel.
pub fn port_channel(g: &StackGraph, node: &StackNode, port: &str) -> Option<(u64, String)> {
    let id = |prefix: &str| node.key.strip_prefix(prefix)?.parse::<u64>().ok();
    if let Some(op) = id("op:") {
        return Some((g.item, channel(op, port)));
    }
    id("item:").map(|item| (item, port.to_owned()))
}

/// The line wiring `source`'s value `from_port` into step `target`'s
/// value `to_port`: a rig link (NG-288b). A link already into it is
/// replaced, as on the rig (NG-182).
pub fn connect(
    g: &StackGraph,
    source: &StackNode,
    from_port: &str,
    target: &StackNode,
    to_port: &str,
) -> Result<(String, Vec<String>), String> {
    let (driver, driver_channel) =
        port_channel(g, source, from_port).ok_or("Only an item or a step gives values")?;
    let (driven, driven_channel) = port_channel(g, target, to_port)
        .filter(|_| target.role == "step")
        .ok_or("Only a step's values take a wire here")?;
    let mut lines = Vec::new();
    let mut into = g.wires.iter();
    if let Some(w) = into.find(|w| w.to == target.key && w.to_port == to_port) {
        if w.from == source.key && w.from_port == from_port {
            return Err("Those ports are already wired".into());
        }
        lines.extend(disconnect(g, target, to_port));
    }
    lines.push(format!(
        "operandi.rig.linkAdd driven:{driven}:{driven_channel} driver:{driver}:{driver_channel}"
    ));
    Ok(("Link Channels".into(), lines))
}

/// The line taking the wire into step value `to_port` away.
pub fn disconnect(g: &StackGraph, target: &StackNode, to_port: &str) -> Option<String> {
    let (driven, driven_channel) = port_channel(g, target, to_port)?;
    Some(format!(
        "operandi.rig.linkRemove driven:{driven}:{driven_channel}"
    ))
}

/// The lines taking reference node `from`'s value wires into the level's
/// steps away (deleting it, NG-288d). Steps in `gone` are deleted anyway.
pub fn unlink_from(g: &StackGraph, from: &str, gone: &[String]) -> Vec<String> {
    g.wires
        .iter()
        .filter(|w| w.from == from && !gone.contains(&w.to))
        .filter_map(|w| {
            let target = g.node(&w.to)?;
            target
                .input(&w.to_port)
                .filter(|p| is_value(p))
                .and_then(|_| disconnect(g, target, &w.to_port))
        })
        .collect()
}

/// With the value ports a wire names but that aren't shown yet: wiring
/// a channel shows it, as on the rig (NG-288c). `from` adds an output to
/// an item or a step, `to` an input to a step, when the channel exists.
pub fn with_ends(g: &mut StackGraph, scene: &Scene, from: Option<&str>, to: Option<&str>) {
    let mut add = |end: Option<&str>, output: bool| {
        let Some((node, port)) = end.and_then(|e| e.trim().split_once('.')) else {
            return;
        };
        let Some(at) = g.nodes.iter().position(|n| n.key == node) else {
            return;
        };
        let n = &g.nodes[at];
        let shown = if output {
            n.output(port)
        } else {
            n.input(port)
        };
        if shown.is_some() || !output && n.role != "step" {
            return;
        }
        let Some((item, channel)) = port_channel(g, n, port) else {
            return;
        };
        let key = crate::animation::ChannelKey::new(item, &channel);
        if crate::animation::read(scene, &key).is_none() {
            return;
        }
        let ty = if item == g.item && split(&channel).is_some() {
            value_type(scene, item, &channel)
        } else {
            crate::rigging::rig_port_types::item_channel_type(scene, item, &channel)
        };
        let port = StackPort::one(port, ty);
        let n = &mut g.nodes[at];
        if output {
            n.outputs.push(port);
        } else {
            n.inputs.push(port);
        }
    };
    add(from, true);
    add(to, false);
}
