//! Layers above a graph cover it (docs/GRAPH_STACKING.md, GST-01 to GST-08).
use super::*;
use crate::graph_view::GraphSpace;
use crate::node_graph::{self, StoredGraph};
use crate::shader_tree::{NewLayer, TextureEffect, TextureSource};

const GRAPH: &str = include_str!("../../../../../fixtures/node-graphs/noise_ramp.json");

fn ctx() -> Context<'static> {
    Context {
        item: 0,
        ancestors: &[],
        material: crate::material::DEFAULT_MATERIAL,
        part: None,
        sets: &[],
        locators: &[],
    }
}

fn graph() -> Vec<StoredGraph> {
    node_graph::import(GRAPH, None).unwrap()
}

/// The default tree with the Noise Ramp graph over its Material.
fn tree() -> (ShaderTree, NodeId) {
    let mut t = ShaderTree::default();
    let id = t.import_node_graphs(graph(), None).unwrap()[0];
    (t, id)
}

fn edit(t: &mut ShaderTree, id: NodeId, f: impl FnOnce(&mut crate::shader_tree::Node)) {
    let mut n = t.get(id).unwrap().clone();
    f(&mut n);
    t.replace(n).unwrap();
}

/// A red, rough Material above layer `below`.
fn paint(t: &mut ShaderTree, below: NodeId, opacity: f64) -> NodeId {
    let id = t.add(NewLayer::Material, Some(below)).unwrap();
    edit(t, id, |n| {
        n.layer.opacity = opacity;
        if let NodeKind::Material(m) = &mut n.kind {
            m.diffuse_color = [0.8, 0.05, 0.05];
            m.roughness = 0.9;
        }
    });
    id
}

/// A Constant texture above layer `below`.
fn constant(
    t: &mut ShaderTree,
    below: NodeId,
    effect: TextureEffect,
    color: [f64; 3],
    value: f64,
) -> NodeId {
    let id = t.add(NewLayer::Constant, Some(below)).unwrap();
    edit(t, id, |n| {
        if let NodeKind::Texture(x) = &mut n.kind {
            x.effect = effect;
            x.source = TextureSource::Constant { color, value };
        }
    });
    id
}

/// A black and white pattern as a mask over layer `of`.
fn mask(t: &mut ShaderTree, of: NodeId) -> NodeId {
    let id = t
        .add(
            NewLayer::Procedural(crate::procedural::ProceduralKind::Noise),
            Some(of),
        )
        .unwrap();
    edit(t, id, |n| {
        if let NodeKind::Texture(x) = &mut n.kind {
            x.effect = TextureEffect::LayerMask;
        }
    });
    // A mask sits directly under the layer it masks.
    let at = |t: &ShaderTree, id| t.nodes.iter().position(|n| n.id == id).unwrap();
    let node = t.nodes.remove(at(t, id));
    let under = at(t, of) + 1;
    t.nodes.insert(under, node);
    id
}

fn stack(t: &ShaderTree) -> Option<std::sync::Arc<GraphStack>> {
    t.evaluate(&ctx()).principled().stack
}

/// The one Principled surface of a stack, by its inputs: a value or the
/// tree value driving it.
fn input(s: &GraphStack, node: usize, socket: &str) -> Option<Expr> {
    match s.flat.value(node, socket)? {
        FlatValue::Float(v) => Some(Expr::scalar(*v)),
        FlatValue::Vec3(v) => Some(Expr::Const(*v)),
        FlatValue::Driven(k) => Some(s.drivers[*k].0.clone()),
        _ => None,
    }
}

fn principled_nodes(s: &GraphStack) -> Vec<usize> {
    (0..s.flat.nodes.len())
        .filter(|&n| s.flat.nodes[n].cycles == "principled_bsdf")
        .collect()
}

/// What the viewport draws.
fn drawn(t: &ShaderTree) -> Surface {
    let s = t.evaluate_for_viewport(&ctx());
    let mut draw = |n: &NodeUse| {
        let (values, drivers) = graph_view::exposed(n);
        let flat = t
            .node_graphs
            .get(n.graph)
            .unwrap()
            .flatten(&values)
            .unwrap();
        graph_view::surface(&flat, &drivers, &GraphSpace::default(), &mut |_| None).unwrap()
    };
    if s.graph_is_covered() {
        return t.graphs_in_view(&ctx(), s, &mut draw);
    }
    let Some(n) = s.node.clone() else {
        return s;
    };
    let view = draw(&n);
    graph_view::apply(s, &n.coverage, &view)
}

#[test]
fn a_graph_with_nothing_above_is_left_alone() {
    let (mut t, id) = tree();
    let s = t.evaluate(&ctx());
    assert!(!s.graph_is_covered() && s.stack.is_none());
    assert_eq!(s.node.unwrap().layer, id);
    // Nor by a layer that is off, or at nothing.
    let above = paint(&mut t, id, 0.);
    assert!(stack(&t).is_none());
    edit(&mut t, above, |n| {
        n.layer.opacity = 1.;
        n.layer.enable = false;
    });
    assert!(stack(&t).is_none());
    // A Driver is no part of the surface.
    constant(&mut t, id, TextureEffect::DriverA, [1.; 3], 1.);
    assert!(stack(&t).is_none());
}

#[test]
fn a_full_material_above_hides_the_graph() {
    let (mut t, id) = tree();
    paint(&mut t, id, 1.);
    let p = t.evaluate(&ctx()).principled();
    assert!(p.node.is_none() && p.stack.is_none());
    let colour = p.inputs.iter().find(|(i, _)| *i == Input::BaseColor);
    assert_eq!(colour.unwrap().1, Expr::Const([0.8, 0.05, 0.05]));
    let seen = drawn(&t);
    assert!(seen.node.is_none());
    assert_eq!(*seen.get(Ch::DiffuseColor), Expr::Const([0.8, 0.05, 0.05]));
}

#[test]
fn a_colour_layer_changes_only_the_graphs_colour() {
    let (mut t, id) = tree();
    constant(&mut t, id, TextureEffect::DiffuseColor, [0., 1., 0.], 1.);
    let s = stack(&t).expect("the graph is covered");
    let [node] = principled_nodes(&s)[..] else {
        panic!("{:?}", s.flat.nodes);
    };
    assert_eq!(
        input(&s, node, "Base Color"),
        Some(Expr::Const([0., 1., 0.]))
    );
    assert!(!s.flat.is_linked(node, "Base Color"));
    // Every other input is what the graph alone has.
    let n = t.evaluate(&ctx()).node.unwrap();
    let (values, _) = graph_view::exposed(&n);
    let alone = t
        .node_graphs
        .get(n.graph)
        .unwrap()
        .flatten(&values)
        .unwrap();
    let was = alone
        .nodes
        .iter()
        .position(|n| n.cycles == "principled_bsdf")
        .unwrap();
    let rest = |f: &FlatGraph, n: usize| -> Vec<_> {
        let mut v = f.nodes[n].values.clone();
        v.retain(|(s, _)| s != "Base Color");
        v
    };
    assert_eq!(rest(&s.flat, node), rest(&alone, was));
    assert_eq!(s.coverage, Expr::scalar(1.));
    assert_eq!(*drawn(&t).get(Ch::DiffuseColor), Expr::Const([0., 1., 0.]));
}

#[test]
fn a_masked_material_reads_the_graph_where_the_mask_is_black() {
    let (mut t, id) = tree();
    let above = paint(&mut t, id, 1.);
    mask(&mut t, above);
    let s = stack(&t).expect("the graph is covered");
    let node = principled_nodes(&s)[0];
    let Some(Expr::Mix { fac, a, b, .. }) = input(&s, node, "Base Color") else {
        panic!("a mix of the graph's colour and the layer's");
    };
    assert!(matches!(*a, Expr::Nodes(_)), "{a:?}");
    assert_eq!(*b, Expr::Const([0.8, 0.05, 0.05]));
    assert!(fac.varies_by_pattern());
    // The viewport mixes the same two by the same mask.
    let seen = drawn(&t);
    let Expr::Mix {
        fac: drawn_fac, b, ..
    } = seen.get(Ch::DiffuseColor)
    else {
        panic!("{:?}", seen.get(Ch::DiffuseColor));
    };
    assert_eq!((drawn_fac, &**b), (&fac, &Expr::Const([0.8, 0.05, 0.05])));
}

#[test]
fn half_a_material_gives_half_of_each_value() {
    let (mut t, id) = tree();
    let alone = drawn(&t).get(Ch::Roughness).constant().unwrap()[0];
    paint(&mut t, id, 0.5);
    let s = stack(&t).unwrap();
    let node = principled_nodes(&s)[0];
    let half = (alone + 0.9) / 2.;
    let render = input(&s, node, "Roughness").unwrap().constant().unwrap()[0];
    let view = drawn(&t).get(Ch::Roughness).constant().unwrap()[0];
    assert!((render - half).abs() < 1e-9, "{render} {half}");
    assert!((view - half).abs() < 1e-9, "{view} {half}");
}

#[test]
fn a_group_covers_a_graph_by_its_own_opacity() {
    let (mut t, id) = tree();
    let above = paint(&mut t, id, 1.);
    let folder = t.add(NewLayer::Folder, Some(above)).unwrap();
    edit(&mut t, folder, |n| n.layer.opacity = 0.25);
    let paint = t.nodes.iter_mut().find(|n| n.id == above);
    paint.unwrap().parent = Some(folder);
    let s = stack(&t).expect("a quarter of the Material shows");
    let node = principled_nodes(&s)[0];
    let e = input(&s, node, "Base Color").unwrap();
    let Expr::Mix { fac, .. } = e else {
        panic!("{e:?}");
    };
    assert_eq!(*fac, Expr::scalar(0.25));
}

#[test]
fn two_graphs_mix_and_a_full_one_hides_the_one_below() {
    let (mut t, first) = tree();
    let second = t.import_node_graphs(graph(), Some(first)).unwrap()[0];
    let order = |t: &ShaderTree, id| t.nodes.iter().position(|n| n.id == id);
    assert!(order(&t, second) < order(&t, first), "the second is above");
    let s = t.evaluate(&ctx());
    assert!(s.under.is_empty() && s.stack.is_none());
    assert_eq!(s.node.unwrap().layer, second);
    edit(&mut t, second, |n| n.layer.opacity = 0.25);
    let s = t.evaluate(&ctx());
    assert_eq!(s.under.len(), 1);
    let s = s.principled().stack.expect("both show");
    assert_eq!(principled_nodes(&s).len(), 2);
    assert_eq!(s.coverage, Expr::scalar(1.));
    let (top, _) = s.flat.feeding("Surface").unwrap();
    assert_eq!(s.flat.nodes[top].cycles, "mix_closure");
    assert_eq!(input(&s, top, "Fac"), Some(Expr::scalar(0.25)));
}

#[test]
fn a_bump_layer_above_adds_to_the_graph() {
    let (mut t, id) = tree();
    let bump = t
        .add(
            NewLayer::Procedural(crate::procedural::ProceduralKind::Noise),
            Some(id),
        )
        .unwrap();
    edit(&mut t, bump, |n| {
        if let NodeKind::Texture(x) = &mut n.kind {
            x.effect = TextureEffect::Bump;
        }
    });
    let s = stack(&t).expect("the bump reaches the graph");
    let node = principled_nodes(&s)[0];
    let from = s
        .flat
        .links
        .iter()
        .find(|l| (l.to, l.to_socket.as_str()) == (node, "Normal"));
    let from = from.expect("a normal").from;
    assert_eq!(s.flat.nodes[from].cycles, "bump");
    // The colour is still the graph's own link.
    assert!(s.flat.is_linked(node, "Base Color"));
    assert!(drawn(&t).bump().is_some());
}

#[test]
fn links_and_drivers_stay_in_range() {
    let (mut t, first) = tree();
    let second = t.import_node_graphs(graph(), Some(first)).unwrap()[0];
    edit(&mut t, second, |n| n.layer.opacity = 0.5);
    let above = paint(&mut t, second, 1.);
    mask(&mut t, above);
    let s = stack(&t).unwrap();
    assert!(
        s.flat
            .links
            .iter()
            .all(|l| l.from < s.flat.nodes.len() && l.to < s.flat.nodes.len())
    );
    let driven = s.flat.nodes.iter().flat_map(|n| &n.values);
    for (_, v) in driven {
        if let FlatValue::Driven(k) = v {
            assert!(*k < s.drivers.len());
        }
    }
    assert_eq!(
        s.flat.nodes.iter().filter(|n| n.cycles == "output").count(),
        1
    );
}

/// The tree's graph with a displacement of 1, over layers that move the
/// surface by `layers`: what feeds the output's displacement.
fn displacement(opacity: f64, layers: Option<f64>) -> (GraphStack, usize) {
    let mut flat = FlatGraph::default();
    let own = add(&mut flat, "displacement");
    let out = add(&mut flat, "output");
    connect(&mut flat, (own, "Displacement".into()), out, "Displacement");
    let s = GraphStack::alone(flat, Vec::new(), Expr::scalar(opacity))
        .over_displacement(layers.map(Expr::scalar).as_ref());
    let from = s.flat.feeding("Displacement").unwrap().0;
    (s, from)
}

#[test]
fn a_graphs_displacement_counts_by_its_coverage() {
    // In full: the graph's own node, and nothing of the layers.
    let (s, from) = displacement(1., Some(0.2));
    assert_eq!((from, s.flat.nodes.len()), (0, 2));
    // A quarter: scaled, and the layers give the other three quarters.
    let (s, from) = displacement(0.25, None);
    assert_eq!(input(&s, from, "Scale"), Some(Expr::scalar(0.25)));
    let (s, from) = displacement(0.25, Some(0.2));
    assert!(s.flat.is_linked(from, "Vector1") && s.flat.is_linked(from, "Vector2"));
    let layers = (s.flat.nodes.iter())
        .rposition(|n| n.cycles == "displacement")
        .unwrap();
    let height = input(&s, layers, "Height").unwrap().constant().unwrap()[0];
    assert!((height - 0.15).abs() < 1e-9, "{height}");
}

#[test]
fn a_graph_that_moves_nothing_leaves_displacement_to_the_layers() {
    let mut flat = FlatGraph::default();
    add(&mut flat, "output");
    let s = GraphStack::alone(flat, Vec::new(), Expr::scalar(0.5))
        .over_displacement(Some(&Expr::scalar(0.2)));
    assert_eq!(s.flat.feeding("Displacement"), None);
}
