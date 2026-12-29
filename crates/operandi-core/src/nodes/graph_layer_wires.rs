//! Wires, new nodes and deleted nodes in a Node Material's MaterialX graph
//! (J4): the part of [`super::graph_layer_edit`] that changes the graph's
//! shape, and the rules for what may connect.
//!
//! MaterialX wants the two ends of a wire to have the same type, and an
//! input to have a value or a wire, never both. So a wired input's own
//! value waits in [`HELD_VALUE`], and is there again once the wire goes.
//!
//! MaterialX has no wire to one part of a port. `Noise.out.g` is an
//! `extract` node behind the scenes and `Mix.fg.r` a `combine` node; the
//! Schematic shows neither. They are made here when a part is wired and go
//! with the last wire that needs them.
use super::graph_layer_edit::{Editing, Side, shown, side, wired};
use super::material_graph::OUTPUT_KEY;
use super::material_parts::{self, combine_name, end_type, extract_name, numbers, parts, split};
use super::mtlx_graph::PLACED_WIDTH;
use crate::Result;
use crate::materialx::declared::{self, Declared, MULTI_OUTPUT};
use crate::materialx::doc::{HELD_VALUE, Port, parse};
use crate::materialx::source::{Element, NodeAt};
use std::collections::BTreeSet;

/// Where a wired input keeps its own type when the wire needed another, as
/// [`HELD_VALUE`] keeps its value.
pub(super) const HELD_TYPE: &str = "operandi_type";
/// How MaterialX ends the name of a definition that works on a colour or
/// vector with a single number (`ND_multiply_color3FA`).
const BY_NUMBER: &str = "FA";
/// The attributes that wire an input to something.
pub(super) const WIRE: [&str; 4] = ["nodename", "nodegraph", "output", "interfacename"];
/// How the step of a new node starts; the rest is the node's name.
pub(super) const ADD_LABEL: &str = "Add Node ";
/// The most nodes one graph may have.
const MAX_NODES: usize = crate::node_graph::MAX_GRAPH_NODES;

/// Whether an element of a graph is its material: the end of the graph,
/// always there.
pub(super) fn is_material(e: &Element) -> bool {
    e.category() == "surfacematerial"
}

/// The parts of the value a `combine` node builds, when it is one that can
/// stand for part wires: one number per part.
pub(super) fn combined(e: &Element) -> Option<&'static [&'static str]> {
    let list = parts(&e.attr("type")?)?;
    let numbers = e
        .children()
        .filter(|c| c.category() == "input")
        .all(|c| c.attr("type").as_deref() == Some("float"));
    (e.category() == format!("combine{}", list.len()) && numbers).then_some(list)
}

/// Whether an `extract` node can stand for a part wire: it is wired, and
/// takes a part its source has.
pub(super) fn extracts(e: &Element) -> bool {
    let Some(from) = e.port("input", "in") else {
        return false;
    };
    let Some(list) = from.attr("type").and_then(|t| parts(&t)) else {
        return false;
    };
    let part = match e.port("input", "index") {
        None => Some(0),
        Some(i) => i.attr("value").and_then(|v| v.trim().parse::<usize>().ok()),
    };
    e.category() == "extract"
        && ["nodename", "interfacename"]
            .iter()
            .any(|a| from.attr(a).is_some())
        && part.is_some_and(|k| k < list.len())
}

/// The input of a `combine` node that builds part `k`.
fn part_input(k: usize) -> String {
    format!("in{}", k + 1)
}

/// A wire that may be made ([`Editing::check_wire`]).
pub(super) struct Checked {
    /// The type it carries.
    gives: String,
    /// The input takes that type in place of its own.
    retyped: bool,
    /// The input as declared, and as the node has it now.
    port: Port,
    own: Option<Port>,
}

/// What reads a node: an input of another, or one of Group Output's.
pub(super) struct Reader {
    pub(super) node: NodeAt,
    pub(super) port: String,
}

/// The node called `name` on `at`'s level.
fn beside(at: &NodeAt, name: &str) -> NodeAt {
    NodeAt {
        nodegraph: at.nodegraph.clone(),
        name: name.to_string(),
    }
}

impl Editing {
    /// Input `input` of `at` as the graph writes it: a node's, or an output
    /// of the group around it.
    pub(super) fn end(&self, at: &NodeAt, input: &str) -> Option<&Element> {
        match side(at) {
            None => self.source.node(at)?.port("input", input),
            Some(Side::Output) => {
                let holder = self.source.holder(at.nodegraph.as_deref())?;
                holder.port("output", input)
            }
            Some(Side::Input) => None,
        }
    }

    pub(super) fn end_mut(&mut self, at: &NodeAt, input: &str) -> Option<&mut Element> {
        match side(at) {
            None => self.source.node_mut(at)?.port_mut("input", input),
            Some(Side::Output) => {
                let holder = self.source.holder_mut(at.nodegraph.as_deref())?;
                holder.port_mut("output", input)
            }
            Some(Side::Input) => None,
        }
    }

    /// The nodes and ports standing where `at` does.
    fn siblings(&self, at: &NodeAt) -> impl Iterator<Item = &Element> {
        self.source
            .holder(at.nodegraph.as_deref())
            .into_iter()
            .flat_map(Element::children)
    }

    pub(super) fn el(&self, at: &NodeAt) -> Result<&Element> {
        self.element(at)?;
        self.source
            .node(at)
            .ok_or_else(|| format!("There's no node free:{} on this level", at.name))
    }

    fn el_mut(&mut self, at: &NodeAt) -> Result<&mut Element> {
        self.source
            .node_mut(at)
            .ok_or_else(|| format!("There's no node free:{} on this level", at.name))
    }

    /// Reads the text again after a change, for what the nodes declare.
    pub(super) fn refresh(&mut self) -> Result<()> {
        self.doc = parse(&self.source.text())?.into();
        Ok(())
    }

    /// Everything wired to `at`'s outputs.
    pub(super) fn readers(&self, at: &NodeAt) -> Vec<Reader> {
        let reads = |p: &Element| {
            ["nodename", "nodegraph"]
                .iter()
                .any(|a| p.attr(a).as_deref() == Some(&at.name))
        };
        let mut out = Vec::new();
        for e in self.siblings(at) {
            if e.category() == "output" {
                if reads(e) {
                    out.push(Reader {
                        node: beside(at, OUTPUT_KEY),
                        port: e.name(),
                    });
                }
                continue;
            }
            for p in e.children().filter(|p| p.category() == "input") {
                if reads(p) {
                    out.push(Reader {
                        node: beside(at, &e.name()),
                        port: p.name(),
                    });
                }
            }
        }
        out
    }

    /// Whether `node`, or anything it reads, is `on`.
    pub(super) fn depends(&self, node: &NodeAt, on: &NodeAt) -> bool {
        let mut seen = BTreeSet::new();
        let mut todo = vec![node.name.clone()];
        while let Some(name) = todo.pop() {
            if name == on.name {
                return true;
            }
            if !seen.insert(name.clone()) {
                continue;
            }
            let Some(e) = self.siblings(on).find(|e| e.name() == name) else {
                continue;
            };
            for p in e.children().filter(|p| p.category() == "input") {
                todo.extend(["nodename", "nodegraph"].iter().filter_map(|a| p.attr(a)));
            }
        }
        false
    }

    /// The `combine` node that builds input `input` of `at` from part
    /// wires, if it has any.
    pub(super) fn combine_for(&self, at: &NodeAt, input: &str) -> Option<NodeAt> {
        let combine = beside(at, &self.end(at, input)?.attr("nodename")?);
        let e = self.source.node(&combine)?;
        combined(e)?;
        (self.readers(&combine).len() == 1).then_some(combine)
    }

    /// Input `input` of `at`, or the input of the hidden node behind it
    /// when it names a part that is wired apart from the others. `None`
    /// when no part of the port is.
    pub(super) fn part_end(
        &self,
        at: &NodeAt,
        port: &Port,
        part: &str,
    ) -> Option<(NodeAt, String)> {
        let k = parts(&port.ty)?.iter().position(|p| *p == part)?;
        Some((self.combine_for(at, &port.name)?, part_input(k)))
    }

    /// The names of the hidden nodes that something reads now.
    pub(super) fn hidden(&self, at: &NodeAt) -> BTreeSet<String> {
        self.siblings(at)
            .filter(|e| {
                let readers = || self.readers(&beside(at, &e.name())).len();
                (extracts(e) && readers() > 0) || (combined(e).is_some() && readers() == 1)
            })
            .map(Element::name)
            .collect()
    }

    /// Takes out those of `hidden` that nothing reads any more: with their
    /// wire gone nobody would see them.
    fn sweep(&mut self, at: &NodeAt, mut hidden: BTreeSet<String>) {
        loop {
            let gone = hidden.iter().find(|name| {
                let node = beside(at, name);
                self.source.node(&node).is_some() && self.readers(&node).is_empty()
            });
            let Some(gone) = gone.cloned() else { return };
            hidden.remove(&gone);
            if let Some(h) = self.source.holder_mut(at.nodegraph.as_deref()) {
                h.remove(|e| e.name() == gone);
            }
        }
    }

    /// A name nothing on `at`'s level has: `base`, or `base2`, `base3`...
    pub(super) fn free_name(&self, nodegraph: Option<&str>, base: &str) -> String {
        let taken: BTreeSet<String> = self
            .source
            .holder(nodegraph)
            .into_iter()
            .flat_map(Element::children)
            .map(Element::name)
            .collect();
        std::iter::once(base.to_string())
            .chain((2..).map(|i| format!("{base}{i}")))
            .find(|n| !taken.contains(n))
            .expect("one of endless names is free")
    }

    /// Puts a new node after the others of `nodegraph`, before its outputs
    /// or the material.
    fn put(&mut self, nodegraph: Option<&str>, new: Element) -> Result<()> {
        if self.siblings_count(nodegraph) >= MAX_NODES {
            return Err("This graph has too many nodes".into());
        }
        let indent = match nodegraph {
            None => String::new(),
            Some(_) => self.source.indent(None),
        };
        let holder = self
            .source
            .holder_mut(nodegraph)
            .ok_or("There's no such group in this graph any more")?;
        holder.insert_after(
            new,
            |e| !is_material(e) && e.category() != "output",
            &indent,
        );
        Ok(())
    }

    fn siblings_count(&self, nodegraph: Option<&str>) -> usize {
        self.source
            .holder(nodegraph)
            .map_or(0, |h| h.children().count())
    }

    /// The type output `output` of `at` gives, whole.
    pub(super) fn output_type(&self, at: &NodeAt, output: &str) -> Result<String> {
        if side(at) == Some(Side::Input) {
            let group = self.group(at.nodegraph.as_deref());
            return group
                .and_then(|g| g.input(output))
                .map(|p| p.ty.clone())
                .ok_or_else(|| format!("This group has no input {output}"));
        }
        if side(at) == Some(Side::Output) || is_material(self.el(at)?) {
            return Err(format!(
                "{} is where the graph ends: nothing comes out of it",
                shown(at)
            ));
        }
        let el = self.element(at)?;
        let found = match declared::of(&self.doc, el) {
            Some(d) => d.output(output).map(|p| p.ty.clone()),
            // A node this build doesn't know still says its one type.
            None => (output == "out" && !el.ty.is_empty() && el.ty != MULTI_OUTPUT)
                .then(|| el.ty.clone()),
        };
        found.ok_or_else(|| format!("{} has no output {output}", at.name))
    }

    /// Connects `from`'s `output` to `to`'s `input`; either may name a part
    /// (`out.g`). A wire already there is replaced.
    /// Whether `from`'s `output` may go into `to`'s `input`, and what the
    /// wire is made of; or why not.
    pub(super) fn check_wire(
        &self,
        from: &NodeAt,
        output: &str,
        to: &NodeAt,
        input: &str,
    ) -> Result<Checked> {
        let (out, out_part) = split(output);
        let (inp, in_part) = split(input);
        let gives = end_type(
            &self.output_type(from, out)?,
            out_part,
            &format!("{}'s {out}", shown(from)),
        )?;
        let (port, own) = self.input(to, inp)?;
        let takes = end_type(&port.ty, in_part, &format!("{}'s {inp}", shown(to)))?;
        if from.nodegraph != to.nodegraph {
            return Err("Wires stay on one level: those nodes aren't on the same one".into());
        }
        if (side(from), side(to)) == (Some(Side::Input), Some(Side::Output)) {
            return Err("Put a node between Group Input and Group Output".into());
        }
        if self.depends(from, to) {
            return Err("That wire would make a loop".into());
        }
        let mut retyped = false;
        if gives != takes {
            retyped = in_part.is_none() && self.has_variant(to, inp, &gives)?;
            if !retyped {
                return Err(format!("A {gives} output can't drive a {takes} input"));
            }
        }
        if let Some(part) = in_part
            && own.as_ref().is_some_and(wired)
            && self.part_end(to, &port, part).is_none()
        {
            return Err(material_parts::under_whole(
                &format!("{}.{input}", shown(to)),
                inp,
            ));
        }
        Ok(Checked {
            gives: gives.to_string(),
            retyped,
            port,
            own,
        })
    }

    pub(super) fn connect(
        &mut self,
        from: &NodeAt,
        output: &str,
        to: &NodeAt,
        input: &str,
    ) -> Result<String> {
        let Checked {
            gives,
            retyped,
            port,
            own,
        } = self.check_wire(from, output, to, input)?;
        let (out, out_part) = split(output);
        let (inp, in_part) = split(input);
        let hidden = self.hidden(to);
        // The end of the wire: the input itself, or its part's.
        let (end, end_port) = match in_part {
            Some(part) => match self.part_end(to, &port, part) {
                Some(end) => end,
                None => {
                    self.split_input(to, &port, own.as_ref())?;
                    self.part_end(to, &port, part)
                        .ok_or("That part can't be wired")?
                }
            },
            None => {
                self.join_parts(to, inp)?;
                (to.clone(), inp.to_string())
            }
        };
        let source = match out_part {
            Some(part) => (self.extract(from, out, part)?, "out".to_string()),
            None => (from.clone(), out.to_string()),
        };
        self.set_wire(&source.0, &source.1, &end, &end_port, &gives, retyped)?;
        self.sweep(to, hidden);
        Ok(format!("Connect {} > {}.{input}", shown(from), shown(to)))
    }

    /// Whether `at`'s kind of node also comes with input `input` of type
    /// `ty`, its other inputs and its output as they are: a colour times a
    /// number as well as a colour times a colour.
    fn has_variant(&self, at: &NodeAt, input: &str, ty: &str) -> Result<bool> {
        if side(at).is_some() {
            return Ok(false);
        }
        let mut el = self.element(at)?.clone();
        // MaterialX has a few more (a colour for Mix's amount), but Operandi
        // can't render those.
        let by_number = |d: Declared| d.def.ends_with(BY_NUMBER);
        if ty != "float" && !declared::of(&self.doc, &el).is_some_and(by_number) {
            return Ok(false);
        }
        el.attrs.remove("nodedef");
        match el.inputs.iter_mut().find(|p| p.name == input) {
            Some(p) => p.ty = ty.to_string(),
            None => el.inputs.push(Port {
                name: input.to_string(),
                ty: ty.to_string(),
                ..Port::default()
            }),
        }
        let Some(d) = declared::of(&self.doc, &el) else {
            return Ok(false);
        };
        Ok(el
            .inputs
            .iter()
            .all(|p| d.input(&p.name).is_some_and(|i| i.ty == p.ty)))
    }

    /// Writes the wire on input `input` of `to`, whose own value waits
    /// under it.
    fn set_wire(
        &mut self,
        from: &NodeAt,
        output: &str,
        to: &NodeAt,
        input: &str,
        ty: &str,
        retyped: bool,
    ) -> Result<()> {
        let group_input = side(from) == Some(Side::Input);
        let (mut is_group, mut several) = (false, false);
        if !group_input {
            let source = self.el(from)?;
            is_group = source.category() == "nodegraph";
            several = source.attr("type").as_deref() == Some(MULTI_OUTPUT);
        }
        let indent = self.source.indent(to.nodegraph.as_deref());
        if side(to).is_none() {
            let node = self.el_mut(to)?;
            if retyped {
                node.remove_attr("nodedef");
            }
            if node.port("input", input).is_none() {
                let new = Element::new("input", &[("name", input), ("type", ty)]);
                node.insert(new, &["input"], &indent);
            }
        }
        let p = self
            .end_mut(to, input)
            .ok_or_else(|| format!("{} has no input {input}", shown(to)))?;
        for a in WIRE {
            p.remove_attr(a);
        }
        p.rename_attr("value", HELD_VALUE);
        if let Some(old) = p.attr("type").filter(|t| t != ty) {
            if p.attr(HELD_TYPE).is_none() {
                p.set_attr(HELD_TYPE, &old);
            }
            p.set_attr("type", ty);
        }
        if group_input {
            p.set_attr("interfacename", output);
            return Ok(());
        }
        p.set_attr(if is_group { "nodegraph" } else { "nodename" }, &from.name);
        if is_group || several {
            p.set_attr("output", output);
        }
        Ok(())
    }

    /// Takes the wire off input `input` of `at`; its own value applies
    /// again, or the default.
    pub(super) fn clear_wire(&mut self, at: &NodeAt, input: &str) -> Result<()> {
        let default = match self.input(at, input) {
            Ok((port, _)) => port.value,
            Err(_) => None,
        };
        let group_default = self.group_default(at, input);
        let p = self
            .end_mut(at, input)
            .ok_or_else(|| format!("{} has no input {input}", shown(at)))?;
        for a in WIRE {
            p.remove_attr(a);
        }
        if let Some(ty) = p.attr(HELD_TYPE) {
            p.set_attr("type", &ty);
            p.remove_attr(HELD_TYPE);
        }
        // An output has no value of its own to go back to.
        if p.rename_attr(HELD_VALUE, "value") {
            return Ok(());
        }
        if let Some(value) = group_default {
            p.set_attr("value", &value);
        } else if side(at).is_none() {
            self.source.reset_value(at, input, default.as_deref())?;
        }
        Ok(())
    }

    /// What input `input` of group `at` goes back to when it never had a
    /// value: the default of the first node inside that reads it. `None`
    /// when `at` isn't a group.
    fn group_default(&self, at: &NodeAt, input: &str) -> Option<String> {
        let group = at.nodegraph.is_none().then(|| self.group(Some(&at.name)));
        let group = group.flatten()?;
        let of_reader = group.children.iter().find_map(|e| {
            let reads = |p: &&Port| p.interfacename.as_deref() == Some(input);
            let name = &e.inputs.iter().find(reads)?.name;
            declared::of(&self.doc, e)?.input(name)?.value.clone()
        });
        of_reader.or_else(|| zero(&group.input(input)?.ty))
    }

    /// Gives input `port` of `at` a `combine` node, its parts' own values
    /// in it, so each part can be wired.
    fn split_input(&mut self, at: &NodeAt, port: &Port, own: Option<&Port>) -> Result<()> {
        let list = parts(&port.ty).ok_or_else(|| format!("{} doesn't split", port.name))?;
        let value = own
            .and_then(|p| p.value.clone())
            .or_else(|| port.value.clone())
            .unwrap_or_default();
        let nodegraph = at.nodegraph.as_deref();
        let name = self.free_name(nodegraph, &combine_name(&plain(shown(at)), &port.name));
        let tag = format!("combine{}", list.len());
        let mut combine = Element::new(&tag, &[("name", &name), ("type", &port.ty)]);
        let indent = self.source.indent(nodegraph);
        for (k, v) in numbers(&value, list.len()).iter().enumerate() {
            let (name, v) = (part_input(k), v.to_string());
            let input = Element::new(
                "input",
                &[("name", &name), ("type", "float"), ("value", &v)],
            );
            combine.insert(input, &["input"], &indent);
        }
        self.put(nodegraph, combine)?;
        self.refresh()?;
        let combine = beside(at, &name);
        self.set_wire(&combine, "out", at, &port.name, &port.ty, false)
    }

    /// Puts input `input` of `at` together again when it is wired part by
    /// part: the wires go, and the parts' own values are its value.
    fn join_parts(&mut self, at: &NodeAt, input: &str) -> Result<()> {
        let Some(combine) = self.combine_for(at, input) else {
            return Ok(());
        };
        let wired: Vec<String> = self
            .el(&combine)?
            .children()
            .filter(|p| WIRE.iter().any(|a| p.attr(a).is_some()))
            .map(Element::name)
            .collect();
        for p in wired {
            self.clear_wire(&combine, &p)?;
        }
        self.collapse(at, input)
    }

    /// Takes the `combine` node away from input `input` of `at` once none
    /// of its parts is wired.
    fn collapse(&mut self, at: &NodeAt, input: &str) -> Result<()> {
        let Some(combine) = self.combine_for(at, input) else {
            return Ok(());
        };
        let e = self.el(&combine)?;
        let Some(list) = combined(e) else {
            return Ok(());
        };
        let inputs: Vec<&Element> = e.children().collect();
        if inputs
            .iter()
            .any(|p| WIRE.iter().any(|a| p.attr(a).is_some()))
        {
            return Ok(());
        }
        let own: Vec<f64> = (0..list.len())
            .map(|k| {
                e.port("input", &part_input(k))
                    .and_then(|p| p.attr("value")?.trim().parse().ok())
                    .unwrap_or(0.)
            })
            .collect();
        let ty = e.attr("type").unwrap_or_default();
        self.clear_wire(at, input)?;
        let holder = self.source.holder_mut(at.nodegraph.as_deref());
        if let Some(h) = holder {
            h.remove(|e| e.name() == combine.name);
        }
        self.refresh()?;
        if side(at).is_some() {
            return Ok(());
        }
        let (port, now) = self.input(at, input)?;
        let value = now.and_then(|p| p.value).or(port.value).unwrap_or_default();
        if numbers(&value, list.len()) != own {
            let text: Vec<String> = own.iter().map(f64::to_string).collect();
            self.source.set_value(at, input, &ty, &text.join(", "))?;
        }
        Ok(())
    }

    /// The `extract` node that takes part `part` of `from`'s output, made
    /// if there is none.
    fn extract(&mut self, from: &NodeAt, output: &str, part: &str) -> Result<NodeAt> {
        let ty = self.output_type(from, output)?;
        let k = parts(&ty)
            .and_then(|l| l.iter().position(|p| *p == part))
            .ok_or_else(|| format!("{output} has no part {part}"))?;
        let source = match side(from) {
            Some(_) => ("interfacename", output),
            None => ("nodename", from.name.as_str()),
        };
        let found = self.siblings(from).find(|e| {
            let Some(p) = e.port("input", "in") else {
                return false;
            };
            let index = e
                .port("input", "index")
                .and_then(|i| i.attr("value")?.trim().parse().ok());
            extracts(e)
                && p.attr(source.0).as_deref() == Some(source.1)
                && p.attr("output").is_none_or(|o| o == output)
                && index.unwrap_or(0) == k
        });
        if let Some(e) = found {
            return Ok(beside(from, &e.name()));
        }
        let nodegraph = from.nodegraph.as_deref();
        let name = self.free_name(nodegraph, &extract_name(&plain(shown(from)), output, part));
        let mut new = Element::new("extract", &[("name", &name), ("type", "float")]);
        let indent = self.source.indent(nodegraph);
        let (index, ty) = (k.to_string(), ty.as_str());
        new.insert(
            Element::new("input", &[("name", "in"), ("type", ty)]),
            &["input"],
            &indent,
        );
        new.insert(
            Element::new(
                "input",
                &[("name", "index"), ("type", "integer"), ("value", &index)],
            ),
            &["input"],
            &indent,
        );
        self.put(nodegraph, new)?;
        let new = beside(from, &name);
        self.set_wire(from, output, &new, "in", ty, false)?;
        self.refresh()?;
        Ok(new)
    }

    /// Takes the wires off several inputs; each may name a part.
    pub(super) fn disconnect(&mut self, ends: &[(NodeAt, String)]) -> Result<String> {
        let mut seen: Vec<&(NodeAt, String)> = Vec::new();
        for end in ends {
            if seen.contains(&end) {
                continue;
            }
            seen.push(end);
            self.disconnect_one(&end.0, &end.1)?;
            self.refresh()?;
        }
        match seen.as_slice() {
            [] => Err("Give the inputs to disconnect".into()),
            [(node, input)] => Ok(format!("Disconnect {}.{input}", shown(node))),
            several => Ok(format!("Cut {} Wires", several.len())),
        }
    }

    fn disconnect_one(&mut self, at: &NodeAt, input: &str) -> Result<()> {
        let no_wire = || format!("{}'s {input} has no wire", shown(at));
        let (whole, part) = split(input);
        let (port, own) = self.input(at, whole)?;
        end_type(&port.ty, part, &format!("{}'s {whole}", shown(at)))?;
        let hidden = self.hidden(at);
        if let Some(part) = part {
            let (combine, end) = self.part_end(at, &port, part).ok_or_else(no_wire)?;
            if !self.is_wired(&combine, &end) {
                return Err(no_wire());
            }
            self.clear_wire(&combine, &end)?;
            self.collapse(at, whole)?;
        } else if self.combine_for(at, whole).is_some() {
            self.join_parts(at, whole)?;
        } else if own.as_ref().is_some_and(wired) {
            self.clear_wire(at, whole)?;
        } else {
            return Err(no_wire());
        }
        self.sweep(at, hidden);
        Ok(())
    }

    fn is_wired(&self, at: &NodeAt, input: &str) -> bool {
        self.end(at, input)
            .is_some_and(|p| WIRE.iter().any(|a| p.attr(a).is_some()))
    }

    /// Deletes nodes with their wires.
    pub(super) fn delete(&mut self, nodes: &[NodeAt]) -> Result<String> {
        for n in nodes {
            if is_material(self.el(n)?) {
                return Err(format!("{} is where the graph ends, so it stays", n.name));
            }
        }
        for n in nodes {
            // Named twice, or gone with another.
            if self.source.node(n).is_none() {
                continue;
            }
            let hidden = self.hidden(n);
            self.delete_one(n)?;
            self.sweep(n, hidden);
            self.refresh()?;
        }
        match nodes {
            [] => Err("Give the nodes to delete".into()),
            [one] => Ok(format!("Delete Node {}", one.name)),
            _ => Ok("Delete Nodes".into()),
        }
    }

    fn delete_one(&mut self, at: &NodeAt) -> Result<()> {
        for reader in self.readers(at) {
            let node = reader.node;
            // A hidden node goes with the wire it stands for.
            if self.source.node(&node).is_some_and(extracts) {
                self.delete_one(&node)?;
                continue;
            }
            self.clear_wire(&node, &reader.port)?;
            let combines = self
                .source
                .node(&node)
                .is_some_and(|e| combined(e).is_some());
            if combines && let [Reader { node: to, port }] = self.readers(&node).as_slice() {
                self.collapse(to, port)?;
            }
        }
        if let Some(h) = self.source.holder_mut(at.nodegraph.as_deref()) {
            h.remove(|e| e.category() != "output" && e.name() == at.name);
        }
        Ok(())
    }

    /// Adds a node of a listed kind at a place in MaterialX units, named
    /// `name` or after its kind.
    pub(super) fn add(
        &mut self,
        nodegraph: Option<&str>,
        category: &str,
        ty: &str,
        name: Option<&str>,
        at: [f64; 2],
    ) -> Result<String> {
        let kind = listed(category, ty)?;
        let name = match name {
            None => self.free_name(nodegraph, &plain(kind.label)),
            Some(n) => {
                check_name(n)?;
                if self.free_name(nodegraph, n) != n {
                    return Err(format!("This level already has something called {n}"));
                }
                n.to_string()
            }
        };
        let (x, y) = (place_text(at[0])?, place_text(at[1])?);
        let mut attrs = vec![("name", name.as_str()), ("type", ty)];
        // The definition is only written when the node alone would be read
        // as another one.
        let alone = crate::materialx::doc::Element {
            category: category.into(),
            ty: ty.into(),
            ..Default::default()
        };
        if declared::of(&self.doc, &alone).is_none_or(|d| d.def != kind.nodedef) {
            attrs.push(("nodedef", kind.nodedef));
        }
        attrs.extend([("xpos", x.as_str()), ("ypos", y.as_str())]);
        let mut new = Element::new(category, &attrs);
        let indent = self.source.indent(nodegraph);
        for p in super::graph_add_list::starting_inputs(kind) {
            let value = p.value.as_deref().unwrap_or_default();
            let mut attrs = vec![("name", p.name.as_str()), ("type", &p.ty), ("value", value)];
            attrs.extend(p.colorspace.as_deref().map(|c| ("colorspace", c)));
            new.insert(Element::new("input", &attrs), &["input"], &indent);
        }
        self.put(nodegraph, new)?;
        Ok(format!("{ADD_LABEL}{name}"))
    }

    /// Moves nodes to places in MaterialX units.
    pub(super) fn place(&mut self, places: &[(NodeAt, [f64; 2])]) -> Result<String> {
        for (node, at) in places {
            let (x, y) = (place_text(at[0])?, place_text(at[1])?);
            self.el(node)?;
            let e = self.el_mut(node)?;
            for (axis, text) in [("xpos", x), ("ypos", y)] {
                let same = e
                    .attr(axis)
                    .and_then(|old| old.trim().parse::<f64>().ok())
                    .is_some_and(|old| text.parse() == Ok(old));
                if !same {
                    e.set_attr(axis, &text);
                }
            }
        }
        match places {
            [] => Err("Give the nodes to move".into()),
            [_] => Ok("Move Node".into()),
            _ => Ok("Move Nodes".into()),
        }
    }

    /// [`GraphEdit::Arrange`].
    pub(super) fn arrange(&mut self, nodes: &[(NodeAt, [f64; 2], f64)]) -> Result<String> {
        let places: Vec<_> = nodes.iter().map(|(n, at, _)| (n.clone(), *at)).collect();
        self.place(&places)?;
        for (node, _, width) in nodes {
            let width = place_text(*width)?;
            self.el_mut(node)?.set_attr(PLACED_WIDTH, &width);
        }
        Ok("Move Nodes".into())
    }
}

/// The kind of node `category` with output `ty` on the list of nodes people
/// can add. All of them are standard MaterialX.
pub(super) fn listed(category: &str, ty: &str) -> Result<&'static super::node_view::Kind> {
    super::graph_add_list::graph_kind(category, ty)
        .ok_or_else(|| format!("{category} ({ty}) isn't on the list of nodes to add"))
}

/// Nothing, as a value of type `ty`; `None` for a shader, which has none.
pub(super) fn zero(ty: &str) -> Option<String> {
    if let Some(list) = parts(ty) {
        return Some(vec!["0"; list.len()].join(", "));
    }
    match ty {
        "float" | "integer" => Some("0".into()),
        "boolean" => Some("false".into()),
        "string" | "filename" => Some(String::new()),
        _ => None,
    }
}

/// `label` as part of a MaterialX name.
pub(super) fn plain(label: &str) -> String {
    label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect()
}

/// MaterialX names are letters, digits and underscores.
pub(super) fn check_name(name: &str) -> Result<()> {
    let good = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && !name.is_empty();
    good.then_some(()).ok_or_else(|| {
        format!(
            "\"{name}\" can't be a node's name: use letters, digits and _, and start with a letter"
        )
    })
}

/// A position as MaterialX writes it.
pub(super) fn place_text(v: f64) -> Result<String> {
    /// Four decimals of a unit about a node wide: finer than a pixel.
    const STEPS: f64 = 10_000.;
    if !v.is_finite() {
        return Err("A place must be two finite numbers".into());
    }
    // Adding zero turns -0 into 0.
    Ok(((v * STEPS).round() / STEPS + 0.).to_string())
}
