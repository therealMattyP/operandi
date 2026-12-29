//! A Node Material layer in the shader tree's standard MaterialX
//! (`tree_standard`): its graph's surface as nodes and OpenPBR inputs,
//! mixed over the layers below by the layer's coverage, the way the
//! renderer mixes the two surfaces.
//!
//! A Blender graph comes through `from_cycles`, a MaterialX one through
//! `graph_surface`. Only standard nodes and one `open_pbr_surface` come
//! out, so every MaterialX renderer reads the result.
use super::doc::{Document, Element, Port, numbers};
use super::from_cycles::{self, Options};
use super::graph_surface::{self, GraphSurface};
use super::openpbr_mix::{self, Sink};
use super::{tree, write};
use crate::graph_view::{self, GraphSpace};
use crate::shader_eval::{GraphStack, NodeUse};
use crate::shader_tree::{NodeId, NodeKind, TagMask, TagType};
use crate::{Result, Scene};
use std::collections::BTreeSet;
use std::path::Path;

/// What the graph's element names start with (numbered when the document
/// already has names like it).
const PREFIX: &str = "graph";

/// Where a layer's Generated coordinates come from: the first item its
/// material is on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Generated {
    /// `GraphSpace::generated_for` that item's mesh; `None` on no item.
    pub matrix: Option<[f64; 12]>,
    /// Another item with the material has other bounds, so its own
    /// Generated coordinates differ.
    pub several: bool,
}

/// [`Generated`] for `layer`'s material.
pub fn generated(scene: &Scene, layer: NodeId) -> Generated {
    let tree = &scene.shader_tree;
    let mut at = Some(layer);
    let mut tag = crate::material::DEFAULT_MATERIAL;
    // The material tag of the nearest group that has one. The count only
    // guards against a loop in a broken file.
    for _ in 0..=tree.nodes.len() {
        let Some(node) = at.and_then(|id| tree.get(id)) else {
            break;
        };
        if let NodeKind::Group(g) = &node.kind
            && let (TagMask::Name(t), TagType::Material) = (&g.tag, g.tag_type)
        {
            tag = t;
            break;
        }
        at = node.parent;
    }
    let plain = tag == crate::material::DEFAULT_MATERIAL;
    let uses = |m: &str| m == tag || (m.is_empty() && plain);
    let mut fits = scene
        .items
        .iter()
        .filter(|i| i.mesh.faces.iter().any(|f| uses(&f.material)))
        .filter_map(|i| i.mesh.bounds())
        .map(|(lo, hi)| GraphSpace::generated_for(lo.to_array(), hi.to_array()));
    let matrix = fits.next();
    Generated {
        matrix,
        several: fits.any(|m| Some(m) != matrix),
    }
}

/// The surface of the graph `use_` lays over the layers: its nodes, their
/// names starting with `prefix`, and the OpenPBR inputs it sets.
/// `drivers` hold what feeds the graph's exposed inputs, in
/// `use_.drivers` order: a value or a wire to a node beside the graph.
pub fn graph_layer(
    scene: &Scene,
    use_: &NodeUse,
    drivers: &[Port],
    prefix: &str,
) -> Result<GraphSurface> {
    let graph = scene
        .shader_tree
        .node_graphs
        .get(use_.graph)
        .ok_or("its graph isn't in the scene")?;
    if let Some(mx) = &graph.materialx {
        let doc = mx.document()?;
        return Ok(graph_surface::surface(
            &doc,
            &mx.material,
            Path::new(&mx.folder),
            prefix,
        ));
    }
    let flat = graph.flatten(&graph_view::exposed(use_).0)?;
    let options = Options {
        prefix,
        drivers,
        generated: generated(scene, use_.layer),
    };
    Ok(from_cycles::surface(&flat, options))
}

/// The surface of the graphs in `stack`, the layers above them mixed in
/// (docs/GRAPH_STACKING.md); `layer` is one of them. The rest as
/// [`graph_layer`].
fn covered_layer(
    scene: &Scene,
    stack: &GraphStack,
    layer: NodeId,
    drivers: &[Port],
    prefix: &str,
) -> GraphSurface {
    let options = Options {
        prefix,
        drivers,
        generated: generated(scene, layer),
    };
    from_cycles::surface(&stack.flat, options)
}

/// Port `p` of the tree form's Node Material with the type its node
/// really has: the tree writes every expression as a colour, a free node
/// keeps its own.
fn typed(p: &Port, elements: &[Element]) -> Port {
    let mut p = p.clone();
    if let Some(name) = &p.nodename
        && let Some(e) = elements.iter().find(|e| &e.name == name)
        && !e.ty.is_empty()
    {
        p.ty = e.ty.clone();
    }
    p
}

/// The layer's coverage as a number port (coverages are grey).
fn coverage(p: Port, sink: &mut Sink) -> Port {
    if p.ty == "float" {
        return p;
    }
    if let Some(v) = p.value.as_deref().and_then(numbers) {
        return openpbr_mix::constant_float(v.first().copied().unwrap_or(1.));
    }
    let index = Port {
        name: "index".into(),
        ty: "integer".into(),
        value: Some("0".into()),
        ..Port::default()
    };
    let colour = Port {
        name: "in".into(),
        ..p
    };
    sink.add("coverage", "extract", "float", vec![colour, index])
}

/// A prefix no name in the document starts with.
fn unused_prefix(elements: &[Element], material: &str) -> String {
    let mut prefix = format!("{PREFIX}_");
    let mut n = 2;
    while material.starts_with(&prefix) || elements.iter().any(|e| e.name.starts_with(&prefix)) {
        prefix = format!("{PREFIX}{n}_");
        n += 1;
    }
    prefix
}

/// An OpenPBR input as `tree_standard` holds it: name, type and the
/// `nodename` or `value` attribute.
type Input = (String, String, String);

fn to_port((name, ty, attr): &Input) -> Port {
    let (key, v) = attr.split_once('=').unwrap_or(("value", attr));
    let v = Some(v.trim_matches('"').to_owned());
    let (nodename, value) = if key == "nodename" {
        (v, None)
    } else {
        (None, v)
    };
    Port {
        name: name.clone(),
        ty: ty.clone(),
        nodename,
        value,
        ..Port::default()
    }
}

fn from_port(p: &Port) -> Input {
    // write.rs has the attributes a node with several outputs needs too.
    let output = p
        .output
        .as_deref()
        .filter(|o| !o.is_empty())
        .map_or(String::new(), |o| format!(" output=\"{o}\""));
    let attr = match &p.nodename {
        Some(n) => format!("nodename=\"{n}\"{output}"),
        None => {
            let space = p
                .colorspace
                .as_deref()
                .filter(|c| !c.is_empty() && p.ty.starts_with("color"))
                .map_or(String::new(), |c| format!(" colorspace=\"{c}\""));
            format!(
                "value=\"{}\"{space}",
                p.value.as_deref().unwrap_or_default()
            )
        }
    };
    (p.name.clone(), p.ty.clone(), attr)
}

/// The document [`lay_over`] adds to.
pub(super) struct Below<'a> {
    pub scene: &'a Scene,
    /// The tree form (`tree::write`), which holds the Node Material's
    /// ports.
    pub form: &'a Document,
    /// Every element of the document, free nodes too.
    pub elements: &'a [Element],
    /// The document's material name.
    pub material: &'a str,
}

/// Lays Node Material `use_`, or the `stack` it is part of, over the
/// surface `inputs`, its nodes going into `nodes` and what it leaves out
/// into `notes`.
pub(super) fn lay_over(
    below: &Below,
    use_: &NodeUse,
    stack: Option<&GraphStack>,
    inputs: &mut Vec<Input>,
    nodes: &mut String,
    notes: &mut Vec<String>,
) {
    let Some(source) = below.form.all(tree::NODE_MATERIAL).next() else {
        return;
    };
    let port = |name: &str| source.input(name).map(|p| typed(p, below.elements));
    let count = stack.map_or(use_.drivers.len(), |s| s.drivers.len());
    let drivers: Vec<Port> = (0..count)
        .map(|i| port(&format!("driver_{i}")).unwrap_or_default())
        .collect();
    let prefix = unused_prefix(below.elements, below.material);
    let layer = match stack {
        Some(s) => Ok(covered_layer(below.scene, s, use_.layer, &drivers, &prefix)),
        None => graph_layer(below.scene, use_, &drivers, &prefix),
    };
    let layer = match layer {
        Ok(l) => l,
        Err(why) => {
            notes.push(format!("a Node Material layer ({why})"));
            return;
        }
    };
    notes.extend(layer.notes);
    let mut elements = layer.elements;
    let mut used: BTreeSet<String> = elements.iter().map(|e| e.name.clone()).collect();
    let mut sink = Sink {
        elements: &mut elements,
        fresh: &mut |base| {
            let mut name = format!("{prefix}{base}");
            let mut n = 2;
            while !used.insert(name.clone()) {
                name = format!("{prefix}{base}_{n}");
                n += 1;
            }
            name
        },
    };
    let amount = port("coverage").unwrap_or_else(|| openpbr_mix::constant_float(1.));
    let amount = coverage(amount, &mut sink);
    let amount = sink.unit("coverage_clamp", &amount);
    let bg: Vec<Port> = inputs.iter().map(to_port).collect();
    let mixed = openpbr_mix::mix(&bg, &layer.inputs, &amount, &mut sink);
    for e in &elements {
        write::element(nodes, e, "  ");
    }
    *inputs = mixed.iter().map(from_port).collect();
}

#[cfg(test)]
#[path = "tree_covered_tests.rs"]
mod covered_tests;
#[cfg(test)]
#[path = "tree_graph_layer_tests.rs"]
mod tests;
