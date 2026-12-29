//! A graph's displacement counts by its layer's coverage, over the
//! layers' own, on a finely divided mesh (docs/GRAPH_STACKING.md, GST-05).
#![cfg(feature = "cycles")]
use super::node_graph_tests::{picture, set_opacity, square};
use operandi_core::Scene;
use operandi_core::shader_tree::{NewLayer, NodeKind, TextureEffect, TextureSource};

/// The picture's side in pixels.
const SIZE: u32 = 96;
/// How far the graphs push the surface, in metres.
const PUSH: f64 = 1.;

/// A green glow pushed out by `PUSH` times what `nodes` and `links` give
/// "Height".
fn pushed(height: &str, nodes: &str, links: &str) -> String {
    format!(
        r#"{{"format":"operandi-node-graph","format_version":1,"materials":[{{
  "name":"Push","nodes":[{nodes}
    {{"name":"Glow","type":"ShaderNodeEmission","inputs":{{
      "Color":{{"type":"RGBA","value":[0,1,0,1]}},"Strength":{{"type":"VALUE","value":1.0}}}}}},
    {{"name":"Move","type":"ShaderNodeDisplacement","inputs":{{
      "Height":{{"type":"VALUE","value":{height}}},
      "Midlevel":{{"type":"VALUE","value":0.0}},"Scale":{{"type":"VALUE","value":{PUSH}}}}}}},
    {{"name":"Material Output","type":"ShaderNodeOutputMaterial","inputs":{{}}}}],
  "links":[{links}
    {{"from":["Glow","Emission"],"to":["Material Output","Surface"]}},
    {{"from":["Move","Displacement"],"to":["Material Output","Displacement"]}}],
  "exposed":[]}}]}}"#
    )
}

/// How far the square has moved towards the camera (5 m away), from how
/// big it looks.
fn moved(scene: &Scene) -> f64 {
    let picture = picture(scene, SIZE);
    let lit = picture.iter().filter(|p| p[0] + p[1] > 0.5);
    let side = (lit.count() as f64).sqrt() / f64::from(SIZE);
    // A side of 1 m at distance d fills 1 / (2 * 0.15 * d) of the picture.
    5. - 1. / (0.3 * side)
}

/// A displacement layer right above the Base Material, so below the graph,
/// that pushes by `height` metres.
fn layer_below(scene: &mut Scene, height: f64) {
    let tree = &mut scene.shader_tree;
    let id = tree.add(NewLayer::Constant, None).unwrap();
    let mut node = tree.get(id).unwrap().clone();
    if let NodeKind::Texture(t) = &mut node.kind {
        t.effect = TextureEffect::Displacement;
        t.source = TextureSource::Constant {
            color: [0.; 3],
            value: 1.,
        };
    }
    tree.replace(node).unwrap();
    let mut base = tree.get(4).unwrap().clone();
    if let NodeKind::Material(m) = &mut base.kind {
        m.displacement_distance = height;
    }
    tree.replace(base).unwrap();
    // New layers land on top; the tree goes from top to bottom.
    let place = |id| move |n: &operandi_core::shader_tree::Node| n.id == id;
    let node = tree.nodes.iter().position(place(id)).unwrap();
    let node = tree.nodes.remove(node);
    let base = tree.nodes.iter().position(place(4)).unwrap();
    tree.nodes.insert(base, node);
    tree.validate().unwrap();
}

fn assert_moved(what: &str, scene: &Scene, want: f64) {
    let got = moved(scene);
    assert!((got - want).abs() < 0.08, "{what}: {got}, not {want}");
}

#[test]
fn a_graphs_displacement_counts_by_its_opacity() {
    let (mut scene, graph) = square(&pushed("1.0", "", ""));
    for opacity in [1., 0.5, 0.1] {
        set_opacity(&mut scene, graph, opacity);
        assert_moved("the graph alone", &scene, PUSH * opacity);
    }
}

#[test]
fn the_layers_displacement_shows_where_a_graph_does_not_cover() {
    let (mut scene, graph) = square(&pushed("1.0", "", ""));
    layer_below(&mut scene, 0.4);
    assert_moved("covered", &scene, PUSH);
    set_opacity(&mut scene, graph, 0.5);
    assert_moved("half of each", &scene, 0.7);
}

#[test]
fn a_graphs_displacement_moves_more_than_the_corners() {
    // Up in the middle of the square, 0 at its corners: only a divided mesh
    // has points there.
    let nodes = r#"
    {"name":"TC","type":"ShaderNodeTexCoord","inputs":{}},
    {"name":"Across","type":"ShaderNodeTexGradient","props":{"gradient_type":"LINEAR"},"inputs":{}},
    {"name":"Middle","type":"ShaderNodeMath","props":{"operation":"COMPARE"},"inputs":{
      "Value_001":{"type":"VALUE","value":0.5},"Value_002":{"type":"VALUE","value":0.4}}},"#;
    let links = r#"
    {"from":["TC","Generated"],"to":["Across","Vector"]},
    {"from":["Across","Fac"],"to":["Middle","Value"]},
    {"from":["Middle","Value"],"to":["Move","Height"]},"#;
    let (scene, _) = square(&pushed("0.0", nodes, links));
    let got = moved(&scene);
    assert!(got > 0.5 * PUSH, "only the corners moved: {got}");
}
