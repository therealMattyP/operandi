//! A MaterialX document's nodes as standard nodes only, under names of
//! their own, so they can sit in another document (a graph layer mixed
//! over the shader tree's surface, `tree_graph_layer`).
//!
//! Nodegraphs, `interfacename` wires, custom nodes the document implements
//! as nodegraphs and the shader libraries' helper nodes (gltf_colorimage,
//! UsdUVTexture...) are expanded in place; nodes on constants become their
//! value (`constants`). A node nobody defines gives its input, or a middle
//! value, and is named in the notes.
use super::constants::{self, text, width};
use super::doc::{Document, Element, Port};
use super::stdlib;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// How deep nodes and nodegraphs may nest.
const MAX_DEPTH: usize = 256;
/// What a node with no standard form gives: the middle of 0..1.
const MIDDLE: f64 = 0.5;

/// Element names under one prefix, each used once.
#[derive(Debug, Default)]
pub(super) struct Names {
    prefix: String,
    used: BTreeSet<String>,
}
impl Names {
    pub fn new(prefix: &str) -> Self {
        Self {
            prefix: prefix.into(),
            used: BTreeSet::new(),
        }
    }
    /// A new element name from `base`.
    pub fn fresh(&mut self, base: &str) -> String {
        let base = format!("{}{}", self.prefix, super::from_cycles::safe(base));
        let mut name = base.clone();
        let mut n = 2;
        while !self.used.insert(name.clone()) {
            name = format!("{base}_{n}");
            n += 1;
        }
        name
    }
    pub fn take(&mut self, name: &str) {
        self.used.insert(name.into());
    }
}

/// Where `interfacename` wires of a node list lead.
#[derive(Clone, Copy)]
enum Outer<'a> {
    Top,
    /// A nodegraph's own inputs.
    Graph(&'a Element),
    /// The inputs of the node a nodegraph implements, in its frame, else
    /// its definition's defaults.
    Node {
        node: &'a Element,
        at: usize,
        def: &'a Element,
    },
}

#[derive(Clone, Copy)]
struct Frame<'a> {
    nodes: &'a [Element],
    outer: Outer<'a>,
}

pub(super) struct Expand<'a> {
    doc: &'a Document,
    folder: &'a Path,
    frames: Vec<Frame<'a>>,
    graph_frames: BTreeMap<&'a str, usize>,
    node_frames: BTreeMap<(usize, &'a str), usize>,
    /// Nodes done: what reads their output gets this (its `output` is
    /// the reader's when the node has several).
    done: BTreeMap<(usize, &'a str), Option<Port>>,
    pub names: Names,
    pub elements: Vec<Element>,
    pub notes: BTreeSet<String>,
    depth: usize,
}

impl<'a> Expand<'a> {
    /// Relative pictures in `doc` are read from `folder`.
    pub fn new(doc: &'a Document, folder: &'a Path, prefix: &str) -> Self {
        Self {
            doc,
            folder,
            frames: vec![Frame {
                nodes: &doc.elements,
                outer: Outer::Top,
            }],
            graph_frames: BTreeMap::new(),
            node_frames: BTreeMap::new(),
            done: BTreeMap::new(),
            names: Names::new(prefix),
            elements: Vec::new(),
            notes: BTreeSet::new(),
            depth: 0,
        }
    }

    /// The frame `node`'s implementation `graph` is read in.
    pub fn enter(
        &mut self,
        at: usize,
        node: &'a Element,
        def: &'a Element,
        graph: &'a Element,
    ) -> usize {
        let next = self.frames.len();
        let k = *self.node_frames.entry((at, &node.name)).or_insert(next);
        if k == next {
            self.frames.push(Frame {
                nodes: &graph.children,
                outer: Outer::Node { node, at, def },
            });
        }
        k
    }

    fn graph(&mut self, name: &str) -> Option<(usize, &'a Element)> {
        let doc = self.doc;
        let ng = doc
            .elements
            .iter()
            .find(|e| e.category == "nodegraph" && e.name == name)?;
        let next = self.frames.len();
        let k = *self.graph_frames.entry(&ng.name).or_insert(next);
        if k == next {
            self.frames.push(Frame {
                nodes: &ng.children,
                outer: Outer::Graph(ng),
            });
        }
        Some((k, ng))
    }

    /// Where `p` leads through interfaces and nodegraph outputs: the port
    /// that holds a value or reads a node, and the frame it is in.
    fn follow(&mut self, mut at: usize, mut p: &'a Port) -> Option<(usize, &'a Port)> {
        for _ in 0..MAX_DEPTH {
            if let Some(i) = &p.interfacename {
                (at, p) = match self.frames[at].outer {
                    Outer::Top => return None,
                    Outer::Graph(ng) => (0, ng.input(i)?),
                    Outer::Node { node, at, def } => match node.input(i) {
                        Some(q) => (at, q),
                        // A default is a value: any frame reads it.
                        None => (at, def.input(i)?),
                    },
                };
            } else if let Some(g) = &p.nodegraph {
                let (k, ng) = self.graph(g)?;
                let out = match &p.output {
                    Some(o) => ng.outputs.iter().find(|q| &q.name == o),
                    None => ng.outputs.first(),
                }?;
                (at, p) = (k, out);
            } else {
                return Some((at, p));
            }
        }
        None
    }

    fn element(&self, at: usize, name: &str) -> Option<(usize, &'a Element)> {
        let find = |k: usize| {
            self.frames[k]
                .nodes
                .iter()
                .find(|e| e.name == name)
                .map(|e| (k, e))
        };
        // A nodegraph's node may read the top level.
        find(at).or_else(|| find(0))
    }

    /// The surface shader node `p` reads, and its frame.
    pub fn shader(&mut self, at: usize, p: &'a Port) -> Option<(usize, &'a Element)> {
        let (mut at, mut p) = self.follow(at, p)?;
        for _ in 0..MAX_DEPTH {
            let (k, el) = self.element(at, p.nodename.as_deref()?)?;
            if el.category != "dot" {
                return Some((k, el));
            }
            (at, p) = self.follow(k, el.input("in")?)?;
        }
        None
    }

    /// `p` with everything it reads written out: a value, or a wire to
    /// one of [`Self::elements`]. `None` when nothing sets it.
    pub fn port(&mut self, at: usize, p: &'a Port) -> Option<Port> {
        let (k, q) = self.follow(at, p)?;
        let mut out = match &q.nodename {
            Some(n) => self.node(k, n, q.output.as_deref())?,
            None => {
                let mut v = q.clone();
                if q.ty == "filename" {
                    let file = format!("{}{}", q.fileprefix, q.value.as_deref()?);
                    v.value = Some(self.folder.join(file).to_string_lossy().into_owned());
                    v.fileprefix = String::new();
                } else {
                    v.value.as_ref()?;
                }
                v
            }
        };
        out.name = p.name.clone();
        out.ty = p.ty.clone();
        out.colorspace = out.colorspace.or_else(|| p.colorspace.clone());
        Some(out)
    }

    /// What output `output` of node `name` gives.
    fn node(&mut self, at: usize, name: &str, output: Option<&str>) -> Option<Port> {
        let (at, el) = self.element(at, name)?;
        let picked = |mut p: Port| {
            if p.nodename.is_some() && p.output.is_some() {
                p.output = output.map(str::to_owned);
            }
            p
        };
        if el.category == "dot" {
            return self.port(at, el.input("in")?);
        }
        if stdlib::standard_nodedef(el).is_none()
            && let Some((def, graph)) = self.implementation(el)
        {
            if self.depth >= MAX_DEPTH {
                return None;
            }
            let k = self.enter(at, el, def, graph);
            let out = match output {
                Some(o) => graph.outputs.iter().find(|q| q.name == o),
                None => graph.outputs.first(),
            }?;
            self.depth += 1;
            let v = self.port(k, out);
            self.depth -= 1;
            return v;
        }
        let key = (at, el.name.as_str());
        if let Some(p) = self.done.get(&key) {
            return p.clone().map(picked);
        }
        // A node that feeds itself reads nothing.
        self.done.insert(key, None);
        let p = self.write(at, el);
        self.done.insert(key, p.clone());
        p.map(picked)
    }

    fn implementation(&self, el: &'a Element) -> Option<(&'a Element, &'a Element)> {
        let doc = self.doc;
        let own = doc
            .all("nodedef")
            .find(|d| {
                d.attrs.get("node") == Some(&el.category)
                    && (el.ty.is_empty()
                        || d.outputs.iter().any(|o| o.ty == el.ty)
                        || el.ty == "multioutput")
            })
            .and_then(|d| {
                let g = doc
                    .all("nodegraph")
                    .find(|g| g.attrs.get("nodedef") == Some(&d.name))?;
                Some((d, g))
            });
        own.or_else(|| stdlib::implementation(el))
    }

    /// Writes standard node `el` under a new name.
    fn write(&mut self, at: usize, el: &'a Element) -> Option<Port> {
        self.depth += 1;
        let inputs: Vec<Port> = if self.depth > MAX_DEPTH {
            Vec::new()
        } else {
            el.inputs.iter().filter_map(|p| self.port(at, p)).collect()
        };
        self.depth -= 1;
        let mut out = Element {
            category: el.category.clone(),
            ty: el.ty.clone(),
            inputs,
            outputs: el.outputs.clone(),
            ..Element::default()
        };
        if stdlib::standard_nodedef(&out).is_none() {
            // Not a node MaterialX knows (or not with these inputs).
            self.notes.insert(format!(
                "{} ({}) has no standard MaterialX node",
                el.name, el.category
            ));
            let same = out.inputs.into_iter().find(|p| p.ty == el.ty);
            return Some(same.unwrap_or(Port {
                ty: el.ty.clone(),
                value: Some(text(&vec![MIDDLE; width(&el.ty)])),
                ..Port::default()
            }));
        }
        if let Some(v) = constants::element(&out) {
            return Some(Port {
                ty: el.ty.clone(),
                value: Some(text(&v)),
                ..Port::default()
            });
        }
        out.name = self.names.fresh(&el.name);
        let several = el.outputs.len() > 1 || el.ty == "multioutput";
        let port = Port {
            ty: el.ty.clone(),
            nodename: Some(out.name.clone()),
            // Filled in by the reader.
            output: several.then(String::new),
            ..Port::default()
        };
        self.elements.push(out);
        Some(port)
    }
}
