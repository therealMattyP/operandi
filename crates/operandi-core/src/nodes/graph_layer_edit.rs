//! Edits of a Node Material layer's MaterialX graph (J3, J4). Wires, new and
//! deleted nodes are in `graph_layer_wires.rs`.
//!
//! The graph's text is the only copy there is (`MaterialXGraph::text`), so
//! an edit reads it, checks what is asked against what the nodes declare,
//! changes the pieces it names ([`Source`]) and stores the new text. A
//! refused edit says why in one sentence and changes nothing.
//!
//! Every layer that uses the graph follows, because they all read the same
//! one. The undo side of a drag is in `editor/graph_drag.rs`.
pub use super::graph_layer_groups::NewPort;
use crate::Result;
pub use crate::editor::graph_drag::Gesture;
use crate::materialx::declared::{self, Declared};
use crate::materialx::doc::{Document, Element, Port};
use crate::materialx::source::{NodeAt, Source};
use crate::node_graph::MaterialXGraph;
use crate::nodes::material_graph::OUTPUT_KEY;
use crate::nodes::{material_parts, mtlx_graph};
use crate::shader_tree::ShaderTree;
use std::sync::Arc;

/// One change to a graph.
#[derive(Clone, Debug, PartialEq)]
pub enum GraphEdit {
    /// Input `input` of a node (or of a node graph, for a value its nodes
    /// read) gets `value`, as MaterialX writes it (`0.5, 0.5, 0.5`). `None`
    /// puts back the node's default.
    SetValue {
        node: NodeAt,
        input: String,
        value: Option<String>,
    },
    /// Wires `from`'s `output` into `to`'s `input`, replacing the wire
    /// there. Either port may name a part of itself (`out.g`, `fg.r`).
    Connect {
        from: NodeAt,
        output: String,
        to: NodeAt,
        input: String,
    },
    /// Takes the wires off these inputs, so their own values apply again:
    /// one wire, or all a cut line crossed.
    Disconnect(Vec<(NodeAt, String)>),
    /// A new node of a listed kind (`noise3d`, `color3`), at a place in
    /// MaterialX units. Without a name it is named after its kind.
    Add {
        nodegraph: Option<String>,
        category: String,
        ty: String,
        name: Option<String>,
        at: [f64; 2],
    },
    /// Deletes nodes with their wires.
    Delete(Vec<NodeAt>),
    /// Moves nodes to places in MaterialX units. The picture stays the same.
    Move(Vec<(NodeAt, [f64; 2])>),
    /// A move by hand: each node's place, and how wide it was drawn then,
    /// both in MaterialX units. The width lets the Schematic see that a
    /// node has grown since (NG-311d). The picture stays the same.
    Arrange(Vec<(NodeAt, [f64; 2], f64)>),
    /// Puts two or more nodes into a new group where they were, with a port
    /// for each wire over its edge. The picture stays the same.
    Group {
        nodes: Vec<NodeAt>,
        name: Option<String>,
    },
    /// Puts a group's nodes back beside it. The picture stays the same.
    Ungroup(NodeAt),
    RenameGroup {
        group: NodeAt,
        name: String,
    },
    /// Adds a port to a group's edge, with the wires given.
    AddPort {
        group: NodeAt,
        port: NewPort,
    },
    /// Renames a group's port, or moves it among those on its side.
    SetPort {
        group: NodeAt,
        port: String,
        name: Option<String>,
        index: Option<usize>,
    },
    /// Takes a port off a group with its wires.
    RemovePort {
        group: NodeAt,
        port: String,
    },
    /// Several edits as one, each made on what the one before left: a new
    /// node put into a link, a wire moved to another input. When one is
    /// refused, none is made.
    Steps {
        /// The undo step's name.
        label: String,
        edits: Vec<GraphEdit>,
    },
}

/// The key the Schematic and scripts give a node of a graph.
fn key(node: &NodeAt) -> String {
    format!("free:{}", node.name)
}

/// The group's own ports, seen from inside: a [`NodeAt`] whose name is their
/// key (`level:input`, `level:output`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Input,
    Output,
}

pub(super) fn side(node: &NodeAt) -> Option<Side> {
    match node.name.as_str() {
        mtlx_graph::INPUT_KEY => Some(Side::Input),
        OUTPUT_KEY => Some(Side::Output),
        _ => None,
    }
}

/// What people call a node.
pub(super) fn shown(node: &NodeAt) -> &str {
    match side(node) {
        None => &node.name,
        Some(Side::Input) => "Group Input",
        Some(Side::Output) => "Group Output",
    }
}

/// An edit's view of the graph: what its nodes declare, and the text to
/// change.
pub(super) struct Editing {
    pub(super) doc: Arc<Document>,
    pub(super) source: Source,
}

impl Editing {
    /// The node graph called `name`.
    pub(super) fn group(&self, name: Option<&str>) -> Option<&Element> {
        self.doc
            .all("nodegraph")
            .find(|e| Some(e.name.as_str()) == name)
    }

    /// The element of `node`: a node, or a node graph as a node.
    pub(super) fn element(&self, node: &NodeAt) -> Result<&Element> {
        if side(node).is_some() {
            return Err(
                "Group Input and Group Output are the group's own ports: they can't be moved, \
                 deleted or given a value"
                    .into(),
            );
        }
        let found = match &node.nodegraph {
            None => self.doc.element(&node.name),
            Some(g) => self.group(Some(g)).and_then(|g| g.child(&node.name)),
        };
        found.ok_or_else(|| format!("There's no node {} on this level", key(node)))
    }

    fn declared(&self, node: &NodeAt) -> Result<Declared> {
        let el = self.element(node)?;
        declared::of(&self.doc, el)
            .ok_or_else(|| format!("Operandi doesn't know the inputs of a {} node", el.category))
    }

    /// Input `input` of `node` as declared, and as the node has it now.
    pub(super) fn input(&self, node: &NodeAt, input: &str) -> Result<(Port, Option<Port>)> {
        match side(node) {
            Some(Side::Output) => {
                let group = self.group(node.nodegraph.as_deref());
                let port = group.and_then(|g| g.outputs.iter().find(|p| p.name == input));
                return port
                    .map(|p| (p.clone(), Some(p.clone())))
                    .ok_or_else(|| format!("This group has no output {input}"));
            }
            Some(Side::Input) => {
                return Err("Nothing goes into Group Input from inside the group".into());
            }
            None => {}
        }
        let own = self.element(node)?.input(input).cloned();
        let declared = match self.declared(node) {
            Ok(d) => d.input(input).cloned(),
            // A node this build doesn't know still says its own inputs.
            Err(reason) if own.is_none() => return Err(reason),
            Err(_) => None,
        };
        let port = declared
            .or_else(|| own.clone())
            .ok_or_else(|| format!("{} has no input {input}", node.name))?;
        Ok((port, own))
    }

    fn set_value(&mut self, node: &NodeAt, input: &str, value: Option<&str>) -> Result<String> {
        self.element(node)?;
        let label = format!("Edit {} {input}", node.name);
        let (whole, part) = material_parts::split(input);
        if part.is_some() || self.combine_for(node, whole).is_some() {
            self.set_parts(node, whole, part, value)?;
            return Ok(label);
        }
        let (port, own) = self.input(node, input)?;
        if let Some(p) = &own {
            if let Some(from) = &p.interfacename {
                let group = node.nodegraph.as_deref().unwrap_or_default();
                return Err(format!(
                    "{} takes {input} from {from} on the group {group}: change it there",
                    node.name
                ));
            }
            if wired(p) {
                return Err(format!(
                    "{}'s {input} is wired: unplug it to give it a value",
                    node.name
                ));
            }
        }
        match value {
            Some(v) => {
                let v = tidy_value(&port.ty, v)?;
                self.source.set_value(node, input, &port.ty, &v)?;
            }
            None if self.element(node)?.category == "nodegraph" => {
                return Err(format!(
                    "{}'s {input} has no default to go back to",
                    node.name
                ));
            }
            None => self
                .source
                .reset_value(node, input, port.value.as_deref())?,
        }
        Ok(label)
    }

    /// A value for one part of input `input`, or for the whole of one whose
    /// parts are wired apart: those keep their wires.
    fn set_parts(
        &mut self,
        node: &NodeAt,
        input: &str,
        part: Option<&str>,
        value: Option<&str>,
    ) -> Result<()> {
        let (port, own) = self.input(node, input)?;
        material_parts::end_type(&port.ty, part, &format!("{}'s {input}", node.name))?;
        let list = material_parts::parts(&port.ty).unwrap_or_default();
        let given = match value {
            Some(v) if part.is_some() => tidy_value("float", v)?,
            Some(v) => tidy_value(&port.ty, v)?,
            None => port.value.clone().unwrap_or_default(),
        };
        let given = material_parts::numbers(&given, list.len());
        let split = self.combine_for(node, input).is_some();
        if !split {
            let now = own.as_ref().and_then(|p| p.value.clone()).or(port.value);
            let mut now = material_parts::numbers(&now.unwrap_or_default(), list.len());
            for (k, p) in list.iter().enumerate() {
                if part == Some(*p) {
                    now[k] = given[k];
                }
            }
            let text: Vec<String> = now.iter().map(f64::to_string).collect();
            return self
                .set_value(node, input, Some(&text.join(", ")))
                .map(|_| ());
        }
        for (k, p) in list.iter().enumerate() {
            if part.is_some_and(|only| only != *p) {
                continue;
            }
            let Some((combine, end)) = self.part_end(node, &port, p) else {
                continue;
            };
            let is_wired = self.input(&combine, &end)?.1.as_ref().is_some_and(wired);
            match (is_wired, part) {
                (true, Some(_)) => {
                    return Err(format!(
                        "{}'s {input}.{p} is wired: unplug it to give it a value",
                        node.name
                    ));
                }
                (true, None) => {}
                (false, _) => {
                    let text = given[k].to_string();
                    self.source.set_value(&combine, &end, "float", &text)?;
                }
            }
        }
        Ok(())
    }
}

/// Whether a port takes its value from another node.
pub(super) fn wired(p: &Port) -> bool {
    [&p.nodename, &p.nodegraph, &p.output, &p.interfacename]
        .iter()
        .any(|a| a.is_some())
}

/// `value` for an input of type `ty`, or why it doesn't fit. Text that fits
/// is kept as given, so putting a value back gives the same graph.
fn tidy_value(ty: &str, value: &str) -> Result<String> {
    let given = value.trim();
    let whole = crate::node_view::check_value(ty, given)?;
    if ty == "integer" && given.parse::<i64>().is_err() {
        return Err(format!("'{given}' isn't a whole number"));
    }
    let count = |s: &str| s.split(',').count();
    Ok(if count(given) == count(&whole) {
        given.to_string()
    } else {
        // One number for a colour or vector is all its parts.
        whole
    })
}

impl MaterialXGraph {
    /// This graph after `edit`, and the undo step's name.
    pub fn edited_by(&self, edit: &GraphEdit) -> Result<(Self, String)> {
        let mut e = Editing {
            doc: self.document()?,
            source: Source::parse(&self.text)?,
        };
        let label = e.apply(edit)?;
        Ok((self.with_source(&e.source)?, label))
    }
}

impl Editing {
    /// Makes `edit`; the undo step's name.
    fn apply(&mut self, edit: &GraphEdit) -> Result<String> {
        let e = self;
        Ok(match edit {
            GraphEdit::SetValue { node, input, value } => {
                e.set_value(node, input, value.as_deref())?
            }
            GraphEdit::Connect {
                from,
                output,
                to,
                input,
            } => e.connect(from, output, to, input)?,
            GraphEdit::Disconnect(ends) => e.disconnect(ends)?,
            GraphEdit::Add {
                nodegraph,
                category,
                ty,
                name,
                at,
            } => e.add(nodegraph.as_deref(), category, ty, name.as_deref(), *at)?,
            GraphEdit::Delete(nodes) => e.delete(nodes)?,
            GraphEdit::Move(places) => e.place(places)?,
            GraphEdit::Arrange(places) => e.arrange(places)?,
            GraphEdit::Group { nodes, name } => e.make_group(nodes, name.as_deref())?,
            GraphEdit::Ungroup(group) => e.ungroup(group)?,
            GraphEdit::RenameGroup { group, name } => e.rename_group(group, name)?,
            GraphEdit::AddPort { group, port } => e.add_port(group, port)?,
            GraphEdit::SetPort {
                group,
                port,
                name,
                index,
            } => e.set_port(group, port, name.as_deref(), *index)?,
            GraphEdit::RemovePort { group, port } => e.remove_port(group, port)?,
            GraphEdit::Steps { label, edits } => {
                for edit in edits {
                    e.apply(edit)?;
                    e.refresh()?;
                }
                label.clone()
            }
        })
    }
}

impl ShaderTree {
    /// Why graph `graph` can't be edited, `None` when it can.
    pub fn graph_edit_block(&self, graph: u64) -> Option<String> {
        match self.node_graphs.get(graph) {
            Some(g) => mtlx_graph::edit_block(g, &mtlx_graph::used_by(self, graph)),
            None => Some(format!("There's no graph {graph} in this scene any more")),
        }
    }

    /// Runs `edit` on graph `graph`; the undo step's name.
    pub fn edit_graph(&mut self, graph: u64, edit: &GraphEdit) -> Result<String> {
        if let Some(reason) = self.graph_edit_block(graph) {
            return Err(reason);
        }
        let stored = self
            .node_graphs
            .graphs
            .iter_mut()
            .find(|g| g.id == graph)
            .expect("checked above");
        let old = stored.materialx.as_ref().expect("checked above");
        let (new, label) = old.edited_by(edit)?;
        stored.materialx = Some(new);
        Ok(label)
    }
}

#[cfg(test)]
#[path = "graph_layer_edit_tests.rs"]
mod tests;
