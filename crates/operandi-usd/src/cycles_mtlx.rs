//! USD export of Blender Node Material layers (usd-gaps-3): a Material
//! Group shown by a Node Material layer whose graph came from Blender
//! (Cycles nodes, `node_graph`) goes out as the MaterialX nodes those
//! nodes map to (`operandi_core::materialx::from_cycles`), onto an
//! open_pbr_surface, so other programs see the graph rather than a Preview
//! Surface average.
use crate::materialx_out::Network;
use operandi_core::Scene;
use operandi_core::materialx::from_cycles::{Options, document_with, safe};
use operandi_core::materialx::tree_graph_layer::generated;
use operandi_core::node_view::GroupNodes;
use operandi_core::shader_eval::{Expr, Principled};
use operandi_core::shader_tree::{NodeId, NodeKind};
use std::collections::BTreeMap;

/// Whether `surface` is more than its graph layer's own graph: the graph
/// covers the layers below in part, or layers drive its inputs. The tree's
/// standard form (`materialx_out::tree_network`) mixes those.
fn mixes_graph(surface: &Principled) -> bool {
    surface
        .node
        .as_ref()
        .is_some_and(|n| !n.drivers.is_empty() || n.coverage != Expr::scalar(1.))
}

/// The network of the graph layer showing the group for polygon tag `tag`:
/// mixed with the layers around it (`surface` is the group's), or the graph
/// alone when it covers them or the mix can't be written. `None` when no
/// graph shows, as under a Material that hides it.
pub fn graph_or_mix(
    scene: &Scene,
    tag: &str,
    surface: Option<&Principled>,
    name: &str,
    free: Option<&GroupNodes>,
) -> Result<Option<(Network, Vec<String>)>, String> {
    if let Some(s) = surface {
        // Layers above hide every graph (GST-02).
        if s.node.is_none() {
            return Ok(None);
        }
        // The graph alone would leave out the layers above it.
        if s.stack.is_some() {
            return crate::materialx_out::tree_network(scene, s, name, free).map(Some);
        }
    }
    let mixed = surface
        .filter(|s| mixes_graph(s))
        .and_then(|s| crate::materialx_out::tree_network(scene, s, name, free).ok());
    match mixed {
        Some(net) => Ok(Some(net)),
        None => crate::materialx_out::graph_network(scene, tag),
    }
}

/// The network of group `group` when its first enabled layer is a fully
/// opaque Node Material with a Blender graph; `None` for any other group
/// (one below full opacity goes out as the tree's standard form).
pub fn group_network(
    scene: &Scene,
    group: NodeId,
) -> Result<Option<(Network, Vec<String>)>, String> {
    let tree = &scene.shader_tree;
    let Some(top) = tree.children(Some(group)).find(|n| n.layer.enable) else {
        return Ok(None);
    };
    let NodeKind::NodeMaterial(m) = &top.kind else {
        return Ok(None);
    };
    let Some(graph) = m.graph.and_then(|g| tree.node_graphs.get(g)) else {
        return Ok(None);
    };
    if graph.materialx.is_some() {
        return Ok(None);
    }
    if top.layer.opacity < 1. {
        return Ok(None);
    }
    let flat = graph.flatten(&tree.exposed_values(m, &BTreeMap::new()))?;
    let name = graph.material.name.clone();
    let options = Options {
        generated: generated(scene, top.id),
        ..Options::default()
    };
    let (doc, notes) = document_with(&flat, &name, options);
    let net =
        crate::materialx_graph_out::flat_network(&doc, &safe(&name), std::path::Path::new(""))?;
    Ok(Some((net, notes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use operandi_core::materialx::from_cycles::document;
    use operandi_core::node_graph::{FlatGraph, FlatLink, FlatNode, FlatValue};

    fn node(cycles: &'static str, name: &str, values: Vec<(&str, FlatValue)>) -> FlatNode {
        FlatNode {
            cycles,
            name: name.into(),
            values: values
                .into_iter()
                .map(|(s, v)| (s.to_string(), v))
                .collect(),
        }
    }
    fn link(from: usize, fs: &str, to: usize, ts: &str) -> FlatLink {
        FlatLink {
            from,
            from_socket: fs.into(),
            to,
            to_socket: ts.into(),
        }
    }

    #[test]
    fn principled_math_and_pictures_map_and_the_rest_is_named() {
        let flat = FlatGraph {
            nodes: vec![
                node("output", "Material Output", vec![]),
                node(
                    "principled_bsdf",
                    "Principled BSDF",
                    vec![
                        ("Metallic", FlatValue::Float(1.)),
                        ("Specular IOR Level", FlatValue::Float(0.25)),
                    ],
                ),
                node(
                    "image_texture",
                    "Image Texture",
                    vec![
                        ("Filename", FlatValue::Text("/p/wood.png".into())),
                        ("Colorspace", FlatValue::Text("__builtin_srgb".into())),
                    ],
                ),
                node(
                    "math",
                    "Math",
                    vec![
                        ("Type", FlatValue::Text("multiply".into())),
                        ("Value2", FlatValue::Float(0.5)),
                    ],
                ),
                node("attribute", "Attribute", vec![]),
            ],
            links: vec![
                link(1, "BSDF", 0, "Surface"),
                link(2, "Color", 1, "Base Color"),
                link(2, "Alpha", 3, "Value1"),
                link(3, "Value", 1, "Roughness"),
                link(4, "Fac", 1, "Coat Weight"),
            ],
        };
        let (doc, notes) = document(&flat, "Wood");
        let s = doc
            .elements
            .iter()
            .find(|e| e.category == "open_pbr_surface")
            .unwrap();
        assert_eq!(
            s.input("base_metalness").unwrap().value.as_deref(),
            Some("1")
        );
        assert_eq!(
            s.input("specular_weight").unwrap().value.as_deref(),
            Some("0.5")
        );
        assert!(s.input("base_color").unwrap().nodename.is_some());
        // A node with no counterpart gives a middle value.
        assert_eq!(
            s.input("coat_weight").unwrap().value.as_deref(),
            Some("0.5")
        );
        let m = doc
            .elements
            .iter()
            .find(|e| e.category == "multiply")
            .unwrap();
        assert_eq!(m.input("in2").unwrap().value.as_deref(), Some("0.5"));
        let image = doc.elements.iter().find(|e| e.category == "image").unwrap();
        assert_eq!(image.ty, "color4");
        assert_eq!(
            image.input("file").unwrap().colorspace.as_deref(),
            Some("srgb_texture")
        );
        assert!(notes.iter().any(|n| n.contains("Attribute")), "{notes:?}");
        // It is a network the USD writer takes.
        let net = crate::materialx_graph_out::flat_network(&doc, "Wood", std::path::Path::new(""))
            .unwrap();
        assert!(net.nodes.iter().any(|n| n.id == "ND_image_color4"));
    }

    #[test]
    fn a_glass_surface_goes_out_as_openpbr_glass() {
        let flat = FlatGraph {
            nodes: vec![
                node("output", "Material Output", vec![]),
                node("glass_bsdf", "Glass", vec![]),
            ],
            links: vec![link(1, "BSDF", 0, "Surface")],
        };
        let (doc, notes) = document(&flat, "G");
        assert!(notes.is_empty(), "{notes:?}");
        let net =
            crate::materialx_graph_out::flat_network(&doc, "G", std::path::Path::new("")).unwrap();
        let shader = net
            .nodes
            .iter()
            .find(|n| n.id == "ND_open_pbr_surface_surfaceshader")
            .unwrap();
        assert!(
            shader
                .inputs
                .iter()
                .any(|i| i.name == "transmission_weight")
        );
    }

    const METAL: &str = r#"{
  "format": "operandi-node-graph", "format_version": 1,
  "materials": [{
    "name": "Default", "output": "Out",
    "nodes": [
      {"name": "Out", "type": "ShaderNodeOutputMaterial"},
      {"name": "Metal", "type": "ShaderNodeBsdfPrincipled",
       "inputs": {"Metallic": {"type": "VALUE", "value": 1.0},
                  "Roughness": {"type": "VALUE", "value": 0.1}}}
    ],
    "links": [{"from": ["Metal", "BSDF"], "to": ["Out", "Surface"]}]
  }]
}"#;
    const MATERIALX: &str = r#"<materialx version="1.39">
  <open_pbr_surface name="S" type="surfaceshader">
    <input name="base_metalness" type="float" value="1" />
  </open_pbr_surface>
  <surfacematerial name="M" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="S" />
  </surfacematerial>
</materialx>"#;

    /// A graph layer below full opacity goes out mixed with the layers
    /// under it, a Blender graph and a MaterialX one alike.
    #[test]
    fn a_half_covering_graph_goes_out_mixed() {
        use operandi_core::{material::DEFAULT_MATERIAL, mesh::Mesh, node_graph};
        let mut scene = Scene::default();
        scene.new_mesh().unwrap();
        scene.items.last_mut().unwrap().mesh =
            Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 1)
                .unwrap()
                .into();
        let dir = std::env::temp_dir().join(format!("operandi-half-graph-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sidecar = dir.join("half_graphs.json");
        std::fs::write(&sidecar, METAL).unwrap();
        let tags = [DEFAULT_MATERIAL.to_string()].into_iter().collect();
        crate::import_graphs::add(&mut scene, &sidecar, &tags).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let metalness = |scene: &Scene| {
            let plan = crate::plan::plan(scene, &Default::default()).unwrap();
            let m = plan.materials.first().expect("a material");
            let net = m
                .mtlx
                .as_ref()
                .unwrap_or_else(|| panic!("no network: {:?}", plan.notes));
            let s = net
                .nodes
                .iter()
                .find(|n| n.id == "ND_open_pbr_surface_surfaceshader")
                .expect("an OpenPBR surface");
            let i = s.inputs.iter().find(|i| i.name == "base_metalness");
            format!("{:?}", i.expect("its metalness").value)
        };
        assert_eq!(metalness(&scene), "Text(\"1\")");
        for node in &mut scene.shader_tree.nodes {
            if matches!(node.kind, NodeKind::NodeMaterial(_)) {
                node.layer.opacity = 0.5;
            }
        }
        assert_eq!(metalness(&scene), "Text(\"0.5\")");
        scene.shader_tree.node_graphs.graphs[0].materialx = Some(node_graph::MaterialXGraph::new(
            "M",
            std::path::Path::new(""),
            MATERIALX.into(),
        ));
        assert_eq!(metalness(&scene), "Text(\"0.5\")");

        // A Material above the graph covers it (GST-01, GST-02).
        let graph = (scene.shader_tree.nodes.iter_mut())
            .find(|n| matches!(n.kind, NodeKind::NodeMaterial(_)))
            .unwrap();
        graph.layer.opacity = 1.;
        let graph = graph.id;
        let above = (scene.shader_tree)
            .add(operandi_core::shader_tree::NewLayer::Material, Some(graph))
            .unwrap();
        assert_eq!(metalness(&scene), "Text(\"0\")");
        for node in &mut scene.shader_tree.nodes {
            if node.id == above {
                node.layer.opacity = 0.25;
            }
        }
        assert_eq!(metalness(&scene), "Text(\"0.75\")");
    }
}
