//! Wires on a Node Material's graph (S3, #2726; NG-311e): drawing one from
//! a port, picking one up, cutting and deleting. What fits is core's own
//! answer (`WireCheck`), so a port never looks free and then refuses. Every
//! gesture is one undo step.
use crate::Operandi;
use crate::node_canvas::events::WireDrop;
use crate::node_canvas::model::{PortRef, Side};
use crate::nodes::material_level::{Checks, ReplaceWire, port_name, unlisted};
use operandi_core::materialx::source::NodeAt;
use operandi_core::nodes::graph_layer_check::{End, WireCheck};
use operandi_core::nodes::graph_layer_edit::GraphEdit;
use operandi_core::nodes::graph_model::{self, Direction, Node, NodeRole};
use operandi_core::nodes::mtlx_graph::{self, Address, GraphLevel};
use operandi_core::schematic_layout::ADD;
use operandi_core::shader_tree::ShaderTree;

/// The level's wires, to ask what may be wired to what.
pub(super) struct Wires<'a> {
    pub(super) tree: &'a ShaderTree,
    pub(super) at: Address,
    pub(super) level: &'a GraphLevel,
    pub(super) checks: &'a Checks,
}

/// `a` and `b` as an output and an input; `None` when they are on one side.
fn ends<'a>(a: &'a PortRef, b: &'a PortRef) -> Option<(&'a PortRef, &'a PortRef)> {
    match (a.side, b.side) {
        (Side::Output, Side::Input) => Some((a, b)),
        (Side::Input, Side::Output) => Some((b, a)),
        _ => None,
    }
}

/// The node of `level` with key `key`.
pub(super) fn node<'a>(level: &'a GraphLevel, key: &str) -> Option<&'a Node> {
    let mut nodes = level.graph.nodes.iter();
    nodes.find(|n| n.key.to_string() == key)
}

impl Wires<'_> {
    pub(super) fn check(&self) -> Option<&WireCheck> {
        let read = || {
            let graph = self.tree.node_graphs.get(self.at.graph)?;
            WireCheck::new(graph.materialx.as_ref()?).ok()
        };
        self.checks.graph.get_or_init(read).as_ref()
    }

    /// `port` as the graph's edits name it.
    pub(super) fn end(&self, port: &PortRef) -> Result<End, String> {
        let (nodegraph, name) = mtlx_graph::locate(self.tree, &self.at, &port.node.0)?;
        Ok((NodeAt { nodegraph, name }, port.port.clone()))
    }

    /// Why a wire can't join `a` and `b`; `None` when it can. A node's + IN
    /// takes a wire that one of the inputs it offers takes.
    pub(super) fn refusal(&self, a: &PortRef, b: &PortRef) -> Option<String> {
        if let Some(why) = &self.level.read_only {
            return Some(why.clone());
        }
        let Some((out, input)) = ends(a, b) else {
            return Some("Wire an output to an input".into());
        };
        if input.port == ADD {
            let n = node(self.level, &input.node.0)?;
            let mut inputs = unlisted(self.level, n);
            let takes = inputs.any(|name| {
                let to = PortRef::new(input.node.0.clone(), name, Side::Input);
                self.refusal(out, &to).is_none()
            });
            let why = || format!("None of {}'s other inputs takes this wire", n.label);
            return (!takes).then(why);
        }
        let key = (out.clone(), input.clone());
        let known = || self.checks.known.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(why) = known().get(&key) {
            return why.clone();
        }
        let why = match (self.check(), self.end(out), self.end(input)) {
            (Some(check), Ok(from), Ok(to)) => check.refusal(&from, &to),
            (_, Err(why), _) | (_, _, Err(why)) => Some(why),
            (None, ..) => Some("This graph can't be read".into()),
        };
        known().insert(key, why.clone());
        why
    }

    /// The port of node `key` a wire from `from` let go on its body takes
    /// (NG-181): the first that fits with no wire yet, else the first that
    /// fits.
    fn on_body(&self, from: &PortRef, key: &str) -> Option<PortRef> {
        let n = node(self.level, key)?;
        let (side, facing) = match from.side {
            Side::Output => (Side::Input, Direction::Input),
            Side::Input => (Side::Output, Direction::Output),
        };
        let ports = n.ports.iter().filter(|p| p.direction == facing);
        let fits: Vec<PortRef> = ports
            .map(|p| PortRef::new(key, p.name.clone(), side))
            .filter(|p| self.refusal(from, p).is_none())
            .collect();
        let free = |p: &&PortRef| into(self.level, p).is_empty();
        let first = fits.iter().find(free).or(fits.first());
        first.cloned()
    }
}

/// The wires that go when one is made into `input`: its own, and for a
/// whole port those into its parts (NG-29a).
fn into<'a>(level: &'a GraphLevel, input: &PortRef) -> Vec<&'a graph_model::Wire> {
    let here = |w: &&graph_model::Wire| {
        w.to.node.to_string() == input.node.0
            && (port_name(&w.to) == input.port || w.to.port == input.port)
    };
    let wires = level.graph.wires.iter().filter(here);
    wires.filter(|_| input.side == Side::Input).collect()
}

/// "Mix.out": a wire's end as people read it.
fn named(level: &GraphLevel, node: &str, port: &str) -> String {
    let label = self::node(level, node).map_or(node, |n| n.label.as_str());
    format!("{label}.{port}")
}

/// The question asked before `new` takes the place of the wires `old`
/// into `input` (NG-182).
fn question(
    level: &GraphLevel,
    old: &[&graph_model::Wire],
    input: &PortRef,
    new: &PortRef,
) -> String {
    let whole = old.iter().find(|w| port_name(&w.to) == input.port);
    let there = match whole {
        Some(w) => {
            let from = named(level, &w.from.node.to_string(), &port_name(&w.from));
            format!("already has a wire from {from}")
        }
        None => {
            let parts: Vec<&str> = (old.iter())
                .filter_map(|w| w.to.component.as_deref())
                .collect();
            format!("already has wires on its parts ({})", parts.join(", "))
        }
    };
    format!(
        "{} {there}. Replace {} with the wire from {}?",
        named(level, &input.node.0, &input.port),
        if old.len() > 1 { "them" } else { "it" },
        named(level, &new.node.0, &new.port),
    )
}

impl Operandi {
    /// Asks `f` about the wires of the level shown.
    pub(super) fn material_wires<R>(&mut self, f: impl FnOnce(&Wires) -> R) -> Result<R, String> {
        let level = self.material_level()?;
        let checks = self.graph_window.level.checks(&level);
        let w = &self.graph_window;
        let graph = w.graph.ok_or("No graph is shown")?;
        Ok(f(&Wires {
            tree: &self.editor.scene.shader_tree,
            at: crate::nodes::material_level::address(graph, &w.inside),
            level: &level,
            checks: &checks,
        }))
    }

    /// A wire let go. `from` is the end that stayed, `lifted` the input it
    /// was picked up from.
    pub(super) fn material_wire_dropped(
        &mut self,
        from: &PortRef,
        lifted: Option<PortRef>,
        drop: WireDrop,
    ) {
        match drop {
            WireDrop::Compatible { to } if to.port == ADD => {
                self.material_pick_input(to.node.0, Some((from.clone(), lifted)));
            }
            WireDrop::Compatible { to } => self.material_connect(from, &to, lifted),
            WireDrop::Incompatible { to } => {
                let why = self.material_wires(|w| w.refusal(from, &to));
                self.status = why.unwrap_or_else(Some).unwrap_or_default();
            }
            WireDrop::Empty => self.material_wire_on_nothing(from, lifted),
            WireDrop::Unchanged | WireDrop::Cancelled(_) => {}
        }
    }

    /// Let go on no port: on a node's body it takes the first port that
    /// fits (NG-181), and on a group's column it makes one. On empty space a picked-up wire is disconnected
    /// (NG-183), and a new one opens the Add browser (NG-173).
    fn material_wire_on_nothing(&mut self, from: &PortRef, lifted: Option<PortRef>) {
        if let Some(key) = self.graph_window.level.over.clone() {
            if key == from.node.0 {
                return;
            }
            // A group's column takes a new port (NG-217).
            if let Some(input) = self.material_on_group_column(&key) {
                self.material_port_from_wire(input, from, lifted.as_ref());
                return;
            }
            match self.material_wires(|w| (w.on_body(from, &key), named_node(w.level, &key))) {
                Ok((Some(to), _)) if Some(&to) == lifted.as_ref() => {}
                Ok((Some(to), _)) => self.material_connect(from, &to, lifted),
                Ok((None, name)) => self.status = format!("Nothing on {name} takes this wire"),
                Err(why) => self.status = why,
            }
            return;
        }
        match lifted {
            Some(input) => {
                let id = format!("{}.{}", input.node.0, input.port);
                self.material_disconnect(&[id]);
            }
            None => {
                let shell = &self.graph_window.level.shell;
                let (page, screen) = (shell.pointer_page, shell.pointer);
                let to = crate::nodes::material_level::AddTo::From(from.clone(), page);
                self.material_add_open(to, screen);
            }
        }
    }

    /// Wires `a` and `b`, an output and an input in either order, moving
    /// the wire picked up from `lifted`. A wire already there is replaced
    /// only once the user says so (NG-182).
    pub(super) fn material_connect(&mut self, a: &PortRef, b: &PortRef, lifted: Option<PortRef>) {
        let Some((out, input)) = ends(a, b) else {
            return;
        };
        let read = self.material_wires(|w| -> Result<_, String> {
            let old: Vec<_> = (into(w.level, input).into_iter())
                .filter(|o| {
                    let own = |l: &PortRef| {
                        o.to.node.to_string() == l.node.0 && port_name(&o.to) == l.port
                    };
                    !lifted.as_ref().is_some_and(own)
                })
                .collect();
            let same = old.iter().any(|o| {
                port_name(&o.to) == input.port
                    && o.from.node.to_string() == out.node.0
                    && port_name(&o.from) == out.port
            });
            let ask = (!old.is_empty()).then(|| question(w.level, &old, input, out));
            let (from, to) = (w.end(out)?, w.end(input)?);
            let mut edits = Vec::new();
            if let Some(l) = &lifted {
                edits.push(GraphEdit::Disconnect(vec![w.end(l)?]));
            }
            edits.push(GraphEdit::Connect {
                from: from.0,
                output: from.1,
                to: to.0,
                input: to.1,
            });
            let name = format!(
                "{} > {}",
                named(w.level, &out.node.0, &out.port),
                named(w.level, &input.node.0, &input.port)
            );
            Ok((same, ask, edits, name))
        });
        let (same, ask, edits, name) = match read.and_then(|r| r) {
            Ok(read) => read,
            Err(why) => {
                self.status = why;
                return;
            }
        };
        if same {
            self.status = "Those ports are already wired".into();
            return;
        }
        let verb = match (&ask, &lifted) {
            (Some(_), _) => "Replace Wire",
            (None, Some(_)) => "Move Wire",
            (None, None) => "Connect",
        };
        let label = format!("{verb} {name}");
        if let Some(message) = ask {
            self.graph_window.level.replace = Some(ReplaceWire {
                message,
                label,
                edits,
            });
        } else {
            self.material_steps(&label, edits);
        }
    }

    /// The Replace Wire question while one is waiting (UIC-97).
    pub(super) fn material_replace_dialog(&mut self, ctx: &eframe::egui::Context) {
        let Some(ask) = self.graph_window.level.replace.clone() else {
            return;
        };
        match self.show_confirm(ctx, "Replace Wire", &ask.message, &[]) {
            crate::form::Outcome::Ok => {
                self.graph_window.level.replace = None;
                self.material_steps(&ask.label, ask.edits);
            }
            crate::form::Outcome::Cancel => {
                self.graph_window.level.replace = None;
                self.status = "Kept the wire that was there".into();
            }
            _ => {}
        }
    }

    /// The inputs the wires `ids` go into, as the graph's edits name them.
    fn material_wire_ends(&mut self, ids: &[String]) -> Result<Vec<End>, String> {
        self.material_wires(|w| {
            let wires = w.level.graph.wires.iter();
            let chosen = wires.filter(|x| ids.contains(&x.to.to_string()));
            let port = |x: &graph_model::Wire| {
                PortRef::new(x.to.node.to_string(), port_name(&x.to), Side::Input)
            };
            chosen.map(|x| w.end(&port(x))).collect()
        })?
    }

    /// Takes the wires `ids` off, one undo step (NG-183, NG-184).
    fn material_disconnect(&mut self, ids: &[String]) {
        match self.material_wire_ends(ids) {
            Ok(ends) if ends.is_empty() => {}
            Ok(ends) => {
                let label = if ends.len() == 1 {
                    "Disconnect Wire"
                } else {
                    "Disconnect Wires"
                };
                self.material_steps(label, vec![GraphEdit::Disconnect(ends)]);
            }
            Err(why) => self.status = why,
        }
    }

    /// A cut line crossed the wires `ids` (NG-184a).
    pub(super) fn material_cut(&mut self, ids: &[String]) {
        if !self.material_editable() {
            return;
        }
        let ends = match self.material_wire_ends(ids) {
            Ok(ends) => ends,
            Err(why) => {
                self.status = why;
                return;
            }
        };
        let count = ends.len();
        if count > 0 && self.material_steps("Cut Wires", vec![GraphEdit::Disconnect(ends)]) {
            let s = if count == 1 { "" } else { "s" };
            self.status = format!("Cut {count} wire{s}");
        }
    }

    /// Delete: the selected wires and nodes, one undo step (NG-184,
    /// NG-200). The material, and a group's two ends, stay.
    pub(super) fn material_delete(&mut self) {
        let shell = &self.graph_window.level.shell;
        let keys = shell.selected.clone();
        let wires: Vec<String> = shell.selected_wires.iter().cloned().collect();
        if (keys.is_empty() && wires.is_empty()) || !self.material_editable() {
            return;
        }
        let read = self.material_wires(|w| -> Result<_, String> {
            let mut nodes = Vec::new();
            for key in &keys {
                let locked = |n: &Node| n.role == NodeRole::Locked;
                if node(w.level, key).is_some_and(|n| !locked(n)) {
                    nodes.push(w.end(&PortRef::new(key.as_str(), "", Side::Input))?.0);
                }
            }
            Ok(nodes)
        });
        let ends = self.material_wire_ends(&wires);
        let (nodes, ends) = match (read.and_then(|r| r), ends) {
            (Ok(nodes), Ok(ends)) => (nodes, ends),
            (Err(why), _) | (_, Err(why)) => {
                self.status = why;
                return;
            }
        };
        let label = match (nodes.len(), ends.len()) {
            (0, 0) => {
                self.status = "The graph's ends stay: every graph has them".into();
                return;
            }
            (0, 1) => "Disconnect Wire",
            (0, _) => "Disconnect Wires",
            (1, _) => "Delete Node",
            _ => "Delete Nodes",
        };
        let mut edits = Vec::new();
        if !ends.is_empty() {
            edits.push(GraphEdit::Disconnect(ends));
        }
        if !nodes.is_empty() {
            edits.push(GraphEdit::Delete(nodes));
        }
        if self.material_steps(label, edits) {
            self.graph_window.level.shell.select_only(None, None);
        }
    }
}

/// What people call node `key`. The left column has none at a graph's top.
fn named_node(level: &GraphLevel, key: &str) -> String {
    node(level, key).map_or_else(|| "this column".to_owned(), |n| n.label.clone())
}

#[cfg(test)]
#[path = "material_wires_tests.rs"]
pub(super) mod tests;
