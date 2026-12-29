use super::*;
use crate::shader_tree::NewLayer;
use crate::{Editor, Scene};

fn edit(e: &mut Editor, edit: ShaderTreeEdit) -> Result<()> {
    e.dispatch(Command::ShaderTree(edit))
}

fn unique(e: &mut Editor, layer: NodeId) -> Result<()> {
    crate::command_line::run_line(e, &format!("{NAME} layer:{layer}"))
        .expect("a headless command")
        .map(|_| ())
}

/// Two Node Material layers sharing one imported graph with a Tint.
fn shared() -> (Editor, NodeId, NodeId) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let text = include_str!("../../../../fixtures/node-graphs/noise_ramp.json");
    let first = e.scene.shader_tree.next_id;
    edit(
        &mut e,
        ShaderTreeEdit::ImportNodeGraphs {
            graphs: crate::node_graph::import(text, None).unwrap(),
            images: vec![],
            selected: None,
        },
    )
    .unwrap();
    let copy = e.scene.shader_tree.next_id;
    edit(&mut e, ShaderTreeEdit::Duplicate(vec![first])).unwrap();
    assert_eq!(graph(&e, first), graph(&e, copy));
    (e, first, copy)
}

fn graph(e: &Editor, layer: NodeId) -> u64 {
    e.scene.shader_tree.node_material_graph(layer).unwrap().id
}

fn set_roughness(e: &mut Editor, graph: u64, value: f64) -> Result<()> {
    edit(
        e,
        ShaderTreeEdit::SetNodeGraphDefault {
            graph,
            input: "Roughness".into(),
            value: vec![value],
            continuing: false,
        },
    )
}

fn roughness(scene: &Scene, layer: NodeId) -> Vec<f64> {
    let g = scene.shader_tree.node_material_graph(layer).unwrap();
    g.exposed("Roughness").unwrap().default_value()
}

/// A Material Group holding a layer that shares `layer`'s graph, locked in
/// the Library. Returns the layer inside it.
fn lock_a_sharer(e: &mut Editor, layer: NodeId) -> NodeId {
    let group = e.scene.shader_tree.next_id;
    edit(
        e,
        ShaderTreeEdit::Add {
            layer: NewLayer::Group,
            selected: None,
        },
    )
    .unwrap();
    let inside = e.scene.shader_tree.next_id;
    edit(e, ShaderTreeEdit::Duplicate(vec![layer])).unwrap();
    let drop = crate::shader_tree::Drop {
        parent: Some(group),
        index: 0,
    };
    let ids = vec![inside];
    edit(e, ShaderTreeEdit::Move { ids, drop }).unwrap();
    edit(e, ShaderTreeEdit::ToLibrary(vec![group])).unwrap();
    let node = group;
    edit(e, ShaderTreeEdit::SetLocked { node, locked: true }).unwrap();
    assert!(e.scene.shader_tree.is_locked(inside));
    inside
}

#[test]
fn the_copy_can_be_edited_without_touching_the_other_layer() {
    let (mut e, a, b) = shared();
    let before = roughness(&e.scene, a);
    assert_eq!(e.scene.shader_tree.node_graph_sharers(b), [a]);
    unique(&mut e, b).unwrap();
    assert_eq!(e.history.undo.last().unwrap().label, "Make Unique");
    assert_ne!(graph(&e, a), graph(&e, b));
    // Nothing looks different yet, and the two names can be told apart.
    let tree = &e.scene.shader_tree;
    let (ga, gb) = (
        tree.node_material_graph(a).unwrap(),
        tree.node_material_graph(b).unwrap(),
    );
    assert_eq!(ga.material.nodes, gb.material.nodes);
    assert_ne!(ga.material.name, gb.material.name);
    let own = graph(&e, b);
    set_roughness(&mut e, own, 0.05).unwrap();
    assert_eq!(roughness(&e.scene, b), [0.05]);
    assert_eq!(roughness(&e.scene, a), before);
}

#[test]
fn it_undoes_redoes_and_survives_save_and_reopen() {
    let (mut e, a, b) = shared();
    let before = e.scene.clone();
    unique(&mut e, b).unwrap();
    let after = e.scene.clone();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, after);
    let bytes = crate::persistence::encode(&e.scene).unwrap();
    let back = crate::persistence::decode(&bytes).unwrap();
    assert_eq!(back.shader_tree.node_graphs, after.shader_tree.node_graphs);
    assert!(back.shader_tree.node_graph_sharers(a).is_empty());
}

#[test]
fn the_layer_keeps_its_own_values() {
    let (mut e, _, b) = shared();
    let mut node = e.scene.shader_tree.get(b).unwrap().clone();
    if let NodeKind::NodeMaterial(m) = &mut node.kind {
        m.overrides.insert("Roughness".into(), vec![0.9]);
    }
    let continuing = false;
    edit(&mut e, ShaderTreeEdit::Replace { node, continuing }).unwrap();
    unique(&mut e, b).unwrap();
    let NodeKind::NodeMaterial(m) = &e.scene.shader_tree.get(b).unwrap().kind else {
        panic!("still a Node Material")
    };
    assert_eq!(m.overrides["Roughness"], [0.9]);
}

#[test]
fn what_cannot_be_made_unique_says_why_and_changes_nothing() {
    let (mut e, a, b) = shared();
    unique(&mut e, b).unwrap();
    let material = e
        .scene
        .shader_tree
        .nodes
        .iter()
        .find(|n| matches!(n.kind, NodeKind::Material(_)))
        .unwrap()
        .id;
    let before = e.scene.clone();
    let steps = e.history.undo.len();
    for (layer, why) in [
        (a, "already has a graph of its own"),
        (b, "already has a graph of its own"),
        (material, "isn't a Node Material layer"),
        (9999, "Missing shader tree layer"),
    ] {
        let err = unique(&mut e, layer).unwrap_err();
        assert!(err.contains(why), "{err}");
    }
    assert!(
        crate::command_line::run_line(&mut e, NAME)
            .unwrap()
            .is_err()
    );
    assert_eq!(e.scene, before);
    assert_eq!(e.history.undo.len(), steps);
}

#[test]
fn a_locked_library_material_keeps_its_graph() {
    let (mut e, a, b) = shared();
    let inside = lock_a_sharer(&mut e, a);
    let look = roughness(&e.scene, inside);
    let before = e.scene.clone();
    let graph_id = graph(&e, a);
    let err = set_roughness(&mut e, graph_id, 0.05).unwrap_err();
    assert!(
        err.contains("Make Unique") && err.contains("locked"),
        "{err}"
    );
    assert_eq!(e.scene, before);
    // The locked layer itself can't be split off either.
    assert!(unique(&mut e, inside).is_err());
    // A layer with its own copy edits freely, and the locked one keeps its look.
    unique(&mut e, b).unwrap();
    let own = graph(&e, b);
    set_roughness(&mut e, own, 0.05).unwrap();
    assert_eq!(roughness(&e.scene, inside), look);
}
