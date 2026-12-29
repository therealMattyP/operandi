//! Layers above a graph, and graphs over graphs, in the standard MaterialX
//! form that Hydra, USD and `.mtlx` export share (docs/GRAPH_STACKING.md,
//! GST-08).
use super::tests::{blender, close, written};
use super::*;
use crate::materialx::baked::{self, Needs};
use crate::materialx::graph_eval::{Eval, Point};
use crate::node_graph;
use crate::shader_eval::{Context, Principled};
use crate::shader_tree::{NewLayer, TextureEffect, TextureSource};

const AT: Point = Point {
    position: [0.31, 0.77, 0.12],
    normal: [0., 0., 1.],
    view: [0.6, 0., -0.8],
    uv: [0.3, 0.8],
};

/// The green metal graph as a layer over the default Material.
fn scene() -> (Scene, NodeId) {
    let mut scene = Scene::default();
    let graphs = blender().shader_tree.node_graphs.graphs.clone();
    let id = scene.shader_tree.import_node_graphs(graphs, None).unwrap()[0];
    (scene, id)
}

fn edit(scene: &mut Scene, id: NodeId, f: impl FnOnce(&mut crate::shader_tree::Node)) {
    let mut n = scene.shader_tree.get(id).unwrap().clone();
    f(&mut n);
    scene.shader_tree.replace(n).unwrap();
}

/// A red, rough Material above layer `below`.
fn paint(scene: &mut Scene, below: NodeId, opacity: f64) -> NodeId {
    let id = (scene.shader_tree)
        .add(NewLayer::Material, Some(below))
        .unwrap();
    edit(scene, id, |n| {
        n.layer.opacity = opacity;
        if let NodeKind::Material(m) = &mut n.kind {
            m.diffuse_color = [0.8, 0.05, 0.05];
            m.roughness = 0.9;
        }
    });
    id
}

/// A blue Constant on the diffuse colour above layer `below`.
fn blue(scene: &mut Scene, below: NodeId, opacity: f64) {
    let id = (scene.shader_tree)
        .add(NewLayer::Constant, Some(below))
        .unwrap();
    edit(scene, id, |n| {
        n.layer.opacity = opacity;
        if let NodeKind::Texture(x) = &mut n.kind {
            x.effect = TextureEffect::DiffuseColor;
            x.source = TextureSource::Constant {
                color: [0., 0., 1.],
                value: 1.,
            };
        }
    });
}

fn surface(scene: &Scene) -> Principled {
    let ctx = Context {
        item: 0,
        ancestors: &[],
        material: crate::material::DEFAULT_MATERIAL,
        part: None,
        sets: &[],
        locators: &[],
    };
    scene.shader_tree.evaluate(&ctx).principled()
}

/// The document for what `scene` shows, and its notes.
fn out(scene: &Scene) -> (Document, Vec<String>) {
    written(&surface(scene), scene)
}

fn value(d: &Document, name: &str) -> Vec<f64> {
    Eval { doc: d, at: AT }.surface(name)
}

fn between(a: &[f64], b: &[f64], t: f64) -> Vec<f64> {
    a.iter().zip(b).map(|(a, b)| a + (b - a) * t).collect()
}

#[test]
fn half_a_material_over_a_graph_exports_as_half_of_each() {
    let (mut s, graph) = scene();
    let (alone, _) = out(&s);
    close(&alone, "base_color", &[0.1, 0.8, 0.2]);
    let above = paint(&mut s, graph, 1.);
    assert!(surface(&s).node.is_none(), "the graph is hidden");
    let (full, notes) = out(&s);
    assert!(notes.is_empty(), "{notes:?}");
    assert!(value(&full, "base_color")[0] > 0.5);
    edit(&mut s, above, |n| n.layer.opacity = 0.5);
    let (half, notes) = out(&s);
    assert!(notes.is_empty(), "{notes:?}");
    for input in ["base_color", "specular_roughness", "base_metalness"] {
        let want = between(&value(&alone, input), &value(&full, input), 0.5);
        close(&half, input, &want);
    }
}

#[test]
fn a_texture_above_a_graph_exports_only_its_effect() {
    let (mut s, graph) = scene();
    blue(&mut s, graph, 0.5);
    let (d, notes) = out(&s);
    assert!(notes.is_empty(), "{notes:?}");
    close(&d, "base_color", &[0.05, 0.4, 0.6]);
    close(&d, "base_metalness", &[1.]);
    close(&d, "specular_roughness", &[0.1]);
}

#[test]
fn what_a_graph_works_out_is_mixed_with_the_layer_above() {
    // The Noise Ramp's colour changes over the surface.
    let mut s = Scene::default();
    s.new_mesh().unwrap();
    s.items.last_mut().unwrap().mesh =
        crate::Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 0)
            .unwrap()
            .into();
    let graphs = node_graph::import(
        include_str!("../../../../fixtures/node-graphs/noise_ramp.json"),
        None,
    )
    .unwrap();
    let id = s.shader_tree.import_node_graphs(graphs, None).unwrap()[0];
    let own = value(&out(&s).0, "base_color");
    blue(&mut s, id, 0.25);
    let (d, notes) = out(&s);
    assert!(notes.is_empty(), "{notes:?}");
    close(&d, "base_color", &between(&own, &[0., 0., 1.], 0.25));
}

#[test]
fn two_graphs_export_mixed() {
    let (mut s, first) = scene();
    let mut graphs = blender().shader_tree.node_graphs.graphs.clone();
    let node = |g: &mut node_graph::StoredGraph| {
        let text = serde_json::to_string(&g.material).unwrap();
        g.material =
            serde_json::from_str(&text.replace("[0.1,0.8,0.2,1.0]", "[0.9,0.0,0.0,1.0]")).unwrap();
    };
    graphs.iter_mut().for_each(node);
    let second = (s.shader_tree.import_node_graphs(graphs, Some(first))).unwrap()[0];
    edit(&mut s, second, |n| n.layer.opacity = 0.5);
    let (d, notes) = out(&s);
    assert!(notes.iter().all(|n| n.contains("approximate")), "{notes:?}");
    close(&d, "base_color", &[0.5, 0.4, 0.1]);
}

#[test]
fn baking_finds_what_a_covering_layer_reads() {
    let (mut s, graph) = scene();
    let above = paint(&mut s, graph, 1.);
    let mask = (s.shader_tree)
        .add(NewLayer::Occlusion, Some(above))
        .unwrap();
    edit(&mut s, mask, |n| {
        if let NodeKind::Texture(x) = &mut n.kind {
            x.effect = TextureEffect::LayerMask;
        }
    });
    // A mask sits directly under the layer it masks.
    let nodes = &mut s.shader_tree.nodes;
    let node = nodes.remove(nodes.iter().position(|n| n.id == mask).unwrap());
    let under = nodes.iter().position(|n| n.id == above).unwrap() + 1;
    nodes.insert(under, node);
    let mut p = surface(&s);
    assert!(p.stack.is_some());
    // Only what the graphs take: the layers under them read it too.
    p.inputs.clear();
    p.bump = None;
    assert_eq!(baked::needs(&p), Needs::PicturePerItem);
}

#[test]
fn a_covered_materialx_graph_is_not_exported_alone() {
    let folder = std::env::temp_dir().join(format!("operandi-covered-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("out.mtlx");
    let (mut s, graph) = scene();
    let stored = super::tests::materialx(
        "<open_pbr_surface name=\"S\" type=\"surfaceshader\"><input name=\"base_color\" type=\"color3\" nodegraph=\"NG\" output=\"out\" /></open_pbr_surface>",
    );
    let id = s.shader_tree.node_graphs.graphs[0].id;
    s.shader_tree.node_graphs.graphs = stored.shader_tree.node_graphs.graphs.clone();
    s.shader_tree.node_graphs.graphs[0].id = id;
    // A group of its own, with no Material in it.
    let group = s.shader_tree.add(NewLayer::Group, None).unwrap();
    let nodes = &mut s.shader_tree.nodes;
    nodes.iter_mut().find(|n| n.id == graph).unwrap().parent = Some(group);
    s.shader_tree.validate().unwrap();
    let exported = |s: &Scene| {
        crate::materialx::export(s, group, &path).unwrap();
        std::fs::read_to_string(&path).unwrap()
    };
    assert!(exported(&s).contains("<nodegraph name=\"NG\">"));
    blue(&mut s, graph, 1.);
    let text = exported(&s);
    assert!(!text.contains("<nodegraph name=\"NG\">"), "{text}");
    std::fs::remove_dir_all(folder).unwrap();
}
