//! The material board on the shared node graph model (node graph 3.1,
//! #1398; docs/design/node-graph, page 05 section 3).
//!
//! A Material Group's board ([`Board`], node editing NE-01..19) becomes a
//! [`Graph`] with the model's keys, roles and typed ports, so the
//! `operandi.graph.*` commands read a material level the way they read the
//! rig. The board stays what the app draws and edits; this is a second view
//! of the same data, built each time (UIC-244, NG-251).
//!
//! Keys (NG-10, NG-13, Q2): a layer's box is `layer:<id>`, its mixing node
//! `mix:<id>`, the Material Output `level:output` (a locked node's target is
//! the level itself, NG-14), and a free node `free:<name>`, where `<name>`
//! stays the node's MaterialX name in the file. [`view_name`] turns a key
//! back into the board's name, so every node-view command takes both.

use crate::node_view::{self, OUTPUT};
use crate::node_view_board::{NodeBox, Role, Socket};
use crate::nodes::graph_model::{
    Binding, Direction, Graph, Node, NodeKey, NodeRole, Port, PortRef, PortType, TargetRef, Wire,
};
use crate::shader_tree::{NodeId, ShaderTree};

/// The domain name of material levels (NG-02).
pub const DOMAIN: &str = "material";
/// The key kind of free nodes (Q2).
pub const FREE: &str = "free";
/// The Material Output's key (NG-14: a locked node targets the level).
pub const OUTPUT_KEY: &str = "level:output";

/// A material level's address (`material:<group id>`, NG-360).
pub fn level(group: NodeId) -> String {
    format!("{DOMAIN}:{group}")
}

/// The graph key of a board box (`Noise` becomes `free:Noise`).
pub fn key_of(view: &str) -> String {
    if view == OUTPUT {
        OUTPUT_KEY.to_owned()
    } else if node_view::layer_of(view).is_some() {
        view.to_owned()
    } else {
        format!("{FREE}:{view}")
    }
}

/// The board's name for a graph key or a board name (`free:Noise` and
/// `Noise` both give `Noise`; `level:output` gives `output`). Node-view
/// commands run every node name through this, so scripts can use either.
pub fn view_name(key: &str) -> String {
    let key = key.trim();
    if key == OUTPUT_KEY {
        return OUTPUT.to_owned();
    }
    key.strip_prefix("free:").unwrap_or(key).to_owned()
}

/// A MaterialX type as a port type (NG-21): `float` is `number`, `string`
/// and `filename` are `text`, the stack's links (no type) are `shader`.
pub fn port_type(mtlx: &str) -> PortType {
    match mtlx {
        "" | "surfaceshader" | "material" => PortType::Shader,
        "float" => PortType::Number,
        "string" | "filename" => PortType::Text,
        other => PortType::from_name(other).unwrap_or(PortType::Shader),
    }
}

/// The node graph of Material Group `group`, `None` when it isn't one.
pub fn build(tree: &ShaderTree, group: NodeId) -> Option<Graph> {
    let board = tree.board(group)?;
    // A free node's output is its MaterialX type, a kit node's its kit
    // port type (#1412); everything else gives a shader (a layer, its
    // mixing node, the stack).
    let out_type = |b: &NodeBox| b.output_type.as_deref().map_or(PortType::Shader, port_type);
    let nodes = board.boxes.iter().map(|b| node(b, out_type(b))).collect();
    let wires = board
        .links
        .iter()
        .filter_map(|l| {
            Some(Wire {
                from: PortRef::new(NodeKey::parse(&key_of(&l.from)).ok()?, l.output.clone()),
                to: PortRef::new(NodeKey::parse(&key_of(&l.to)).ok()?, l.input.clone()),
            })
        })
        .collect();
    Some(Graph {
        domain: DOMAIN.into(),
        level: level(group),
        nodes,
        wires,
    })
}

/// What a board box is in the model (NG-11, NG-12).
fn kind_and_role(b: &NodeBox) -> (&'static str, NodeRole) {
    match b.role {
        Role::Layer(_) => ("layer", NodeRole::Reference),
        Role::Mix(_) => ("mix", NodeRole::Locked),
        Role::Output => ("output", NodeRole::Locked),
        Role::Free => ("free", NodeRole::Stored),
    }
}

fn node(b: &NodeBox, out: PortType) -> Node {
    let (kind, role) = kind_and_role(b);
    let key = NodeKey::parse(&key_of(&b.name))
        .unwrap_or_else(|_| NodeKey::first(TargetRef::new(FREE, b.name.clone())));
    let mut ports: Vec<Port> = b.inputs.iter().map(|s| input_port(b, s)).collect();
    ports.extend(b.outputs.iter().map(|o| Port {
        name: o.clone(),
        label: "Out".into(),
        direction: Direction::Output,
        ty: out.clone(),
        binding: Binding::Domain(o.clone()),
        fixed: true,
    }));
    Node {
        key,
        kind: kind.into(),
        role,
        label: b.title.clone(),
        detail: None,
        ports,
        broken: false,
    }
}

/// One input row as a port: layer channels and free-node inputs are
/// channel ports (NG-16, NG-269); the stack's rows are domain ports.
fn input_port(b: &NodeBox, s: &Socket) -> Port {
    let channel_like = matches!(b.role, Role::Layer(_) | Role::Free)
        || (matches!(b.role, Role::Mix(_)) && s.name == "opacity");
    let ty = if s.name == "blend" && matches!(b.role, Role::Mix(_)) {
        PortType::Integer
    } else {
        port_type(&s.ty)
    };
    Port {
        name: s.name.clone(),
        label: s.label.clone(),
        direction: Direction::Input,
        ty,
        binding: if channel_like {
            Binding::Channel(s.name.clone())
        } else {
            Binding::Domain(s.name.clone())
        },
        fixed: true,
    }
}
