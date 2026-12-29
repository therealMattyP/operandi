use super::*;
use crate::Command;
use crate::Editor;
use crate::shader_tree::{NewLayer, NodeKind, ShaderTree, ShaderTreeEdit};

/// An editor with `materials` named materials, and one of their layers.
fn many(materials: usize) -> (Editor, NodeId) {
    let mut e = Editor::default();
    for m in 0..materials {
        let tag = format!("M{m}");
        e.scene
            .shader_tree
            .ensure_material(&tag, &Default::default())
            .unwrap();
    }
    let id = e.scene.shader_tree.material_for_tag("M3").unwrap();
    (e, id)
}

fn set_red(e: &mut Editor, id: NodeId, red: f64, continuing: bool) {
    let mut node = e.scene.shader_tree.get(id).unwrap().clone();
    let NodeKind::Material(m) = &mut node.kind else {
        panic!("a material")
    };
    m.diffuse_color[0] = red;
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Replace {
        node,
        continuing,
    }))
    .unwrap();
}

fn red(tree: &ShaderTree, id: NodeId) -> f64 {
    let NodeKind::Material(m) = &tree.get(id).unwrap().kind else {
        panic!("a material")
    };
    m.diffuse_color[0]
}

fn own_layers(a: &ShaderTree, b: &ShaderTree) -> Vec<NodeId> {
    a.nodes.not_in(&b.nodes).map(|n| n.id).collect()
}

#[test]
fn a_layer_edit_copies_only_that_layer() {
    let (mut e, id) = many(40);
    let before = e.scene.shader_tree.clone();
    set_red(&mut e, id, 0.25, false);
    assert_eq!(own_layers(&e.scene.shader_tree, &before), [id]);
}

#[test]
fn a_drag_is_one_step_that_undoes_and_redoes() {
    let (mut e, id) = many(40);
    let before = e.scene.shader_tree.clone();
    let steps = e.history.undo.len();
    for n in 1..=5 {
        set_red(&mut e, id, 0.1 * n as f64, true);
    }
    assert_eq!(e.history.undo.len(), steps + 1);
    let after = e.scene.shader_tree.clone();
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.shader_tree == before);
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.shader_tree == after);
    assert_eq!(red(&after, id), 0.5);
}

#[test]
fn an_instance_edit_leaves_unrelated_layers_shared() {
    let (mut e, id) = many(40);
    e.scene.shader_tree.create_instances(&[id]).unwrap();
    let copy = e.scene.shader_tree.instances_of(id)[0];
    let before = e.scene.shader_tree.clone();
    set_red(&mut e, id, 0.3, false);
    assert_eq!(red(&e.scene.shader_tree, copy), 0.3);
    let mut changed = own_layers(&e.scene.shader_tree, &before);
    changed.sort_unstable();
    let mut both = [id, copy];
    both.sort_unstable();
    assert_eq!(changed, both);
}

/// What the index answers must be what a scan answers, after each kind of
/// change to the list.
#[test]
fn look_ups_follow_every_change() {
    fn check(tree: &ShaderTree) {
        // Asked often enough that the later rounds use the index.
        for _ in 0..3 {
            for (i, n) in tree.nodes.iter().enumerate() {
                assert_eq!(tree.nodes.place(n.id), Some(i));
                let scanned: Vec<_> = tree
                    .nodes
                    .iter()
                    .filter(|c| c.parent == Some(n.id))
                    .map(|c| c.id)
                    .collect();
                let asked: Vec<_> = tree.nodes.children(Some(n.id)).map(|c| c.id).collect();
                assert_eq!(asked, scanned);
            }
            assert_eq!(tree.nodes.place(NodeId::MAX), None);
        }
        assert!(tree.nodes.index.get().is_some(), "the index was tried");
    }
    let (e, id) = many(20);
    let mut tree = (*e.scene.shader_tree).clone();
    check(&tree);
    let copy = tree.clone();
    let group = tree.get(id).unwrap().parent;
    let added = tree.add(NewLayer::Constant, group).unwrap();
    check(&tree);
    let at = tree.nodes.place(added).unwrap();
    let moved = tree.nodes.remove(at);
    check(&tree);
    tree.nodes.insert(0, moved);
    check(&tree);
    tree.nodes[0].parent = None;
    check(&tree);
    let mut node = tree.nodes[0].clone();
    node.parent = group;
    tree.nodes.replace_in_place(0, node);
    check(&tree);
    tree.nodes
        .change_where(|n| n.id == added, |n| n.parent = None);
    check(&tree);
    tree.nodes.retain(|n| n.id != added);
    check(&tree);
    check(&copy);
    assert!(tree.nodes == copy.nodes, "back where it started");
}

#[test]
fn files_see_a_plain_list() {
    let (e, _) = many(5);
    let nodes = &e.scene.shader_tree.nodes;
    let plain: Vec<Node> = nodes.iter().cloned().collect();
    let text = serde_json::to_string(nodes).unwrap();
    assert_eq!(text, serde_json::to_string(&plain).unwrap());
    let back: LayerList = serde_json::from_str(&text).unwrap();
    assert!(back == *nodes);
}
