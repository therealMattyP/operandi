//! Layers above a graph cover it in Cycles (docs/GRAPH_STACKING.md,
//! GST-01 to GST-06).
// The render helpers are only used with the library (`--features cycles`).
#![cfg_attr(not(feature = "cycles"), allow(dead_code, unused_imports))]
use super::node_graph_tests::{GLOW, GREEN, mean, picture, set_opacity, shader_of, square};
use operandi_core::Scene;
use operandi_core::procedural::ProceduralKind;
use operandi_core::shader_tree::{NewLayer, NodeKind, TextureEffect, TextureSource};

/// A Principled surface, black but for a green glow.
const GREEN_PRINCIPLED: &str = r#"{"format":"operandi-node-graph","format_version":1,"materials":[{
  "name":"Lamp","nodes":[
    {"name":"Lamp","type":"ShaderNodeBsdfPrincipled","inputs":{
      "Base Color":{"type":"RGBA","value":[0,0,0,1]},
      "Specular IOR Level":{"type":"VALUE","value":0.0},
      "Emission Color":{"type":"RGBA","value":[0,1,0,1]},
      "Emission Strength":{"type":"VALUE","value":1.0}}},
    {"name":"Material Output","type":"ShaderNodeOutputMaterial","inputs":{}}],
  "links":[{"from":["Lamp","BSDF"],"to":["Material Output","Surface"]}],
  "exposed":[]}]}"#;

/// A Material above layer `below`, black but for a blue glow.
fn blue(scene: &mut Scene, below: u64) -> u64 {
    let id = scene
        .shader_tree
        .add(NewLayer::Material, Some(below))
        .unwrap();
    let mut node = scene.shader_tree.get(id).unwrap().clone();
    if let NodeKind::Material(m) = &mut node.kind {
        m.diffuse_color = [0.; 3];
        m.specular_amount = 0.;
        m.luminous_color = [0., 0., 1.];
        m.luminous_intensity = 1.;
    }
    scene.shader_tree.replace(node).unwrap();
    id
}

#[test]
fn a_covered_graph_compiles_with_every_index_in_range() {
    let (mut scene, id) = square(GLOW);
    let above = blue(&mut scene, id);
    set_opacity(&mut scene, above, 0.5);
    let bump = NewLayer::Procedural(ProceduralKind::Noise);
    let bump = scene.shader_tree.add(bump, Some(above)).unwrap();
    let mut node = scene.shader_tree.get(bump).unwrap().clone();
    if let NodeKind::Texture(t) = &mut node.kind {
        t.effect = TextureEffect::Bump;
    }
    scene.shader_tree.replace(node).unwrap();
    let sh = shader_of(&scene);
    assert!(sh.is_valid());
    let g = sh.node_graph.unwrap();
    assert!(g.graph.links.iter().all(|l| l.to < g.graph.nodes.len()));
    assert!(g.drivers.iter().all(|&d| (d as usize) < sh.ops.len()));
    assert!(g.graph.nodes.iter().any(|n| n.cycles == "bump"));
}

#[cfg(feature = "cycles")]
#[test]
fn half_a_material_over_a_graph_renders_half_of_each() {
    // A Principled graph takes the Material into its own inputs; a plain
    // Emission has none, so the two surfaces mix.
    for graph in [GREEN_PRINCIPLED, GREEN] {
        let (mut scene, id) = square(graph);
        let alone = mean(&picture(&scene, 8)[27..29]);
        assert!(alone[1] > 0.9 && alone[2] < 0.05, "alone: {alone:?}");
        let above = blue(&mut scene, id);
        let full = mean(&picture(&scene, 8)[27..29]);
        assert!(full[2] > 0.9 && full[1] < 0.05, "covered: {full:?}");
        set_opacity(&mut scene, above, 0.5);
        let half = mean(&picture(&scene, 8)[27..29]);
        assert!(half[0] < 0.05, "the red under the graph shows: {half:?}");
        assert!(half[1] > 0.2 && half[2] > 0.2, "half: {half:?}");
    }
}

#[cfg(feature = "cycles")]
#[test]
fn a_texture_above_a_graph_changes_only_its_effect() {
    let (mut scene, id) = square(GREEN_PRINCIPLED);
    let tex = scene.shader_tree.add(NewLayer::Constant, Some(id)).unwrap();
    let mut node = scene.shader_tree.get(tex).unwrap().clone();
    if let NodeKind::Texture(t) = &mut node.kind {
        t.effect = TextureEffect::LuminousColor;
        t.source = TextureSource::Constant {
            color: [0., 0., 1.],
            value: 1.,
        };
    }
    scene.shader_tree.replace(node.clone()).unwrap();
    let glow = mean(&picture(&scene, 8)[27..29]);
    assert!(glow[2] > 0.9 && glow[1] < 0.05, "{glow:?}");
    // On the roughness, the glow stays green.
    if let NodeKind::Texture(t) = &mut node.kind {
        t.effect = TextureEffect::Roughness;
    }
    scene.shader_tree.replace(node).unwrap();
    let glow = mean(&picture(&scene, 8)[27..29]);
    assert!(glow[1] > 0.9 && glow[2] < 0.05, "{glow:?}");
}

#[cfg(feature = "cycles")]
#[test]
fn two_graphs_render_mixed() {
    let (mut scene, first) = square(GREEN);
    let blue = GREEN.replace("[0,1,0,1]", "[0,0,1,1]");
    let graphs = operandi_core::node_graph::import(&blue, None).unwrap();
    let second = scene
        .shader_tree
        .import_node_graphs(graphs, Some(first))
        .unwrap()[0];
    set_opacity(&mut scene, second, 0.5);
    set_opacity(&mut scene, first, 0.5);
    // Red under both: a quarter; green a quarter; blue a half.
    let got = mean(&picture(&scene, 8)[27..29]);
    for (v, want) in got.iter().zip([0.25, 0.25, 0.5]) {
        assert!((v - want).abs() < 0.06, "{got:?}");
    }
}
