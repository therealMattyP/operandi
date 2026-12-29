//! A MaterialX material the shader tree can't show as layers, kept whole
//! as a MaterialX graph (materials architecture, slice 1;
//! docs/MATERIALX_GRAPHS.md).
//!
//! Where MX-04 used to refuse such a material, [`preset`] makes a Material
//! preset holding one Material Group with a Node Material layer whose
//! graph is the material's own MaterialX text. Cycles renders it through
//! `materialx::cycles`; the viewport draws it from the same nodes
//! (`graph_view`, stage 5). A material whose nodes can't be translated is still
//! refused whole, naming the node.
use super::doc::Document;
use super::source::Source;
use super::{NEEDS_NODES, cycles, write};
use crate::node_graph::{GraphMaterial, MaterialXGraph, NodeSection, StoredGraph};
use crate::preset::{Preset, PresetHeader, PresetKind};
use crate::shader_tree::{GroupMask, Layer, Node, NodeKind, NodeMaterialLayer, ShaderTree};
use crate::{Result, Scene};
use std::path::Path;

/// The refusal for a material whose graph can't render.
pub fn refusal(r: &cycles::Refusal) -> String {
    if r.node.is_empty() {
        format!("{NEEDS_NODES}: {}", r.reason)
    } else {
        format!("{NEEDS_NODES}: {} ({}), {}", r.node, r.category, r.reason)
    }
}

/// Material `material` (the first when `None`) as a graph layer preset,
/// with notes on what the render approximates. For a document that isn't
/// a file's: the graph keeps what the material reads. See
/// [`preset_from_text`].
pub fn preset(
    doc: &Document,
    material: Option<&str>,
    folder: &Path,
) -> Result<(Preset, Vec<String>)> {
    build(doc, material, folder, |name| Ok(write::material(doc, name)))
}

/// [`preset`] for `doc` read from `text`: the graph keeps the file's own
/// text (comments, nodes that aren't wired up, slider ranges), less the
/// file's other materials.
pub fn preset_from_text(
    doc: &Document,
    text: &str,
    material: Option<&str>,
    folder: &Path,
) -> Result<(Preset, Vec<String>)> {
    build(doc, material, folder, |name| {
        let mut source = Source::parse(text)?;
        source.keep_material(doc, name);
        source.fold_prefixes();
        source.take_graph_mark();
        Ok(source.text())
    })
}

/// The preset, with the graph's stored text for the material's name.
fn build(
    doc: &Document,
    material: Option<&str>,
    folder: &Path,
    text: impl FnOnce(&str) -> Result<String>,
) -> Result<(Preset, Vec<String>)> {
    let translated = cycles::translate(doc, material, folder).map_err(|r| refusal(&r))?;
    let name = translated.name.clone();
    let text = text(&name)?;
    let graph = StoredGraph {
        id: 1,
        material: GraphMaterial {
            name: name.clone(),
            output: "Material Output".into(),
            nodes: Vec::new(),
            links: Vec::new(),
            exposed: Vec::new(),
            groups_used: Vec::new(),
            extra: Default::default(),
        },
        groups: Vec::new(),
        source: Default::default(),
        licence: Default::default(),
        materialx: Some(MaterialXGraph::new(&name, folder, text)),
    };
    // The stored text must read back as the same render.
    let again = graph.flatten(&Default::default())?;
    if again != translated.graph {
        return Err(format!(
            "{name}: the stored MaterialX graph reads back differently"
        ));
    }
    let node = |id: u64, parent: Option<u64>, name: String, kind: NodeKind| Node {
        id,
        parent,
        name,
        layer: Layer::default(),
        kind,
        extras: Default::default(),
    };
    let scene = Scene {
        shader_tree: ShaderTree {
            node_views: Default::default(),
            nodes: vec![
                node(1, None, name.clone(), NodeKind::Group(GroupMask::default())),
                node(
                    2,
                    Some(1),
                    format!("{name} Graph"),
                    NodeKind::NodeMaterial(NodeMaterialLayer {
                        graph: Some(1),
                        overrides: Default::default(),
                    }),
                ),
            ]
            .into(),
            next_id: 3,
            outputs: Default::default(),
            node_graphs: NodeSection {
                graphs: vec![graph],
                ..Default::default()
            },
        }
        .into(),
        ..Scene::default()
    };
    scene.validate()?;
    let mut notes = vec![format!(
        "{name}: kept as a MaterialX graph ({} Cycles nodes)",
        translated.graph.nodes.len()
    )];
    notes.extend(translated.notes);
    Ok((
        Preset {
            header: PresetHeader {
                kind: PresetKind::Material,
                thumbnail: None,
                source: None,
            },
            scene,
        },
        notes,
    ))
}
