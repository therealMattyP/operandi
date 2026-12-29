//! Groups in a Node Material's MaterialX graph (J8): a group is a MaterialX
//! `nodegraph` with named inputs and outputs (NG-311). The part of
//! [`super::graph_layer_edit`] that makes, changes and removes them.
//!
//! Grouping and ungrouping never change the picture (NG-57). Every wire
//! over the group's edge goes through one of its ports, made for it here
//! and taken away again by ungrouping (NG-59).
//!
//! MaterialX has no groups inside groups, and a material has to find its
//! surface beside it, so those are refused.
use super::graph_layer_edit::{Editing, wired};
use super::graph_layer_wires::{
    HELD_TYPE, Reader, WIRE, check_name, combined, extracts, is_material, place_text, zero,
};
use super::material_graph::OUTPUT_KEY;
use super::material_parts::{end_type, numbers, split};
use super::mtlx_graph::INPUT_KEY;
use crate::Result;
use crate::materialx::doc::{Element as Read, HELD_VALUE};
use crate::materialx::source::{Element, NodeAt};
use std::collections::{BTreeMap, BTreeSet};

/// A new group's name when none is given.
const GROUP_NAME: &str = "Group";
/// Fewer selected nodes than this make no group (NG-215).
const MIN_NODES: usize = 2;
/// A group moved by less than this, in MaterialX units, hasn't moved: the
/// middle of its nodes is rounded when it is written.
const STILL: f64 = 1e-3;

/// A new port on a group's edge.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewPort {
    /// An output; an input otherwise.
    pub output: bool,
    /// Without a name it is named after what it is wired to.
    pub name: Option<String>,
    /// Its MaterialX type; taken from what it is wired to when left out.
    pub ty: Option<String>,
    /// What feeds it: a node outside for an input, a member for an output.
    pub source: Option<(NodeAt, String)>,
    /// What it feeds: members for an input, nodes outside for an output.
    pub feeds: Vec<(NodeAt, String)>,
}

/// What a wire over the edge of a new group reads or feeds: the attribute
/// that names the node (`nodename`, `nodegraph`), its name and its output.
type End = (String, String, Option<String>);
/// A member and which of its outputs.
type MemberEnd = (String, Option<String>);

/// An input or output at a group's edge.
fn is_port(e: &Element) -> bool {
    matches!(e.category(), "input" | "output")
}

fn place_of(e: &Element) -> Option<[f64; 2]> {
    let read = |k: &str| e.attr(k)?.trim().parse::<f64>().ok();
    Some([read("xpos")?, read("ypos")?])
}

/// The middle of the nodes that have a place.
fn middle<'a>(nodes: impl Iterator<Item = &'a Element>) -> Option<[f64; 2]> {
    let places: Vec<[f64; 2]> = nodes.filter_map(place_of).collect();
    let n = places.len() as f64;
    (!places.is_empty()).then(|| [0, 1].map(|axis| places.iter().map(|p| p[axis]).sum::<f64>() / n))
}

/// Puts `port`, which read input `from` of its group, on what fed that
/// input: the wire, with `held` to go back to, or the group's own value.
fn bind(port: &mut Element, from: &Element, held: Option<String>, space: Option<&str>) {
    let wire = WIRE
        .iter()
        .find(|a| **a != "output" && from.attr(a).is_some());
    let Some(wire) = wire else {
        port.rename_attr("interfacename", "value");
        port.set_attr("value", &from.attr("value").unwrap_or_default());
        port.remove_attr(HELD_VALUE);
        port.remove_attr(HELD_TYPE);
        for a in ["unit", "unittype"] {
            if let Some(v) = from.attr(a) {
                port.set_attr(a, &v);
            }
        }
        if let Some(space) = space {
            port.set_attr("colorspace", space);
        }
        return;
    };
    port.rename_attr("interfacename", wire);
    port.set_attr(wire, &from.attr(wire).unwrap_or_default());
    if let Some(output) = from.attr("output") {
        port.set_attr("output", &output);
    }
    if port.attr(HELD_VALUE).is_none()
        && let Some(held) = held
    {
        port.set_attr(HELD_VALUE, &held);
    }
}

impl Editing {
    /// The names on the level of the group's nodes or, without a group, of
    /// the graph.
    fn names(&self, group: Option<&str>) -> BTreeSet<String> {
        let holder = self.source.holder(group);
        let all = holder.into_iter().flat_map(Element::children);
        all.map(Element::name).collect()
    }

    fn group_of(&self, group: &NodeAt) -> Result<&Read> {
        let missing = || format!("There's no group {} on this level", group.name);
        self.group(Some(&group.name))
            .filter(|_| group.nodegraph.is_none())
            .ok_or_else(missing)
    }

    /// Checks what may go into a new group, and gives it with the hidden
    /// nodes that stand for its part wires.
    fn members(&self, nodes: &[NodeAt]) -> Result<BTreeSet<String>> {
        let mut out = BTreeSet::new();
        for n in nodes {
            if n.nodegraph.is_some() {
                return Err("MaterialX has no groups inside groups".into());
            }
            let e = self.el(n)?;
            if e.category() == "nodegraph" {
                return Err(format!(
                    "MaterialX has no groups inside groups: ungroup {} first",
                    n.name
                ));
            }
            if is_material(e) || e.attr("type").is_some_and(|t| t.ends_with("shader")) {
                return Err(format!(
                    "{} stays outside groups, where every renderer looks for it",
                    n.name
                ));
            }
            out.insert(n.name.clone());
        }
        if out.len() < MIN_NODES {
            return Err("Select two or more nodes to group".into());
        }
        // An `extract` goes with the node it takes a part of, a `combine`
        // with the one it feeds.
        let top = NodeAt::top("");
        loop {
            let more = self.hidden(&top).into_iter().find(|name| {
                let at = NodeAt::top(name);
                let Some(e) = self.source.node(&at).filter(|_| !out.contains(name)) else {
                    return false;
                };
                let source = e.port("input", "in").and_then(|p| p.attr("nodename"));
                (extracts(e) && source.is_some_and(|s| out.contains(&s)))
                    || (combined(e).is_some()
                        && self.readers(&at).iter().all(|r| out.contains(&r.node.name)))
            });
            match more {
                Some(name) => out.insert(name),
                None => break,
            };
        }
        self.nothing_between(&out)?;
        Ok(out)
    }

    /// A node outside that reads one member and feeds another would leave
    /// the group reading itself.
    fn nothing_between(&self, members: &BTreeSet<String>) -> Result<()> {
        let holder = self.source.holder(None).into_iter();
        let outside = holder
            .flat_map(Element::children)
            .map(Element::name)
            .filter(|n| !members.contains(n));
        for name in outside {
            let at = NodeAt::top(&name);
            if self.source.node(&at).is_none() {
                continue;
            }
            let reads = members.iter().any(|m| self.depends(&at, &NodeAt::top(m)));
            if reads && members.iter().any(|m| self.depends(&NodeAt::top(m), &at)) {
                return Err(format!(
                    "{name} sits between those nodes: add it to the group too"
                ));
            }
        }
        Ok(())
    }

    /// The value input `input` of `at` goes back to with no wire.
    fn own_value(&self, at: &NodeAt, input: &str) -> Result<Option<String>> {
        let (port, own) = self.input(at, input)?;
        let own = own.and_then(|p| p.value.or(p.held));
        let value = own.or(port.value).or_else(|| zero(&port.ty));
        let retyped = self.end(at, input).and_then(|p| p.attr("type"));
        Ok(match (value, retyped) {
            // A number drives a colour: one number to go back to.
            (Some(v), Some(ty)) if ty == "float" && v.contains(',') => {
                Some(numbers(&v, 1)[0].to_string())
            }
            (v, _) => v,
        })
    }

    /// Puts two or more nodes into a new group where they were.
    pub(super) fn make_group(&mut self, nodes: &[NodeAt], name: Option<&str>) -> Result<String> {
        let members = self.members(nodes)?;
        let name = self.new_group_name(name)?;
        let (inputs, outputs) = self.edge(&members, &name)?;
        let holder = self.source.holder_mut(None).ok_or("This graph is empty")?;
        // It stands where the first of its nodes stood.
        let mut before = None;
        for e in holder.children() {
            if members.contains(&e.name()) {
                break;
            }
            before = Some(e.name());
        }
        let inside = holder.take(|e| members.contains(&e.name()));
        let mut group = Element::new("nodegraph", &[("name", &name)]);
        if let Some(at) = middle(inside.iter()) {
            group.set_attr("xpos", &place_text(at[0])?);
            group.set_attr("ypos", &place_text(at[1])?);
        }
        let indent = self.source.indent(None);
        for mut e in inputs.into_iter().chain(inside).chain(outputs) {
            if !is_port(&e) {
                e.shift(true);
            }
            group.insert_after(e, |_| true, &indent);
        }
        let holder = self.source.holder_mut(None).ok_or("This graph is empty")?;
        holder.insert_after(group, |e| Some(e.name()) == before, "");
        Ok("Group".into())
    }

    fn new_group_name(&self, name: Option<&str>) -> Result<String> {
        let Some(name) = name else {
            return Ok(self.free_name(None, GROUP_NAME));
        };
        check_name(name)?;
        if self.free_name(None, name) != name {
            return Err(format!("This level already has something called {name}"));
        }
        Ok(name.to_string())
    }

    /// Reroutes every wire over the edge of the coming group of `members`
    /// through a port, and gives the ports: one input for each output
    /// outside that is read, one output for each member's that is read
    /// outside (NG-59).
    fn edge(
        &mut self,
        members: &BTreeSet<String>,
        group: &str,
    ) -> Result<(Vec<Element>, Vec<Element>)> {
        let mut taken = members.clone();
        let mut fresh = |base: &str| {
            let name = std::iter::once(base.to_string())
                .chain((2..).map(|i| format!("{base}{i}")))
                .find(|n| !taken.contains(n))
                .expect("one of endless names is free");
            taken.insert(name.clone());
            name
        };
        let mut inputs: Vec<(End, Element)> = Vec::new();
        for (at, port, end) in self.wires_from_outside(members) {
            let known = inputs.iter().find(|(e, _)| *e == end);
            let name = match known {
                Some((_, p)) => p.name(),
                None => {
                    let name = fresh(&self.port_name(&at, &port));
                    let ty = self.end(&at, &port).and_then(|p| p.attr("type"));
                    let ty = ty.unwrap_or_default();
                    let mut new = Element::new("input", &[("name", &name), ("type", &ty)]);
                    new.set_attr(&end.0, &end.1);
                    if let Some(output) = &end.2 {
                        new.set_attr("output", output);
                    }
                    if let Some(v) = self.own_value(&at, &port)? {
                        new.set_attr(HELD_VALUE, &v);
                    }
                    inputs.push((end, new));
                    name
                }
            };
            if let Some(p) = self.end_mut(&at, &port) {
                let wire = if p.attr("nodegraph").is_some() {
                    "nodegraph"
                } else {
                    "nodename"
                };
                p.rename_attr(wire, "interfacename");
                p.set_attr("interfacename", &name);
                p.remove_attr("output");
            }
        }
        let outputs = self.outputs_of(members, group, &mut fresh)?;
        Ok((inputs.into_iter().map(|(_, e)| e).collect(), outputs))
    }

    /// The inputs of `members` wired to something outside, in the order of
    /// the file, and what each reads.
    fn wires_from_outside(&self, members: &BTreeSet<String>) -> Vec<(NodeAt, String, End)> {
        let mut out = Vec::new();
        for name in self.file_order(members) {
            let at = NodeAt::top(&name);
            let node = self.source.node(&at).into_iter();
            for p in node.flat_map(Element::children) {
                let wire = ["nodename", "nodegraph"]
                    .iter()
                    .find_map(|a| Some((a.to_string(), p.attr(a)?)));
                if let Some((attr, from)) = wire.filter(|(_, from)| !members.contains(from)) {
                    out.push((at.clone(), p.name(), (attr, from, p.attr("output"))));
                }
            }
        }
        out
    }

    fn file_order(&self, members: &BTreeSet<String>) -> Vec<String> {
        let holder = self.source.holder(None).into_iter();
        let all = holder.flat_map(Element::children).map(Element::name);
        all.filter(|n| members.contains(n)).collect()
    }

    /// What a port feeding input `input` of `at` is called: the input's
    /// name, or `bg_r` for one part of `bg`.
    fn port_name(&self, at: &NodeAt, input: &str) -> String {
        let list = self.source.node(at).and_then(combined);
        let part = input.strip_prefix("in").and_then(|k| k.parse().ok());
        let part = part.and_then(|k: usize| list?.get(k.checked_sub(1)?));
        match (part, self.readers(at).as_slice()) {
            (Some(part), [Reader { port, .. }]) => format!("{port}_{part}"),
            _ => input.to_string(),
        }
    }

    /// The outputs group `group` of `members` needs, with their readers
    /// outside reading them already.
    fn outputs_of(
        &mut self,
        members: &BTreeSet<String>,
        group: &str,
        fresh: &mut impl FnMut(&str) -> String,
    ) -> Result<Vec<Element>> {
        // Each member's output read outside, with who reads it.
        let mut read: Vec<(MemberEnd, Vec<Reader>)> = Vec::new();
        for name in self.file_order(members) {
            for r in self.readers(&NodeAt::top(&name)) {
                if members.contains(&r.node.name) {
                    continue;
                }
                let output = self.end(&r.node, &r.port).and_then(|p| p.attr("output"));
                let end = (name.clone(), output);
                match read.iter_mut().find(|(e, _)| *e == end) {
                    Some((_, readers)) => readers.push(r),
                    None => read.push((end, vec![r])),
                }
            }
        }
        let several = read.len() > 1;
        let mut out = Vec::new();
        for ((node, output), readers) in read {
            let from = output.as_deref().unwrap_or("out");
            let base = if several {
                format!("{node}_{from}")
            } else {
                from.to_string()
            };
            let name = fresh(&base);
            let ty = self.output_type(&NodeAt::top(&node), from)?;
            let mut new = Element::new("output", &[("name", &name), ("type", &ty)]);
            new.set_attr("nodename", &node);
            if let Some(output) = &output {
                new.set_attr("output", output);
            }
            out.push(new);
            for r in readers {
                if let Some(p) = self.end_mut(&r.node, &r.port) {
                    p.rename_attr("nodename", "nodegraph");
                    p.set_attr("nodegraph", group);
                    p.set_attr("output", &name);
                }
            }
        }
        Ok(out)
    }

    /// Puts a group's nodes back beside it and takes the group away.
    pub(super) fn ungroup(&mut self, group: &NodeAt) -> Result<String> {
        self.group_of(group)?;
        let at = Some(group.name.as_str());
        let prefixed = self.source.holder(at).is_some_and(|g| {
            let mut all = std::iter::once(g).chain(g.children().filter(|e| is_port(e)));
            all.any(|e| e.attr("fileprefix").is_some())
        });
        if prefixed {
            // A picture path keeps the prefix it was read with in here.
            self.source.fold_prefixes();
            self.refresh()?;
        }
        let names = self.names_outside(&group.name);
        self.unwire_outputs(group, &names)?;
        self.unwire_inputs(group, &names)?;
        let holder = self.source.holder(at).ok_or("That group is gone")?;
        let shift = place_of(holder)
            .zip(middle(holder.children().filter(|e| !is_port(e))))
            .map(|(to, from)| [to[0] - from[0], to[1] - from[1]])
            .filter(|by| by.iter().any(|d| d.abs() > STILL));
        let space = holder.attr("colorspace");
        let holder = self.source.holder_mut(at).ok_or("That group is gone")?;
        for e in holder.children_mut().filter(|e| !is_port(e)) {
            if let Some(new) = names.get(&e.name()) {
                e.set_attr("name", new);
            }
            if let Some(space) = space.as_ref().filter(|_| e.attr("colorspace").is_none()) {
                e.set_attr("colorspace", space);
            }
            if let (Some(by), Some(at)) = (shift, place_of(e)) {
                e.set_attr("xpos", &place_text(at[0] + by[0])?);
                e.set_attr("ypos", &place_text(at[1] + by[1])?);
            }
        }
        let top = self.source.holder_mut(None).ok_or("This graph is empty")?;
        top.open_up(
            |e| e.category() == "nodegraph" && e.name() == group.name,
            |e| !is_port(e),
        );
        Ok("Ungroup".into())
    }

    /// New names for the nodes of group `group` whose own are taken beside
    /// it.
    fn names_outside(&self, group: &str) -> BTreeMap<String, String> {
        let mut top = self.names(None);
        top.remove(group);
        let inside = self.names(Some(group));
        let mut out = BTreeMap::new();
        for name in &inside {
            if !top.contains(name) {
                continue;
            }
            let free = (2..)
                .map(|i| format!("{name}{i}"))
                .find(|n| !top.contains(n) && !inside.contains(n))
                .expect("one of endless names is free");
            top.insert(free.clone());
            out.insert(name.clone(), free);
        }
        out
    }

    /// Wires what read the group's outputs to the nodes behind them.
    fn unwire_outputs(&mut self, group: &NodeAt, names: &BTreeMap<String, String>) -> Result<()> {
        for r in self.readers(group) {
            let output = self.end(&r.node, &r.port).and_then(|p| p.attr("output"));
            let holder = self.source.holder(Some(&group.name));
            let from = holder.and_then(|g| match &output {
                Some(o) => g.port("output", o),
                None => g.children().find(|e| e.category() == "output"),
            });
            let Some(from) = from.filter(|e| WIRE.iter().any(|a| e.attr(a).is_some())) else {
                self.clear_wire(&r.node, &r.port)?;
                continue;
            };
            let from = from.clone();
            let through = from.attr("interfacename");
            let input = through.and_then(|i| holder?.port("input", &i).cloned());
            let Some(p) = self.end_mut(&r.node, &r.port) else {
                continue;
            };
            p.rename_attr("nodegraph", "nodename");
            match from.attr("output") {
                Some(o) => p.set_attr("output", &o),
                None => drop(p.remove_attr("output")),
            }
            if let Some(name) = from.attr("nodename") {
                p.set_attr("nodename", names.get(&name).unwrap_or(&name));
            } else if let Some(input) = input {
                p.rename_attr("nodename", "interfacename");
                bind(p, &input, input.attr(HELD_VALUE), None);
            }
        }
        Ok(())
    }

    /// Gives what read the group's inputs the wire or value behind them.
    fn unwire_inputs(&mut self, group: &NodeAt, names: &BTreeMap<String, String>) -> Result<()> {
        let read = self.group_of(group)?.clone();
        // What each input that reads the group goes back to by itself.
        let mut own = BTreeMap::new();
        for node in &read.children {
            let at = NodeAt::inside(&group.name, &node.name);
            for p in node.inputs.iter().filter(|p| p.interfacename.is_some()) {
                let value = self.own_value(&at, &p.name)?;
                own.insert((node.name.clone(), p.name.clone()), value);
            }
        }
        let holder = self.source.holder_mut(Some(&group.name));
        let holder = holder.ok_or("That group is gone")?;
        let inputs: Vec<Element> = holder
            .children()
            .filter(|e| e.category() == "input")
            .cloned()
            .collect();
        let spaced = holder.attr("colorspace").is_some();
        for node in holder.children_mut().filter(|e| !is_port(e)) {
            let spaced = spaced || node.attr("colorspace").is_some();
            let node_name = node.name();
            for p in node.children_mut().filter(|p| p.category() == "input") {
                if let Some(new) = p.attr("nodename").and_then(|n| names.get(&n)) {
                    p.set_attr("nodename", new);
                }
                let Some(name) = p.attr("interfacename") else {
                    continue;
                };
                let Some(from) = inputs.iter().find(|i| i.name() == name) else {
                    continue;
                };
                // The colour space is only written where the input would
                // otherwise be read in another.
                let coloured = matches!(
                    p.attr("type").as_deref(),
                    Some("color3" | "color4" | "filename")
                );
                let said = spaced || from.attr("colorspace").is_some();
                let space = read
                    .input(&name)
                    .and_then(|i| i.colorspace.as_deref())
                    .filter(|_| coloured && said);
                // Its own value needn't be written down.
                let own = own.remove(&(node_name.clone(), p.name())).flatten();
                let held = from.attr(HELD_VALUE).filter(|v| own.as_ref() != Some(v));
                bind(p, from, held, space);
            }
        }
        Ok(())
    }

    pub(super) fn rename_group(&mut self, group: &NodeAt, name: &str) -> Result<String> {
        self.group_of(group)?;
        if group.name != name {
            let name = self.new_group_name(Some(name))?;
            for r in self.readers(group) {
                if let Some(p) = self.end_mut(&r.node, &r.port) {
                    p.set_attr("nodegraph", &name);
                }
            }
            let holder = self.source.holder_mut(Some(&group.name));
            holder.ok_or("That group is gone")?.set_attr("name", &name);
        }
        Ok("Rename Group".into())
    }

    /// Adds a port to a group's edge, and the wires given with it.
    pub(super) fn add_port(&mut self, group: &NodeAt, new: &NewPort) -> Result<String> {
        self.group_of(group)?;
        let name = Some(group.name.as_str());
        let mut ty = new.ty.clone();
        let mut base = None;
        if let Some((node, output)) = &new.source {
            let (whole, part) = split(output);
            let gives = self.output_type(node, whole)?;
            ty = ty.or(Some(end_type(&gives, part, output)?));
            base = Some(whole);
        }
        if let Some((node, input)) = new.feeds.first() {
            let (whole, part) = split(input);
            let takes = self.input(node, whole)?.0.ty;
            ty = ty.or(Some(end_type(&takes, part, input)?));
            if !new.output {
                base = Some(whole);
            }
        }
        let ty = ty.ok_or("Give the port's type, or what it is wired to")?;
        // A shader has no value, and stays outside groups.
        if zero(&ty).is_none() {
            return Err(format!("A group can't have a {ty} port"));
        }
        let port = match &new.name {
            Some(n) => self.port_free(group, n)?,
            None => self.free_name(name, base.unwrap_or(if new.output { "out" } else { "in" })),
        };
        let kind = if new.output { "output" } else { "input" };
        let mut e = Element::new(kind, &[("name", &port), ("type", &ty)]);
        if !new.output {
            // It starts with the value of the first thing it feeds, so the
            // picture stays.
            let first = new
                .feeds
                .first()
                .filter(|(_, input)| split(input).1.is_none());
            let value = match first {
                Some((node, input)) => self.own_value(node, input)?,
                None => zero(&ty),
            };
            e.set_attr("value", &value.unwrap_or_default());
        }
        self.insert_port(group, e, None)?;
        self.refresh()?;
        // The port's two sides: where its wire comes in, and what it gives.
        let (takes, gives) = if new.output {
            (NodeAt::inside(&group.name, OUTPUT_KEY), group.clone())
        } else {
            (group.clone(), NodeAt::inside(&group.name, INPUT_KEY))
        };
        if let Some((node, output)) = &new.source {
            self.connect(node, output, &takes, &port)?;
            self.refresh()?;
        }
        for (node, input) in &new.feeds {
            self.connect(&gives, &port, node, input)?;
            self.refresh()?;
        }
        Ok("Add Group Port".into())
    }

    /// `name` for a port of `group`, or why it can't be.
    fn port_free(&self, group: &NodeAt, name: &str) -> Result<String> {
        check_name(name)?;
        if self.free_name(Some(&group.name), name) != name {
            return Err(format!(
                "{} already has something called {name} inside",
                group.name
            ));
        }
        Ok(name.to_string())
    }

    /// Puts `port` among the group's ports of its kind, at `index` or last.
    fn insert_port(&mut self, group: &NodeAt, port: Element, index: Option<usize>) -> Result<()> {
        let indent = self.source.indent(None);
        let holder = self.source.holder_mut(Some(&group.name));
        let holder = holder.ok_or("That group is gone")?;
        let is_output = port.category() == "output";
        let kind = port.category().to_string();
        let same: Vec<String> = holder
            .children()
            .filter(|e| e.category() == kind)
            .map(Element::name)
            .collect();
        let before = index.unwrap_or(same.len()).min(same.len()).checked_sub(1);
        match before.map(|k| same[k].clone()) {
            Some(before) => holder.insert_after(port, |e| e.name() == before, &indent),
            // First of its kind: inputs at the top, outputs after the nodes.
            None if is_output => holder.insert_after(port, |e| e.category() != "output", &indent),
            None => holder.insert_after(port, |_| false, &indent),
        }
        Ok(())
    }

    /// Which side port `port` of `group` is on.
    fn port_kind(&self, group: &NodeAt, port: &str) -> Result<&'static str> {
        let g = self.group_of(group)?;
        if g.input(port).is_some() {
            return Ok("input");
        }
        let is_output = g.outputs.iter().any(|p| p.name == port);
        is_output
            .then_some("output")
            .ok_or_else(|| format!("{} has no port {port}", group.name))
    }

    /// Renames a group's port or moves it among those on its side.
    pub(super) fn set_port(
        &mut self,
        group: &NodeAt,
        port: &str,
        name: Option<&str>,
        index: Option<usize>,
    ) -> Result<String> {
        let kind = self.port_kind(group, port)?;
        let at = Some(group.name.as_str());
        let new = match name.filter(|n| *n != port) {
            Some(n) => self.port_free(group, n)?,
            None => port.to_string(),
        };
        if new != port {
            self.rename_port(group, kind, port, &new);
        }
        if index.is_some() {
            let holder = self.source.holder_mut(at).ok_or("That group is gone")?;
            let taken = holder.take(|e| e.category() == kind && e.name() == new);
            for p in taken {
                self.insert_port(group, p, index)?;
            }
        }
        Ok("Set Group Port".into())
    }

    fn rename_port(&mut self, group: &NodeAt, kind: &str, port: &str, new: &str) {
        if kind == "output" {
            for r in self.readers(group) {
                if let Some(p) = self.end_mut(&r.node, &r.port)
                    && p.attr("output").as_deref() == Some(port)
                {
                    p.set_attr("output", new);
                }
            }
        }
        let Some(holder) = self.source.holder_mut(Some(&group.name)) else {
            return;
        };
        if let Some(p) = holder.port_mut(kind, port) {
            p.set_attr("name", new);
        }
        if kind == "input" {
            let nodes = holder.children_mut();
            for p in nodes.flat_map(Element::children_mut) {
                if p.attr("interfacename").as_deref() == Some(port) {
                    p.set_attr("interfacename", new);
                }
            }
        }
    }

    /// Takes a port off a group with its wires. What an input without a
    /// wire fed keeps that input's value.
    pub(super) fn remove_port(&mut self, group: &NodeAt, port: &str) -> Result<String> {
        let kind = self.port_kind(group, port)?;
        let read = self.group_of(group)?.clone();
        if kind == "output" {
            let first = read.outputs.first().is_some_and(|p| p.name == port);
            for r in self.readers(group) {
                let output = self.end(&r.node, &r.port).and_then(|p| p.attr("output"));
                if output.as_deref() == Some(port) || (output.is_none() && first) {
                    self.clear_wire(&r.node, &r.port)?;
                }
            }
        } else {
            let from = read.input(port);
            let value = from.filter(|p| !wired(p)).and_then(|p| p.value.clone());
            for node in &read.children {
                let at = NodeAt::inside(&group.name, &node.name);
                let reads =
                    |p: &&crate::materialx::doc::Port| p.interfacename.as_deref() == Some(port);
                for p in node.inputs.iter().filter(reads) {
                    self.clear_wire(&at, &p.name)?;
                    if let Some(v) = &value {
                        self.source.set_value(&at, &p.name, &p.ty, v)?;
                    }
                }
            }
        }
        let holder = self.source.holder_mut(Some(&group.name));
        let holder = holder.ok_or("That group is gone")?;
        holder.remove(|e| e.category() == kind && e.name() == port);
        Ok("Remove Group Port".into())
    }
}

#[cfg(test)]
#[path = "graph_layer_groups_tests.rs"]
mod tests;
