//! A Node Material's graph on the shared node graph model: the level
//! `mtlx:<graph id>` and the groups inside it, `mtlxgroup:<graph id>-<step>`
//! (NG-360; docs/design/node-graph/material-graph-examples.md).
//!
//! [`build`] reads the stored graph and gives a [`Graph`] with typed ports,
//! and beside it what the model doesn't hold: each input's own value, where
//! nodes sit, whether the graph can be edited and why not, the layers that
//! use it, and what stops it rendering. It is a view, made again whenever
//! it is asked for (NG-01); nothing here changes the stored graph.
//!
//! Keys: a node is `free:<its MaterialX name>`, as on a Material Group's
//! board; a nodegraph is `group:<name>`; the material is `level:output`.
//! Inside a nodegraph its interface is `level:input` and `level:output`.
//!
//! `extract` and `combine` nodes show as wires to one part of a port
//! (NG-270a). [`GraphLevel::helpers`] says which real node stands behind
//! each part, so an edit can find its way back.

use std::collections::{BTreeMap, BTreeSet};

use crate::material_graph::{FREE, OUTPUT_KEY, port_type};
use crate::materialx::doc::{Document, Element, Port as MtlxPort, numbers};
use crate::materialx::{declared, view};
use crate::node_graph::{GraphLink, GraphNode, SocketType, StoredGraph};
use crate::nodes::graph_model::{
    Binding, Direction, Graph, Node, NodeKey, NodeRole, Port, PortRef, PortType, TargetRef, Wire,
};
use crate::shader_tree::{NodeId, NodeKind, ShaderTree};

/// The domain of a whole graph's level and of a group inside one (NG-360).
pub const DOMAIN: &str = "mtlx";
pub const GROUP_DOMAIN: &str = "mtlxgroup";
/// The key kind of a nodegraph's card.
pub const GROUP: &str = "group";
/// A nodegraph's inputs, seen from inside.
pub const INPUT_KEY: &str = "level:input";
/// The canvas space one MaterialX position unit covers, across and down:
/// MaterialX counts in nodes with the gap to the next one (`xpos`, `ypos`).
pub const CELL: [f64; 2] = [220., 120.];
/// A MaterialX output's name when a wire doesn't give one.
const OUT: &str = "out";

/// How wide a node was drawn when someone last arranged its graph, beside
/// its `xpos` and `ypos` and in the same units. Other programs ignore it.
pub const PLACED_WIDTH: &str = "operandi_width";

/// A place on the canvas as MaterialX's `xpos` and `ypos`.
pub fn to_mtlx_place(at: [f64; 2]) -> [f64; 2] {
    [at[0] / CELL[0], at[1] / CELL[1]]
}

/// MaterialX's `xpos` and `ypos` as a place on the canvas.
pub fn from_mtlx_place(at: [f64; 2]) -> [f64; 2] {
    [at[0] * CELL[0], at[1] * CELL[1]]
}

/// One step into a group (NG-311a): the graph's n-th Blender group, or its
/// n-th MaterialX nodegraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Group(usize),
    NodeGraph(usize),
}

/// A level address: a stored graph, and the steps into its groups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub graph: u64,
    pub path: Vec<Step>,
}

impl Address {
    /// Reads `mtlx:7` or `mtlxgroup:7-n0`; `None` for any other level.
    pub fn parse(text: &str) -> Option<Result<Self, String>> {
        let (domain, rest) = text.trim().split_once(':')?;
        let bad = || format!("{text} isn't a graph: give mtlx:<graph id> or mtlxgroup:<id>-n<k>");
        match domain {
            DOMAIN => Some(rest.parse().map_err(|_| bad()).map(|graph| Address {
                graph,
                path: Vec::new(),
            })),
            GROUP_DOMAIN => Some(Self::parse_group(rest).ok_or_else(bad)),
            _ => None,
        }
    }

    fn parse_group(rest: &str) -> Option<Self> {
        let mut words = rest.split('-');
        let graph = words.next()?.parse().ok()?;
        let path: Vec<Step> = words
            .map(|w| {
                let (kind, n) = w.split_at_checked(1)?;
                let n = n.parse().ok()?;
                match kind {
                    "g" => Some(Step::Group(n)),
                    "n" => Some(Step::NodeGraph(n)),
                    _ => None,
                }
            })
            .collect::<Option<_>>()?;
        (!path.is_empty()).then_some(Address { graph, path })
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.path.is_empty() {
            return write!(f, "{DOMAIN}:{}", self.graph);
        }
        write!(f, "{GROUP_DOMAIN}:{}", self.graph)?;
        for step in &self.path {
            match step {
                Step::Group(k) => write!(f, "-g{k}")?,
                Step::NodeGraph(k) => write!(f, "-n{k}")?,
            }
        }
        Ok(())
    }
}

/// An input's own value: what it uses with no wire (NG-24). A wired input
/// keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnValue {
    /// As MaterialX writes it (`0.8, 0.3, 0.1`).
    pub text: String,
    /// Set in the graph; `false` when it is the node's default.
    pub set: bool,
    /// The colour space the graph gives it, for colours and pictures.
    pub colorspace: Option<String>,
    /// It names a file (a picture), where `PortType` says only text.
    pub file: bool,
}

/// The real node behind a wire to one part of a port (NG-270a).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Helper {
    /// `extract` node `node` takes this part of an output.
    Extract { node: String, part: PortRef },
    /// `combine` node `node` builds this input from its parts.
    Combine { node: String, input: PortRef },
}

/// Why the graph doesn't render.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The node it stops at, when that is known and on this level.
    pub node: Option<NodeKey>,
    pub reason: String,
}

/// One level of a stored graph, as the Schematic draws it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphLevel {
    pub graph: Graph,
    /// The graph's name, or the group's.
    pub name: String,
    /// Inputs' own values, by the whole port.
    pub values: BTreeMap<PortRef, OwnValue>,
    /// Where nodes sit, for those the graph gives a place.
    pub places: BTreeMap<NodeKey, [f64; 2]>,
    /// How wide nodes were when their places were last set by hand.
    pub placed_widths: BTreeMap<NodeKey, f64>,
    /// Why the graph can't be edited; `None` when it can.
    pub read_only: Option<String>,
    /// The layers that use the graph, in tree order. An edit changes all.
    pub used_by: Vec<NodeId>,
    pub problems: Vec<Problem>,
    /// What each broken node is missing (NG-373).
    pub broken: BTreeMap<NodeKey, String>,
    pub helpers: Vec<Helper>,
}

/// Why graph `g`, used by `used_by`, can't be edited; `None` when it can.
pub fn edit_block(g: &StoredGraph, used_by: &[NodeId]) -> Option<String> {
    if g.materialx.is_none() {
        Some("This is a Blender-style graph: it can be looked at, not edited".into())
    } else if used_by.is_empty() {
        Some("No layer uses this graph any more".into())
    } else {
        None
    }
}

/// The layers using graph `id`, in tree order.
pub fn used_by(tree: &ShaderTree, id: u64) -> Vec<NodeId> {
    tree.nodes
        .iter()
        .filter(|n| matches!(&n.kind, NodeKind::NodeMaterial(m) if m.graph == Some(id)))
        .map(|n| n.id)
        .collect()
}

fn stored(tree: &ShaderTree, id: u64) -> Result<&StoredGraph, String> {
    tree.node_graphs
        .get(id)
        .ok_or_else(|| format!("There's no graph {id} in this scene any more"))
}

/// The level at `address`, or why there is none.
pub fn build(tree: &ShaderTree, address: &Address) -> Result<GraphLevel, String> {
    let g = stored(tree, address.graph)?;
    let mut level = match &g.materialx {
        Some(mx) => {
            let doc = mx.document()?;
            let scope = scope(&doc, &mx.material, address)?;
            let mut level = Reader::new(&doc, scope).read(&mx.material);
            level.problems = problems(g, &level.graph);
            level
        }
        None => blender_level(g, address)?,
    };
    level.graph.domain = DOMAIN.into();
    level.graph.level = address.to_string();
    level.used_by = used_by(tree, address.graph);
    level.read_only = edit_block(g, &level.used_by);
    Ok(level)
}

/// The nodegraph a level shows the inside of (`None` for the whole graph)
/// and the MaterialX name of node `key` there. Inside a group, `key` itself
/// for its Group Input and Group Output.
pub fn locate(
    tree: &ShaderTree,
    address: &Address,
    key: &str,
) -> Result<(Option<String>, String), String> {
    let mx = stored(tree, address.graph)?
        .materialx
        .as_ref()
        .ok_or("This is a Blender-style graph: it can be looked at, not edited")?;
    let doc = mx.document()?;
    let scope = scope(&doc, &mx.material, address)?;
    let missing = || format!("There's no node {key} on this level");
    if let Some(ng) = scope
        && [INPUT_KEY, OUTPUT_KEY].contains(&key)
    {
        // The group's own ports: no element of their own.
        return Ok((Some(ng.name.clone()), key.to_owned()));
    }
    let name = if scope.is_none() && key == OUTPUT_KEY {
        mx.material.as_str()
    } else {
        key.split_once(':')
            .filter(|(kind, _)| [FREE, GROUP].contains(kind))
            .map_or(key, |(_, name)| name)
    };
    let found = match scope {
        Some(ng) => ng.child(name).is_some(),
        None => doc.element(name).is_some_and(is_node),
    };
    found
        .then(|| (scope.map(|ng| ng.name.clone()), name.to_owned()))
        .ok_or_else(missing)
}

/// The nodegraph `address` goes into, `None` for the whole graph.
fn scope<'a>(
    doc: &'a Document,
    material: &str,
    address: &Address,
) -> Result<Option<&'a Element>, String> {
    match address.path.as_slice() {
        [] => Ok(None),
        [Step::NodeGraph(k)] => nodegraphs(doc, material)
            .get(*k)
            .and_then(|name| doc.element(name))
            .map(Some)
            .ok_or_else(|| format!("There's no group {address} in this graph any more")),
        _ => Err(format!("There's no group {address} in this graph")),
    }
}

/// The nodegraphs `n0`, `n1`... stand for: in the order their nodes first
/// show in the view (NG-311a), then any it doesn't reach.
pub fn nodegraphs(doc: &Document, material: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |name: &str| {
        if !out.iter().any(|n| n == name) {
            out.push(name.to_owned());
        }
    };
    if let Ok(g) = view::graph(doc, Some(material)) {
        for n in &g.nodes {
            if let Some((graph, _)) = n.name.split_once('/') {
                add(graph);
            }
        }
    }
    for e in doc.elements.iter().filter(|e| is_nodegraph(e)) {
        add(&e.name);
    }
    out
}

/// A nodegraph people see: one that isn't a custom node's inside.
fn is_nodegraph(e: &Element) -> bool {
    e.category == "nodegraph" && !e.attrs.contains_key("nodedef")
}

/// Whether a document's element is something the Schematic draws.
fn is_node(e: &Element) -> bool {
    match e.category.as_str() {
        "nodegraph" => is_nodegraph(e),
        "surfacematerial" => true,
        "nodedef" | "typedef" | "geompropdef" | "implementation" | "backdrop" => false,
        _ => !e.ty.is_empty(),
    }
}

fn key(kind: &str, name: &str) -> NodeKey {
    NodeKey::first(TargetRef::new(kind, name))
}

fn level_key(text: &str) -> NodeKey {
    NodeKey::parse(text).expect("a level key")
}

fn port(name: &str, ty: PortType, direction: Direction) -> Port {
    // Values are channels (NG-269); shaders and outputs carry something
    // else.
    let value = direction == Direction::Input && ty != PortType::Shader;
    Port {
        name: name.into(),
        label: name.into(),
        direction,
        ty,
        binding: if value {
            Binding::Channel(name.into())
        } else {
            Binding::Domain(name.into())
        },
        fixed: true,
    }
}

/// Reads one scope of a document: the top level or a nodegraph's inside.
struct Reader<'a> {
    doc: &'a Document,
    scope: Option<&'a Element>,
    out: GraphLevel,
}

impl<'a> Reader<'a> {
    fn new(doc: &'a Document, scope: Option<&'a Element>) -> Self {
        Reader {
            doc,
            scope,
            out: GraphLevel::default(),
        }
    }

    fn read(mut self, material: &str) -> GraphLevel {
        self.out.name = self.scope.map_or(material, |g| &g.name).to_owned();
        let elements: Vec<&'a Element> = match self.scope {
            Some(g) => g.children.iter().filter(|e| is_node(e)).collect(),
            None => self
                .doc
                .elements
                .iter()
                .filter(|e| is_node(e))
                .filter(|e| e.category != "surfacematerial" || e.name == material)
                .collect(),
        };
        if let Some(g) = self.scope {
            let outs = g.inputs.iter().map(|p| (p, Direction::Output)).collect();
            self.interface(INPUT_KEY, "Group Input", outs);
        }
        for e in &elements {
            self.node(e);
        }
        if let Some(g) = self.scope {
            let ins = g.outputs.iter().map(|p| (p, Direction::Input)).collect();
            self.interface(OUTPUT_KEY, "Group Output", ins);
        }
        for e in &elements {
            self.wires_into(self.key_of(e), &e.inputs);
        }
        if let Some(g) = self.scope {
            self.wires_into(level_key(OUTPUT_KEY), &g.outputs);
        }
        mark_loops(&mut self.out);
        fold_parts(&mut self.out);
        self.out
    }

    fn key_of(&self, e: &Element) -> NodeKey {
        match e.category.as_str() {
            "surfacematerial" => level_key(OUTPUT_KEY),
            "nodegraph" => key(GROUP, &e.name),
            _ => key(FREE, &e.name),
        }
    }

    /// The Group Input or Group Output of a nodegraph seen from inside.
    fn interface(&mut self, at: &str, label: &str, ports: Vec<(&MtlxPort, Direction)>) {
        self.out.graph.nodes.push(Node {
            key: level_key(at),
            kind: at.replace("level:", ""),
            role: NodeRole::Locked,
            label: label.into(),
            detail: None,
            ports: ports
                .into_iter()
                .map(|(p, d)| port(&p.name, port_type(&p.ty), d))
                .collect(),
            broken: false,
        });
    }

    fn node(&mut self, e: &Element) {
        let node_key = self.key_of(e);
        let (kind, role) = match e.category.as_str() {
            "surfacematerial" => ("output".to_owned(), NodeRole::Locked),
            "nodegraph" => (GROUP.to_owned(), NodeRole::Stored),
            // As `operandi.graph.kinds` names what the Add menu makes.
            c => (format!("{FREE}:{c}:{}", e.ty), NodeRole::Stored),
        };
        let declared = if e.category == "nodegraph" {
            None
        } else {
            declared::of(self.doc, e).map(|d| (d.inputs, d.outputs))
        };
        let (mut inputs, outputs) = declared.unwrap_or_default();
        for p in &e.inputs {
            match inputs.iter_mut().find(|i| i.name == p.name) {
                // The node's own type wins (a colour times a float).
                Some(i) if !p.ty.is_empty() => i.ty.clone_from(&p.ty),
                Some(_) => {}
                None => inputs.push(MtlxPort {
                    value: None,
                    held: None,
                    ..p.clone()
                }),
            }
        }
        let mut ports: Vec<Port> = Vec::new();
        for p in &inputs {
            let own = e.input(&p.name);
            self.value(&node_key, p, own);
            ports.push(port(&p.name, port_type(&p.ty), Direction::Input));
        }
        ports.extend(
            outputs_of(e, outputs)
                .iter()
                .map(|(name, ty)| port(name, port_type(ty), Direction::Output)),
        );
        if let Some(at) = place(e) {
            self.out.places.insert(node_key.clone(), at);
            let width = e.attrs.get(PLACED_WIDTH).and_then(|w| w.parse().ok());
            if let Some(w) = width.filter(|w: &f64| w.is_finite()) {
                let width = w * CELL[0];
                self.out.placed_widths.insert(node_key.clone(), width);
            }
        }
        self.out.graph.nodes.push(Node {
            key: node_key,
            detail: crate::nodes::graph_add_list::graph_kind(&e.category, &e.ty)
                .map(|k| k.label.to_owned())
                .or_else(|| (role == NodeRole::Stored).then(|| e.category.clone())),
            kind,
            role,
            label: e.name.clone(),
            ports,
            broken: false,
        });
    }

    /// Keeps the value input `declared` uses with no wire: the node's own,
    /// else its default.
    fn value(&mut self, node: &NodeKey, declared: &MtlxPort, own: Option<&MtlxPort>) {
        let set = own.is_some_and(|p| p.value.is_some() || p.held.is_some());
        let from = own.filter(|_| set).unwrap_or(declared);
        let Some(value) = from.value.as_ref().or(from.held.as_ref()) else {
            return;
        };
        if value.is_empty() && port_type(&declared.ty) == PortType::Shader {
            return;
        }
        let text = if declared.ty == "filename" && set {
            format!("{}{value}", from.fileprefix)
        } else {
            value.clone()
        };
        let coloured = matches!(declared.ty.as_str(), "color3" | "color4" | "filename");
        self.out.values.insert(
            PortRef::new(node.clone(), &declared.name),
            OwnValue {
                text,
                set,
                colorspace: from.colorspace.clone().filter(|_| coloured && set),
                file: declared.ty == "filename",
            },
        );
    }

    /// Where input `p` reads from, `None` when it isn't wired; an error
    /// when what it names is gone.
    fn source(&self, p: &MtlxPort) -> Option<Result<PortRef, String>> {
        let gone = |what: &str| Err(format!("{} reads {what}, which isn't here", p.name));
        if let Some(i) = &p.interfacename {
            let known = self.scope?.input(i).is_some();
            return Some(if known {
                Ok(PortRef::new(level_key(INPUT_KEY), i))
            } else {
                gone(i)
            });
        }
        if let Some(name) = &p.nodegraph {
            let found = self
                .doc
                .elements
                .iter()
                .find(|e| is_nodegraph(e) && &e.name == name)
                .filter(|_| self.scope.is_none());
            let output = found.and_then(|g| match &p.output {
                Some(o) => g.outputs.iter().find(|q| &q.name == o),
                None => g.outputs.first(),
            });
            return Some(match output {
                Some(o) => Ok(PortRef::new(key(GROUP, name), &o.name)),
                None => gone(name),
            });
        }
        let name = p.nodename.as_ref()?;
        let found = match self.scope {
            Some(g) => g.child(name),
            None => self.doc.element(name),
        };
        Some(match found.filter(|e| is_node(e)) {
            Some(e) => Ok(PortRef::new(
                self.key_of(e),
                p.output.as_deref().unwrap_or(OUT),
            )),
            None => gone(name),
        })
    }

    fn wires_into(&mut self, to: NodeKey, inputs: &[MtlxPort]) {
        for p in inputs {
            match self.source(p) {
                None => {}
                Some(Ok(from)) => {
                    self.keep_output(&from, &p.ty);
                    self.out.graph.wires.push(Wire {
                        from,
                        to: PortRef::new(to.clone(), &p.name),
                    });
                }
                Some(Err(reason)) => {
                    self.out.broken.entry(to.clone()).or_insert(reason);
                    set_broken(&mut self.out.graph, &to);
                }
            }
        }
    }

    /// A wire can read an output nothing declares (an unknown node's): it
    /// still gets a port, of the type the input takes.
    fn keep_output(&mut self, from: &PortRef, ty: &str) {
        let node = self.out.graph.nodes.iter_mut().find(|n| n.key == from.node);
        if let Some(n) = node.filter(|n| n.port(Direction::Output, &from.port).is_none()) {
            n.ports
                .push(port(&from.port, port_type(ty), Direction::Output));
        }
    }
}

/// Node `e`'s outputs by name and type; `declared` are its definition's.
fn outputs_of(e: &Element, declared: Vec<MtlxPort>) -> Vec<(String, String)> {
    let own = if declared.is_empty() {
        e.outputs.clone()
    } else {
        declared
    };
    if own.is_empty() && e.category != "nodegraph" && e.ty != "multioutput" {
        return vec![(OUT.into(), e.ty.clone())];
    }
    own.into_iter().map(|p| (p.name, p.ty)).collect()
}

fn place(e: &Element) -> Option<[f64; 2]> {
    let read = |k: &str| {
        e.attrs
            .get(k)?
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
    };
    Some(from_mtlx_place([read("xpos")?, read("ypos")?]))
}

fn set_broken(g: &mut Graph, node: &NodeKey) {
    if let Some(n) = g.nodes.iter_mut().find(|n| &n.key == node) {
        n.broken = true;
    }
}

/// A file can bring in a loop (NG-32): its nodes show broken.
fn mark_loops(level: &mut GraphLevel) {
    if !has_loop(&level.graph) {
        return;
    }
    for k in level.graph.nodes_in_loops() {
        set_broken(&mut level.graph, &k);
        level
            .broken
            .entry(k)
            .or_insert_with(|| "It depends on itself".into());
    }
}

/// Whether any wires go round in a circle. Cheap, unlike naming the nodes,
/// so a big graph without one costs one pass.
fn has_loop(g: &Graph) -> bool {
    let mut waiting: BTreeMap<&NodeKey, usize> = g.nodes.iter().map(|n| (&n.key, 0)).collect();
    let mut feeds: BTreeMap<&NodeKey, Vec<&NodeKey>> = BTreeMap::new();
    for w in &g.wires {
        *waiting.entry(&w.to.node).or_default() += 1;
        feeds.entry(&w.from.node).or_default().push(&w.to.node);
    }
    let mut ready: Vec<&NodeKey> = waiting
        .iter()
        .filter(|(_, n)| **n == 0)
        .map(|(k, _)| *k)
        .collect();
    let mut done = 0;
    while let Some(k) = ready.pop() {
        done += 1;
        for to in feeds.get(k).into_iter().flatten() {
            let n = waiting.entry(to).or_default();
            *n -= 1;
            if *n == 0 {
                ready.push(to);
            }
        }
    }
    done < waiting.len()
}

// ---------------------------------------------------------------------------
// Part wires (NG-270a).

/// The name and MaterialX category of a free node.
fn free_category(n: &Node) -> Option<(&str, &str)> {
    let category = n.kind.strip_prefix("free:")?.split(':').next()?;
    Some((&n.key.target.id, category))
}

/// Shows `extract` and `combine` nodes as wires to parts of ports, as the
/// board does. One that can't be shown so stays a node.
fn fold_parts(level: &mut GraphLevel) {
    let named = |level: &GraphLevel, prefix: &str| -> Vec<(NodeKey, String)> {
        level
            .graph
            .nodes
            .iter()
            .filter(|n| !n.broken)
            .filter_map(|n| {
                let (name, category) = free_category(n)?;
                category
                    .starts_with(prefix)
                    .then(|| (n.key.clone(), name.to_owned()))
            })
            .collect()
    };
    let mut gone = BTreeSet::new();
    for (node, name) in named(level, "extract") {
        if let Some(part) = fold_extract(level, &node) {
            level.helpers.push(Helper::Extract { node: name, part });
            gone.insert(node);
        }
    }
    level.graph.wires.retain(|w| !gone.contains(&w.to.node));
    for (node, name) in named(level, "combine") {
        if let Some(input) = fold_combine(level, &node) {
            level.helpers.push(Helper::Combine { node: name, input });
            gone.insert(node);
        }
    }
    level.graph.nodes.retain(|n| !gone.contains(&n.key));
    level.graph.wires.retain(|w| !gone.contains(&w.from.node));
    level.values.retain(|p, _| !gone.contains(&p.node));
    level.places.retain(|k, _| !gone.contains(k));
    level.placed_widths.retain(|k, _| !gone.contains(k));
}

fn port_ty(g: &Graph, end: &PortRef, direction: Direction) -> Option<PortType> {
    Some(g.node(&end.node)?.port(direction, &end.port)?.ty.clone())
}

/// Moves what extract `node` feeds onto the part of its source it takes.
/// `None` (nothing changed) when that part isn't known, or nothing reads it.
fn fold_extract(level: &mut GraphLevel, node: &NodeKey) -> Option<PortRef> {
    let into = |port: &str| {
        level
            .graph
            .wires
            .iter()
            .find(|w| w.to.node == *node && w.to.port == port)
    };
    let from = into("in")?.from.clone();
    if from.component.is_some() || into("index").is_some() {
        return None;
    }
    let ty = port_ty(&level.graph, &from, Direction::Output)?;
    let index = level
        .values
        .get(&PortRef::new(node.clone(), "index"))
        .and_then(|v| v.text.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let (part, _) = ty.components().get(index)?;
    let part = PortRef::part(from.node, from.port, *part);
    let mut read = false;
    for w in level.graph.wires.iter_mut() {
        if w.from.node == *node {
            w.from = part.clone();
            read = true;
        }
    }
    read.then_some(part)
}

/// Moves what drives combine `node` onto the parts of the one input it
/// feeds, whose own value becomes the combine's unwired numbers. `None`
/// (nothing changed) when it feeds anything else.
fn fold_combine(level: &mut GraphLevel, node: &NodeKey) -> Option<PortRef> {
    let mut outs = level.graph.wires.iter().filter(|w| w.from.node == *node);
    let out = outs.next()?;
    if outs.next().is_some() || out.from.component.is_some() || out.to.component.is_some() {
        return None;
    }
    let to = out.to.clone();
    let parts = port_ty(&level.graph, &to, Direction::Input)?.components();
    let combine = level.graph.node(node)?;
    let inputs: Vec<String> = combine
        .ports
        .iter()
        .filter(|p| p.direction == Direction::Input)
        .map(|p| p.name.clone())
        .collect();
    // A colour and a float into a color4 has no part of its own to show.
    let plain = combine
        .ports
        .iter()
        .filter(|p| p.direction == Direction::Input)
        .all(|p| p.ty == PortType::Number);
    if !plain || parts.is_empty() || parts.len() != inputs.len() {
        return None;
    }
    let mut own = Vec::new();
    for ((part, _), input) in parts.iter().zip(&inputs) {
        let end = PortRef::new(node.clone(), input);
        let number = level.values.get(&end).map_or("0", |v| v.text.as_str());
        let mut number = number.trim().to_owned();
        for w in level.graph.wires.iter_mut().filter(|w| w.to == end) {
            w.to = PortRef::part(to.node.clone(), &to.port, *part);
            number = "0".into();
        }
        own.push(number);
    }
    level.values.insert(
        to.clone(),
        OwnValue {
            text: own.join(", "),
            set: true,
            colorspace: None,
            file: false,
        },
    );
    Some(to)
}

/// What stops graph `g` rendering, placed on the nodes of `shown`.
fn problems(g: &StoredGraph, shown: &Graph) -> Vec<Problem> {
    let Some(mx) = &g.materialx else {
        return Vec::new();
    };
    mx.unsupported()
        .iter()
        .map(|(name, what)| {
            if *name == mx.material {
                return Problem {
                    node: None,
                    reason: what.clone(),
                };
            }
            let node = [FREE, GROUP]
                .iter()
                .map(|kind| key(kind, name))
                .find(|k| shown.node(k).is_some());
            Problem {
                node,
                reason: format!("{name} ({what}) can't be rendered"),
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Blender-style graphs: read only (NG-311a).

fn socket_type(kind: SocketType) -> PortType {
    match kind {
        SocketType::Value => PortType::Number,
        SocketType::Rgba => PortType::Color4,
        SocketType::Vector => PortType::Vector3,
        SocketType::Int => PortType::Integer,
        SocketType::Boolean => PortType::Boolean,
        SocketType::Shader => PortType::Shader,
        SocketType::String => PortType::Text,
    }
}

/// A socket's type where the file doesn't say: its name tells a shader, a
/// colour or a vector apart, anything else is a number. The graph is read
/// only, so this only picks a colour for its dot.
fn named_type(socket: &str) -> PortType {
    match socket {
        "BSDF" | "Shader" | "Emission" | "Surface" | "Volume" => PortType::Shader,
        "Color" | "Color1" | "Color2" | "Base Color" => PortType::Color4,
        "Vector" | "Normal" | "UV" | "Generated" | "Object" | "Displacement" => PortType::Vector3,
        _ => PortType::Number,
    }
}

fn blender_level(g: &StoredGraph, address: &Address) -> Result<GraphLevel, String> {
    let (name, nodes, links) = match address.path.last() {
        None => (&g.material.name, &g.material.nodes, &g.material.links),
        Some(Step::Group(k)) => g
            .groups
            .get(*k)
            .map(|x| (&x.name, &x.nodes, &x.links))
            .ok_or_else(|| format!("There's no group {address} in this graph"))?,
        Some(Step::NodeGraph(_)) => {
            return Err(format!("There's no group {address} in this graph"));
        }
    };
    let mut out = GraphLevel {
        name: name.clone(),
        ..GraphLevel::default()
    };
    for n in nodes {
        blender_node(&mut out, g, n, links);
    }
    out.graph.wires = links
        .iter()
        .map(|l| Wire {
            from: PortRef::new(key(FREE, l.from.node()), l.from.key()),
            to: PortRef::new(key(FREE, l.to.node()), l.to.key()),
        })
        .collect();
    out.problems = g
        .material
        .unsupported(&g.groups)
        .into_iter()
        .map(|(name, what)| Problem {
            node: Some(key(FREE, name)).filter(|k| out.graph.node(k).is_some()),
            reason: format!("{name} ({what}) can't be rendered"),
        })
        .collect();
    Ok(out)
}

fn blender_node(out: &mut GraphLevel, g: &StoredGraph, n: &GraphNode, links: &[GraphLink]) {
    let node_key = key(FREE, &n.name);
    let mut ports: Vec<Port> = Vec::new();
    for (name, v) in &n.inputs {
        ports.push(port(name, socket_type(v.kind), Direction::Input));
        let text = match &v.value {
            serde_json::Value::String(s) => s.clone(),
            _ => v
                .numbers()
                .iter()
                .map(f64::to_string)
                .collect::<Vec<_>>()
                .join(", "),
        };
        out.values.insert(
            PortRef::new(node_key.clone(), name),
            OwnValue {
                text,
                set: true,
                colorspace: None,
                file: false,
            },
        );
    }
    let ends = links
        .iter()
        .flat_map(|l| [(&l.to, Direction::Input), (&l.from, Direction::Output)]);
    for (end, direction) in ends.filter(|(end, _)| end.node() == n.name) {
        if !ports
            .iter()
            .any(|p| p.direction == direction && p.name == end.key())
        {
            ports.push(port(end.key(), named_type(end.name()), direction));
        }
    }
    if let Some([x, y]) = n.location() {
        // Blender's places grow upward; the canvas grows down.
        out.places.insert(node_key.clone(), [x, -y]);
    }
    let opens = n
        .group_name()
        .is_some_and(|name| g.groups.iter().any(|x| x.name == name));
    out.graph.nodes.push(Node {
        key: node_key,
        kind: if opens {
            GROUP.into()
        } else {
            n.idname.clone()
        },
        role: NodeRole::Stored,
        label: n.name.clone(),
        detail: Some(crate::node_graph::type_label(&n.idname).to_owned()),
        ports,
        broken: false,
    });
}

/// An own value as a script reads it: numbers, a switch, or text.
pub fn value_json(ty: &PortType, text: &str) -> serde_json::Value {
    use serde_json::json;
    match (ty, numbers(text).as_deref()) {
        (PortType::Boolean, Some([n])) => json!(*n != 0.),
        (PortType::Integer, Some([n])) if n.fract() == 0. => json!(*n as i64),
        (PortType::Text, _) | (_, None) => json!(text),
        (_, Some([n])) => json!(n),
        (_, Some(ns)) => json!(ns),
    }
}

#[cfg(test)]
#[path = "mtlx_graph_tests.rs"]
mod tests;
