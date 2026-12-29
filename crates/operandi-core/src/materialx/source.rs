//! A stored MaterialX graph's text, changed in place.
//!
//! A graph layer's text is the only copy of its graph, and it holds more
//! than Operandi reads: comments, slider ranges, nodes that aren't wired
//! up, attributes other applications put there. [`write::material`] writes
//! what a material *reads*, so an edit written through it would lose the
//! rest. [`Source`] keeps every character instead: it holds the text cut
//! into elements and what stands between them, an edit changes the pieces
//! it names, and [`Source::text`] puts all of it together again.
//!
//! It knows XML and where MaterialX keeps its nodes and inputs, not what a
//! graph means: whether an edit makes sense is for the caller to decide,
//! and [`doc::parse`] still reads the result.
//!
//! [`write::material`]: super::write::material
//! [`doc::parse`]: super::doc::parse
use super::doc;
use super::write::esc;
use crate::Result;
use std::collections::BTreeSet;
use std::path::Path;

/// Elements nested deeper than this are refused. MaterialX needs four
/// levels (document, node graph, node, input).
const MAX_DEPTH: usize = 64;
/// What one more level is indented by, as the writer does.
const INDENT: &str = "  ";
/// The root attribute that says an exported file was a graph layer, so
/// importing it gives a graph layer again and not plain layers. It is
/// never part of a stored graph.
const GRAPH_MARK: &str = "operandi_graph";

/// Whether `text` is a file exported from a graph layer.
pub fn is_graph_layer(text: &str) -> bool {
    text.contains(GRAPH_MARK)
        && Source::parse(text).is_ok_and(|s| s.root.attr(GRAPH_MARK).as_deref() == Some("true"))
}

/// A node of a graph: its MaterialX name, and the node graph it sits in.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeAt {
    /// The node graph's name; `None` at the top of the document.
    pub nodegraph: Option<String>,
    pub name: String,
}
impl NodeAt {
    /// A node at the top of the document.
    pub fn top(name: &str) -> Self {
        Self {
            nodegraph: None,
            name: name.to_string(),
        }
    }
    /// A node inside node graph `nodegraph`.
    pub fn inside(nodegraph: &str, name: &str) -> Self {
        Self {
            nodegraph: Some(nodegraph.to_string()),
            name: name.to_string(),
        }
    }
}

/// One attribute, with the text around its value as it was written.
#[derive(Clone, Debug, PartialEq)]
struct Attr {
    /// The white space before it.
    lead: String,
    name: String,
    /// The `=` with any white space around it.
    equals: String,
    quote: char,
    /// The value as written (`&lt;` stays `&lt;`).
    raw: String,
}

/// What an element holds, in order.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    Element(Element),
    /// Text between elements: indentation, almost always.
    Text(String),
    /// A comment, processing instruction or CDATA section, whole.
    Other(String),
}

/// What stands between an element's tags.
#[derive(Clone, Debug, PartialEq)]
struct Body {
    items: Vec<Item>,
    /// The end tag, as written.
    close: String,
}

/// One element, as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    tag: String,
    attrs: Vec<Attr>,
    /// The white space before the start tag's end.
    tail: String,
    /// `None` for `<a />`.
    body: Option<Body>,
}

/// A MaterialX document's text as pieces that can be changed one by one.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    before: String,
    root: Element,
    after: String,
}

/// An attribute value as the XML reader gives it.
fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find(['&', '\n', '\t', '\r']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if !rest.starts_with('&') {
            // XML reads a line break or a tab in a value as one space.
            let n = if rest.starts_with("\r\n") { 2 } else { 1 };
            out.push(' ');
            rest = &rest[n..];
            continue;
        }
        let Some(end) = rest.find(';') else { break };
        let name = &rest[1..end];
        let code = |digits: &str, radix| u32::from_str_radix(digits, radix).ok();
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => match name.strip_prefix("#x") {
                Some(hex) => code(hex, 16),
                None => name.strip_prefix('#').and_then(|d| code(d, 10)),
            }
            .and_then(char::from_u32),
        };
        match c {
            Some(c) => out.push(c),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Whether `s` is only white space.
fn blank(s: &str) -> bool {
    s.chars().all(char::is_whitespace)
}

/// Moves the last line of `space` one step deeper, or one less.
fn shift_line(space: &mut String, deeper: bool) {
    let Some(line) = space.rfind('\n').map(|n| n + 1) else {
        return;
    };
    if deeper {
        space.insert_str(line, INDENT);
    } else if space[line..].starts_with(INDENT) {
        space.replace_range(line..line + INDENT.len(), "");
    }
}

impl Attr {
    fn new(name: &str, value: &str) -> Self {
        Self {
            lead: " ".into(),
            name: name.into(),
            equals: "=".into(),
            quote: '"',
            raw: esc(value),
        }
    }
}

impl Element {
    /// A new element with attributes in the order given.
    pub fn new(tag: &str, attrs: &[(&str, &str)]) -> Self {
        Self {
            tag: tag.into(),
            attrs: attrs.iter().map(|(k, v)| Attr::new(k, v)).collect(),
            tail: " ".into(),
            body: None,
        }
    }
    /// The tag without a namespace prefix: a node's category.
    pub fn category(&self) -> &str {
        self.tag.rsplit(':').next().unwrap_or(&self.tag)
    }
    pub fn name(&self) -> String {
        self.attr("name").unwrap_or_default()
    }
    pub fn attr(&self, name: &str) -> Option<String> {
        self.attrs
            .iter()
            .find(|a| a.name == name)
            .map(|a| unescape(&a.raw))
    }
    /// Sets an attribute where it stands, or adds it after the others. One
    /// that has this value already stays exactly as written.
    pub fn set_attr(&mut self, name: &str, value: &str) {
        match self.attrs.iter_mut().find(|a| a.name == name) {
            Some(a) if unescape(&a.raw) == value => {}
            Some(a) => a.raw = esc(value),
            None => self.attrs.push(Attr::new(name, value)),
        }
    }
    /// Takes an attribute off; whether it was there.
    pub fn remove_attr(&mut self, name: &str) -> bool {
        let before = self.attrs.len();
        self.attrs.retain(|a| a.name != name);
        self.attrs.len() != before
    }
    /// Renames an attribute where it stands; whether it was there.
    pub fn rename_attr(&mut self, name: &str, to: &str) -> bool {
        let found = self.attrs.iter_mut().find(|a| a.name == name);
        found.map(|a| a.name = to.to_string()).is_some()
    }
    fn items(&self) -> &[Item] {
        self.body.as_ref().map_or(&[], |b| &b.items)
    }
    /// The elements inside, in order.
    pub fn children(&self) -> impl Iterator<Item = &Element> {
        self.items().iter().filter_map(|i| match i {
            Item::Element(e) => Some(e),
            _ => None,
        })
    }
    pub fn children_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        let items = self.body.as_mut().map(|b| b.items.iter_mut());
        items.into_iter().flatten().filter_map(|i| match i {
            Item::Element(e) => Some(e),
            _ => None,
        })
    }
    /// Input (or output) `name`: `kind` is the tag.
    pub fn port(&self, kind: &str, name: &str) -> Option<&Element> {
        self.children()
            .find(|e| e.category() == kind && e.name() == name)
    }
    pub fn port_mut(&mut self, kind: &str, name: &str) -> Option<&mut Element> {
        self.children_mut()
            .find(|e| e.category() == kind && e.name() == name)
    }

    /// Adds `child` after the last element whose tag is one of `after`,
    /// or first when there is none, on a line of its own if its
    /// neighbours have one. `indent` is this element's own indentation.
    pub fn insert(&mut self, child: Element, after: &[&str], indent: &str) {
        self.insert_after(child, |e| after.contains(&e.category()), indent);
    }

    /// [`Self::insert`] after the last element `after` says.
    pub fn insert_after(&mut self, child: Element, after: impl Fn(&Element) -> bool, indent: &str) {
        let close = format!("</{}>", self.tag);
        if self.body.is_none() {
            self.tail.clear();
        }
        let body = self.body.get_or_insert_with(|| Body {
            items: Vec::new(),
            close,
        });
        let is_element = |i: &Item| matches!(i, Item::Element(_));
        if !body.items.iter().any(is_element)
            && body
                .items
                .iter()
                .all(|i| matches!(i, Item::Text(t) if blank(t)))
        {
            body.items = vec![
                Item::Text(format!("\n{indent}{INDENT}")),
                Item::Element(child),
                Item::Text(format!("\n{indent}")),
            ];
            return;
        }
        let last = body
            .items
            .iter()
            .rposition(|i| matches!(i, Item::Element(e) if after(e)));
        let first = body.items.iter().position(is_element);
        // The white space its neighbour is indented by.
        let space = last
            .or(first)
            .and_then(|i| match body.items.get(i.checked_sub(1)?) {
                Some(Item::Text(t)) if blank(t) => {
                    // One line break is enough, however many the file has.
                    let line = t.rfind('\n').unwrap_or(0);
                    Some(t[line..].to_string())
                }
                _ => None,
            });
        let at = last.map_or(0, |i| i + 1);
        let new = space
            .map(Item::Text)
            .into_iter()
            .chain([Item::Element(child)]);
        body.items.splice(at..at, new.collect::<Vec<_>>());
    }

    /// Takes out the elements `gone` says, each with the white space
    /// before it. Comments stay.
    pub fn remove(&mut self, gone: impl FnMut(&Element) -> bool) {
        self.take(gone);
    }

    /// [`Self::remove`], giving what it took.
    pub fn take(&mut self, mut gone: impl FnMut(&Element) -> bool) -> Vec<Element> {
        let Some(body) = &mut self.body else {
            return Vec::new();
        };
        let mut taken = Vec::new();
        let mut kept: Vec<Item> = Vec::with_capacity(body.items.len());
        for item in std::mem::take(&mut body.items) {
            match item {
                Item::Element(e) if gone(&e) => {
                    taken.push(e);
                    if matches!(kept.last(), Some(Item::Text(t)) if blank(t)) {
                        kept.pop();
                    }
                }
                item => kept.push(item),
            }
        }
        body.items = kept;
        if !taken.is_empty()
            && self
                .items()
                .iter()
                .all(|i| matches!(i, Item::Text(t) if blank(t)))
        {
            self.body = None;
            self.tail = " ".into();
        }
        taken
    }

    /// Indents what is inside one step deeper, or one less.
    pub fn shift(&mut self, deeper: bool) {
        let Some(body) = &mut self.body else { return };
        for item in &mut body.items {
            match item {
                Item::Element(e) => e.shift(deeper),
                Item::Text(t) if blank(t) => shift_line(t, deeper),
                _ => {}
            }
        }
    }

    /// Puts the insides of the child `which` in its place: those elements
    /// `keep` says, and the comments between them.
    pub fn open_up(&mut self, which: impl Fn(&Element) -> bool, keep: impl Fn(&Element) -> bool) {
        let Some(body) = &mut self.body else { return };
        let is_it = |i: &Item| matches!(i, Item::Element(e) if which(e));
        let Some(at) = body.items.iter().position(is_it) else {
            return;
        };
        let Item::Element(mut child) = body.items.remove(at) else {
            return;
        };
        child.remove(|e| !keep(e));
        child.shift(false);
        let mut inside = child.body.map(|b| b.items).unwrap_or_default();
        // What stood before the end tag goes with it.
        if matches!(inside.last(), Some(Item::Text(t)) if blank(t)) {
            inside.pop();
        }
        // The first one takes the child's own line.
        let own_line = at > 0 && matches!(&body.items[at - 1], Item::Text(t) if blank(t));
        let at = if own_line && matches!(inside.first(), Some(Item::Text(t)) if blank(t)) {
            inside.remove(0);
            at
        } else if own_line && inside.is_empty() {
            body.items.remove(at - 1);
            at - 1
        } else {
            at
        };
        body.items.splice(at..at, inside);
    }

    fn write(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.tag);
        for a in &self.attrs {
            out.push_str(&a.lead);
            out.push_str(&a.name);
            out.push_str(&a.equals);
            out.push(a.quote);
            out.push_str(&a.raw);
            out.push(a.quote);
        }
        out.push_str(&self.tail);
        let Some(body) = &self.body else {
            out.push_str("/>");
            return;
        };
        out.push('>');
        for i in &body.items {
            match i {
                Item::Element(e) => e.write(out),
                Item::Text(t) | Item::Other(t) => out.push_str(t),
            }
        }
        out.push_str(&body.close);
    }
}

/// Reads the pieces of text the XML reader has already accepted.
struct Cutter<'a> {
    text: &'a str,
    at: usize,
}
impl<'a> Cutter<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }
    fn take(&mut self, n: usize) -> &'a str {
        let s = &self.text[self.at..self.at + n];
        self.at += n;
        s
    }
    /// Up to the first character `stop` says.
    fn until(&mut self, stop: impl Fn(char) -> bool) -> &'a str {
        let n = self.rest().find(stop).unwrap_or(self.rest().len());
        self.take(n)
    }
    fn spaces(&mut self) -> &'a str {
        self.until(|c| !c.is_ascii_whitespace())
    }
    /// A comment, processing instruction or CDATA section starting here.
    fn other(&mut self) -> Option<&'a str> {
        let end = [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>")]
            .iter()
            .find(|(open, _)| self.rest().starts_with(open))
            .map(|(open, close)| {
                let inside = &self.rest()[open.len()..];
                inside.find(close).map(|n| open.len() + n + close.len())
            })?;
        end.map(|n| self.take(n))
    }
    fn element(&mut self, depth: usize) -> Result<Element> {
        const BROKEN: &str = "The MaterialX text can't be read for editing";
        if depth > MAX_DEPTH {
            return Err("The MaterialX text is nested too deeply to edit".into());
        }
        self.take(1); // '<'
        let tag = self
            .until(|c| c.is_ascii_whitespace() || c == '/' || c == '>')
            .to_string();
        let mut attrs = Vec::new();
        let tail = loop {
            let lead = self.spaces();
            if self.rest().starts_with(['/', '>']) {
                break lead.to_string();
            }
            let name = self.until(|c| c.is_ascii_whitespace() || c == '=');
            let equals = self.until(|c| c == '"' || c == '\'');
            let quote = self.rest().chars().next().ok_or(BROKEN)?;
            self.take(1);
            let raw = self.until(|c| c == quote);
            self.take(1.min(self.rest().len()));
            attrs.push(Attr {
                lead: lead.to_string(),
                name: name.to_string(),
                equals: equals.to_string(),
                quote,
                raw: raw.to_string(),
            });
        };
        let mut out = Element {
            tag,
            attrs,
            tail,
            body: None,
        };
        if self.rest().starts_with("/>") {
            self.take(2);
            return Ok(out);
        }
        self.take(1); // '>'
        let mut items = Vec::new();
        loop {
            if self.rest().is_empty() {
                return Err(BROKEN.into());
            }
            if self.rest().starts_with("</") {
                let n = self.rest().find('>').ok_or(BROKEN)?;
                let close = self.take(n + 1).to_string();
                out.body = Some(Body { items, close });
                return Ok(out);
            }
            if let Some(o) = self.other() {
                items.push(Item::Other(o.to_string()));
            } else if self.rest().starts_with('<') {
                items.push(Item::Element(self.element(depth + 1)?));
            } else {
                items.push(Item::Text(self.until(|c| c == '<').to_string()));
            }
        }
    }
}

fn no_node(at: &NodeAt) -> String {
    format!("There's no node {} in this graph", at.name)
}

/// Whether a tag stands for something other than a node.
fn not_a_node(category: &str) -> bool {
    matches!(category, "input" | "output" | "token")
}

impl Source {
    /// Cuts up a MaterialX document's text.
    pub fn parse(text: &str) -> Result<Source> {
        doc::parse(text)?;
        let mut c = Cutter { text, at: 0 };
        // Up to the root: a byte order mark, the XML line and comments.
        while !c.rest().is_empty() {
            c.until(|x| x == '<');
            if c.other().is_none() {
                break;
            }
        }
        let start = c.at;
        let root = c.element(0)?;
        let out = Source {
            before: text[..start].to_string(),
            root,
            after: c.rest().to_string(),
        };
        // Everything rests on this, so it is checked, not assumed.
        if out.text() != text {
            return Err("The MaterialX text can't be edited without changing it".into());
        }
        Ok(out)
    }

    /// The whole document's text.
    pub fn text(&self) -> String {
        let mut out = self.before.clone();
        self.root.write(&mut out);
        out.push_str(&self.after);
        out
    }

    pub fn root(&self) -> &Element {
        &self.root
    }
    pub fn root_mut(&mut self) -> &mut Element {
        &mut self.root
    }

    /// The element nodes of `nodegraph` stand in: the node graph, or the
    /// document itself.
    pub fn holder(&self, nodegraph: Option<&str>) -> Option<&Element> {
        match nodegraph {
            None => Some(&self.root),
            Some(g) => self
                .root
                .children()
                .find(|e| e.category() == "nodegraph" && e.name() == g),
        }
    }
    pub fn holder_mut(&mut self, nodegraph: Option<&str>) -> Option<&mut Element> {
        match nodegraph {
            None => Some(&mut self.root),
            Some(g) => self
                .root
                .children_mut()
                .find(|e| e.category() == "nodegraph" && e.name() == g),
        }
    }
    pub fn node(&self, at: &NodeAt) -> Option<&Element> {
        self.holder(at.nodegraph.as_deref())?
            .children()
            .find(|e| !not_a_node(e.category()) && e.name() == at.name)
    }
    pub fn node_mut(&mut self, at: &NodeAt) -> Option<&mut Element> {
        self.holder_mut(at.nodegraph.as_deref())?
            .children_mut()
            .find(|e| !not_a_node(e.category()) && e.name() == at.name)
    }

    /// How far the nodes of `nodegraph` are indented.
    pub fn indent(&self, nodegraph: Option<&str>) -> String {
        let line = |e: &Element| {
            e.items().windows(2).find_map(|w| match w {
                [Item::Text(t), Item::Element(_)] if blank(t) => {
                    t.rfind('\n').map(|n| t[n + 1..].to_string())
                }
                _ => None,
            })
        };
        let top = line(&self.root).unwrap_or_else(|| INDENT.into());
        match nodegraph {
            None => top,
            Some(_) => self
                .holder(nodegraph)
                .and_then(line)
                .unwrap_or(format!("{top}{INDENT}")),
        }
    }

    /// Gives node `at`'s input `name` (of type `ty`) the value `value`, as
    /// MaterialX writes it. Everything else the input says stays.
    pub fn set_value(&mut self, at: &NodeAt, name: &str, ty: &str, value: &str) -> Result<()> {
        if ty == "filename" {
            // A picture path would otherwise be read with a prefix from
            // further up in front of it.
            self.fold_prefixes();
        }
        let indent = self.indent(at.nodegraph.as_deref());
        let node = self.node_mut(at).ok_or_else(|| no_node(at))?;
        match node.port_mut("input", name) {
            Some(p) => p.set_attr("value", value),
            None => {
                let new = Element::new("input", &[("name", name), ("type", ty), ("value", value)]);
                node.insert(new, &["input"], &indent);
            }
        }
        Ok(())
    }

    /// Gives node `at`'s input `name` its definition's `default` again: the
    /// input goes, so the definition speaks. One that says more than its
    /// value (a slider's range) stays with the default written in it,
    /// because MaterialX wants every input to have a value or a wire.
    pub fn reset_value(&mut self, at: &NodeAt, name: &str, default: Option<&str>) -> Result<()> {
        let node = self.node_mut(at).ok_or_else(|| no_node(at))?;
        if let Some(p) = node.port_mut("input", name) {
            let only = |a: &Attr| matches!(a.name.as_str(), "name" | "type" | "value");
            match default {
                Some(v) if !(p.attrs.iter().all(only) && p.body.is_none()) => {
                    p.set_attr("value", v);
                }
                _ => node.remove(|e| e.category() == "input" && e.name() == name),
            }
        }
        Ok(())
    }

    /// Puts every inherited `fileprefix` into the picture paths it stands
    /// for, so a path reads the same wherever its node is.
    pub fn fold_prefixes(&mut self) {
        fn fold(e: &mut Element, prefix: &str) {
            let prefix = match e.attr("fileprefix") {
                Some(own) => {
                    e.remove_attr("fileprefix");
                    format!("{prefix}{own}")
                }
                None => prefix.to_string(),
            };
            if !prefix.is_empty()
                && e.attr("type").as_deref() == Some("filename")
                && let Some(v) = e.attr("value").filter(|v| !v.is_empty())
            {
                e.set_attr("value", &format!("{prefix}{v}"));
            }
            for c in e.children_mut() {
                fold(c, &prefix);
            }
        }
        fold(&mut self.root, "");
    }

    /// Points the pictures, relative to `from`, at the same files from
    /// `to`: relative when they're under it, else whole paths.
    pub fn place_pictures(&mut self, from: &Path, to: &Path) {
        fn place(e: &mut Element, from: &Path, to: &Path) {
            if e.attr("type").as_deref() == Some("filename")
                && let Some(v) = e.attr("value").filter(|v| !v.is_empty())
            {
                let whole = from.join(v);
                e.set_attr("value", &super::written_path(&whole, to));
            }
            for c in e.children_mut() {
                place(c, from, to);
            }
        }
        if from == to {
            return;
        }
        self.fold_prefixes();
        place(&mut self.root, from, to);
    }

    /// Leaves only material `name` in a file of several: the other
    /// materials go, with the nodes this one doesn't read and the looks
    /// that name them. A file of one material keeps everything it has.
    pub fn keep_material(&mut self, doc: &doc::Document, name: &str) {
        if doc.all("surfacematerial").count() <= 1 {
            return;
        }
        let read: BTreeSet<String> = super::write::reached(doc, name)
            .into_iter()
            .map(str::to_owned)
            .collect();
        self.root.remove(|e| {
            let shared = match e.category() {
                "nodedef" | "implementation" | "typedef" | "typemember" | "unitdef"
                | "unittypedef" | "geompropdef" | "targetdef" | "attributedef" => true,
                "nodegraph" => e.attr("nodedef").is_some(),
                _ => false,
            };
            !shared && !read.contains(&e.name())
        });
    }

    /// Marks an exported file as a graph layer's.
    pub fn mark_graph(&mut self) {
        self.root.set_attr(GRAPH_MARK, "true");
    }
    /// Takes the mark of [`Self::mark_graph`] off.
    pub fn take_graph_mark(&mut self) {
        self.root.remove_attr(GRAPH_MARK);
    }
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;
