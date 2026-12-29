//! What a wire may do in a Node Material's graph, asked without changing it:
//! the Schematic asks for every port near a wire being dragged (NG-180,
//! NG-185), so the graph is read once and asked many times. The answers are
//! the edit's own (`Editing::check_wire`).
use super::graph_layer_edit::Editing;
use super::graph_layer_wires::plain;
use super::material_parts::{end_type, split};
use super::node_view::Kind;
use crate::Result;
use crate::materialx::source::{NodeAt, Source};
use crate::node_graph::MaterialXGraph;

/// One end of a wire: a node and its port, or a part of it (`out.g`).
pub type End = (NodeAt, String);

/// A graph read for questions about its wires.
pub struct WireCheck(Editing);

impl WireCheck {
    pub fn new(graph: &MaterialXGraph) -> Result<Self> {
        Ok(Self(Editing {
            doc: graph.document()?,
            source: Source::parse(&graph.text)?,
        }))
    }

    /// Why output `from` can't be wired to input `to`; `None` when it can.
    pub fn refusal(&self, from: &End, to: &End) -> Option<String> {
        self.0.check_wire(&from.0, &from.1, &to.0, &to.1).err()
    }

    /// The MaterialX type output `from` gives.
    pub fn output_type(&self, from: &End) -> Result<String> {
        let (port, part) = split(&from.1);
        let whole = self.0.output_type(&from.0, port)?;
        Ok(end_type(&whole, part, &from.1)?.to_string())
    }

    /// The MaterialX type input `to` takes.
    pub fn input_type(&self, to: &End) -> Result<String> {
        let (port, part) = split(&to.1);
        let whole = self.0.input(&to.0, port)?.0.ty;
        Ok(end_type(&whole, part, &to.1)?.to_string())
    }

    /// The name a new `kind` node gets in `nodegraph`.
    pub fn new_name(&self, nodegraph: Option<&str>, kind: &Kind) -> String {
        self.0.free_name(nodegraph, &plain(kind.label))
    }
}

#[cfg(test)]
#[path = "graph_layer_check_tests.rs"]
mod tests;
