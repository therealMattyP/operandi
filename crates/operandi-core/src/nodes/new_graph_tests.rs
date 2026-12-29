use super::*;
use crate::shader_eval::{Context, Principled};
use crate::shader_tree::{NewLayer, ShaderTreeEdit};
use crate::{Command, Editor};

fn add(e: &mut Editor) -> NodeId {
    let id = e.scene.shader_tree.next_id;
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::NodeMaterial,
        selected: None,
    }))
    .unwrap();
    id
}

fn editor() -> (Editor, NodeId) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = add(&mut e);
    (e, id)
}

fn surface(e: &Editor) -> Principled {
    let item = e.scene.selection.item.unwrap();
    let frames = e.scene.locator_frames(item);
    let ctx = Context {
        item,
        ancestors: &[],
        material: crate::material::DEFAULT_MATERIAL,
        part: None,
        sets: &[],
        locators: &frames,
    };
    e.scene.render_shader_tree().evaluate(&ctx).principled()
}

#[test]
fn a_new_layer_has_a_surface_wired_to_the_output() {
    let (mut e, id) = editor();
    let tree = &e.scene.shader_tree;
    let graph = tree.node_material_graph(id).expect("a graph");
    assert_eq!(graph.material.name, tree.get(id).unwrap().name);
    assert!(graph.unsupported().is_empty(), "{:?}", graph.unsupported());
    let mx = graph.materialx.as_ref().unwrap();
    let doc = mx.document().unwrap();
    assert_eq!(doc.elements.len(), 2);
    let output = doc.element(&mx.material).unwrap();
    assert_eq!(
        output.input("surfaceshader").unwrap().nodename.as_deref(),
        Some(SURFACE)
    );
    // The Schematic reads it: two nodes, one wire.
    let view = crate::materialx::view::graph(&doc, Some(&mx.material)).unwrap();
    assert_eq!((view.nodes.len(), view.links.len()), (2, 1));
    // One undo step for the layer and its graph together.
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.shader_tree.is_default());
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.shader_tree.node_material_graph(id).is_some());
}

#[test]
fn a_new_layer_shades_at_once() {
    let (e, _) = editor();
    let used = surface(&e).node.expect("the graph covers the surface");
    assert_eq!(used.coverage.constant(), Some([1.; 3]));
    let graph = e.scene.shader_tree.node_graphs.get(used.graph).unwrap();
    // The surface node's values reach the renderer as they are written.
    let flat = graph.flatten(&Default::default()).unwrap();
    let (node, _) = flat.feeding("Surface").unwrap();
    assert_eq!(flat.nodes[node].cycles, "principled_bsdf");
    // And the 3D view draws its colour, not the grey stand-in.
    let c = e.scene.shader_tree.node_viewport_colour(&used);
    assert!((c[0] - 0.8).abs() < 1e-6, "{c:?}");
}

/// The values written are the ones OpenPBR gives an input left out, so a
/// new graph looks like a bare surface node.
#[test]
fn the_written_values_are_openpbrs_defaults() {
    let doc = crate::materialx::doc::parse(&starting_text("M")).unwrap();
    let defaults = crate::materialx::stdlib::defaults("open_pbr_surface");
    let numbers = |p: &crate::materialx::doc::Port| {
        crate::materialx::doc::numbers(p.value.as_deref().unwrap()).unwrap()
    };
    let inputs = &doc.element(SURFACE).unwrap().inputs;
    assert_eq!(inputs.len(), 2);
    for p in inputs {
        assert_eq!(numbers(p), numbers(&defaults[&p.name]), "{}", p.name);
    }
}

#[test]
fn each_new_layer_gets_its_own_graph() {
    let (mut e, a) = editor();
    let b = add(&mut e);
    let tree = &e.scene.shader_tree;
    let (ga, gb) = (
        tree.node_material_graph(a).unwrap(),
        tree.node_material_graph(b).unwrap(),
    );
    assert_ne!(ga.id, gb.id);
    assert_ne!(ga.material.name, gb.material.name);
}

#[test]
fn it_survives_save_and_reopen() {
    let (e, id) = editor();
    let bytes = crate::persistence::encode(&e.scene).unwrap();
    let back = crate::persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.shader_tree.node_material_graph(id),
        e.scene.shader_tree.node_material_graph(id)
    );
}

#[test]
fn an_untouched_graph_goes_with_its_last_layer() {
    let (mut e, id) = editor();
    // A second layer sharing it keeps it alive.
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Duplicate(vec![id])))
        .unwrap();
    assert_eq!(e.scene.shader_tree.node_graphs.graphs.len(), 1);
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Remove(vec![id])))
        .unwrap();
    assert_eq!(e.scene.shader_tree.node_graphs.graphs.len(), 1);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    // The only layer: the tree is as it was before the layer was added.
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Remove(vec![id])))
        .unwrap();
    assert!(e.scene.shader_tree.is_default());
    // Undo brings both back.
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.shader_tree.node_material_graph(id).is_some());
}

#[test]
fn an_edited_graph_stays_when_its_layer_goes() {
    let (mut e, id) = editor();
    let tree = &mut e.scene.shader_tree;
    let mx = tree.node_graphs.graphs[0].materialx.as_mut().unwrap();
    let text = mx.text.replace("0.3", "0.6");
    *mx = crate::node_graph::MaterialXGraph::new(&mx.material, mx.folder.as_ref(), text);
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Remove(vec![id])))
        .unwrap();
    assert_eq!(e.scene.shader_tree.node_graphs.graphs.len(), 1);
}
