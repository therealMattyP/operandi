//! Layers above a graph in the material a snapshot sends to Hydra
//! (docs/GRAPH_STACKING.md, GST-08). Nothing here needs a renderer.
use super::snapshot_bake_tests::{prepared, squares};
use super::*;
use operandi_core::node_graph::{self, MaterialXGraph};
use operandi_core::shader_tree::{NewLayer, NodeKind};

/// A metal.
const BLENDER: &str = r#"{"format":"operandi-node-graph","format_version":1,"materials":[{
  "name":"Metal","output":"Out","nodes":[
    {"name":"Out","type":"ShaderNodeOutputMaterial"},
    {"name":"Metal","type":"ShaderNodeBsdfPrincipled",
     "inputs":{"Metallic":{"type":"VALUE","value":1.0}}}],
  "links":[{"from":["Metal","BSDF"],"to":["Out","Surface"]}]}]}"#;
const MATERIALX: &str = r#"<materialx version="1.39">
  <open_pbr_surface name="S" type="surfaceshader">
    <input name="base_metalness" type="float" value="1" />
  </open_pbr_surface>
  <surfacematerial name="M" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="S" />
  </surfacematerial>
</materialx>"#;

/// The metalness of the only material Hydra gets.
fn metalness(scene: &Scene) -> f64 {
    let (prepared, meshes) = prepared(scene);
    let snapshot = snapshot::finish(prepared, &meshes);
    assert_eq!(snapshot.materials.len(), 1);
    let m = &snapshot.materials[0];
    let network = (m.network.as_ref()).unwrap_or_else(|| panic!("{:?}", m.network_notes));
    let surface = (network["nodes"].as_array().unwrap().iter())
        .find(|n| n["id"] == "ND_open_pbr_surface_surfaceshader")
        .unwrap();
    let input = (surface["inputs"].as_array().unwrap().iter())
        .find(|i| i["name"] == "base_metalness")
        .unwrap();
    input["value"].as_str().unwrap().parse().unwrap()
}

#[test]
fn a_material_above_a_graph_covers_it_in_hydra() {
    for materialx in [false, true] {
        let mut scene = squares();
        let mut graphs = node_graph::import(BLENDER, None).unwrap();
        if materialx {
            let graph = MaterialXGraph::new("M", std::path::Path::new(""), MATERIALX.into());
            graphs[0].materialx = Some(graph);
        }
        let graph = scene.shader_tree.import_node_graphs(graphs, None).unwrap()[0];
        assert_eq!(metalness(&scene), 1.);
        let above = (scene.shader_tree)
            .add(NewLayer::Material, Some(graph))
            .unwrap();
        // Red: the default Material is clay, which goes out without a network.
        let mut node = scene.shader_tree.get(above).unwrap().clone();
        if let NodeKind::Material(m) = &mut node.kind {
            m.diffuse_color = [0.8, 0.1, 0.1];
        }
        scene.shader_tree.replace(node.clone()).unwrap();
        assert_eq!(metalness(&scene), 0.);
        node.layer.opacity = 0.25;
        scene.shader_tree.replace(node).unwrap();
        assert_eq!(metalness(&scene), 0.75, "materialx: {materialx}");
    }
}
