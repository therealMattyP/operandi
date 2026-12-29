//! Node graph 4.9: a mesh node's Mesh Stack unfolded on a Schematic page
//! (spec NG-465). Unfolding and folding are a layout flag of the page,
//! one undo step each, saved with the scene; the stack doesn't change.
use operandi_core::rigging::schematic_unfold;
use operandi_core::*;
use serde_json::Value;

const CUBE: &str = "prim.cube.item";

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("headless")
}

fn ok(e: &mut Editor, text: &str) {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"));
}

fn refused(e: &mut Editor, text: &str) -> String {
    match line(e, text) {
        Err(err) => err.to_string(),
        Ok(_) => panic!("{text} should be refused"),
    }
}

/// Two meshes, the first with a stack step, on a page; the editor, both
/// ids and the page's id.
fn scene() -> (Editor, u64, u64, u64) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let a = e.scene.items[0].id;
    e.dispatch(Command::MeshOpCreate(CUBE.into())).unwrap();
    e.scene.new_mesh().unwrap();
    let b = e.scene.items.iter().map(|i| i.id).max().unwrap();
    ok(
        &mut e,
        &format!("operandi.rig.workspaceAdd name:Main place:{{item:{a}@0/0,item:{b}@400/0}}"),
    );
    let ws = e.scene.animation.rig.workspaces.last().unwrap().id;
    (e, a, b, ws)
}

fn open(e: &Editor, ws: u64) -> Vec<String> {
    schematic_unfold::unfolded(&e.scene, ws)
        .into_iter()
        .collect()
}

#[test]
fn ng465_unfold_and_fold_are_one_undo_step_each() {
    let (mut e, a, _, ws) = scene();
    let stack = e.scene.item(a).unwrap().mesh_stack.clone();
    ok(
        &mut e,
        &format!("operandi.graph.unfold workspace:{ws} nodes:item:{a}"),
    );
    assert_eq!(open(&e, ws), [format!("item:{a}")]);
    assert_eq!(
        e.scene.item(a).unwrap().mesh_stack,
        stack,
        "the stack stays as it was"
    );
    ok(
        &mut e,
        &format!("operandi.graph.unfold workspace:{ws} nodes:item:{a}"),
    );
    assert!(open(&e, ws).is_empty(), "toggle folds it back");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(open(&e, ws), [format!("item:{a}")]);
    e.dispatch(Command::Undo).unwrap();
    assert!(open(&e, ws).is_empty());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(open(&e, ws), [format!("item:{a}")]);
}

#[test]
fn ng465_only_a_mesh_with_a_stack_unfolds() {
    let (mut e, _, b, ws) = scene();
    let err = refused(
        &mut e,
        &format!("operandi.graph.unfold workspace:{ws} nodes:item:{b} on:true"),
    );
    assert!(err.contains("no Mesh Stack"), "{err}");
    // Folding what isn't unfolded changes nothing, and isn't refused.
    ok(
        &mut e,
        &format!("operandi.graph.unfold workspace:{ws} nodes:item:{b} on:false"),
    );
    let err = refused(&mut e, "operandi.graph.unfold workspace:999 nodes:item:1");
    assert!(err.contains("No workspace"), "{err}");
}

#[test]
fn ng465_moving_an_unfolded_node_keeps_it_unfolded() {
    let (mut e, a, _, ws) = scene();
    ok(
        &mut e,
        &format!("operandi.graph.unfold workspace:{ws} nodes:item:{a} on:true"),
    );
    ok(
        &mut e,
        &format!("operandi.rig.schematicPlace workspace:{ws} place:{{item:{a}@80/40}}"),
    );
    assert_eq!(open(&e, ws), [format!("item:{a}")]);
}

#[test]
fn ng465_an_unfolded_stack_is_saved_with_the_scene() {
    let (mut e, a, _, ws) = scene();
    let before = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&before).unwrap_or(Value::Null);
    if !doc.is_null() {
        assert!(
            doc["version"].as_u64().unwrap() < 160,
            "nothing unfolded: older number"
        );
    }
    ok(
        &mut e,
        &format!("operandi.graph.unfold workspace:{ws} nodes:item:{a} on:true"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    if !doc.is_null() {
        assert_eq!(doc["version"], 160);
    }
    let scene = persistence::decode(&bytes).unwrap();
    assert_eq!(scene, e.scene);
    assert_eq!(
        schematic_unfold::unfolded(&scene, ws)
            .into_iter()
            .collect::<Vec<_>>(),
        [format!("item:{a}")]
    );
}
