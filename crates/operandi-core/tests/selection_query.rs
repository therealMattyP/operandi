//! `operandi.selection.query` (UIC-163): what scripts and kits read as the
//! selection is what the person sees selected.
use operandi_core::kit_commands::answer_line;
use operandi_core::mesh_stack_editor::OpRow;
use operandi_core::{Command, Component, Editor, Mode};
use serde_json::{Value, json};

fn read(e: &Editor, line: &str) -> Value {
    let text = answer_line(e, line).expect("a query").expect("an answer");
    serde_json::from_str(&text).unwrap()
}

fn triangle(e: &mut Editor) -> u64 {
    operandi_core::command_line::run_line(e, "mesh.new")
        .unwrap()
        .unwrap();
    e.set_mesh_data(
        None,
        vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        Some(vec![vec![0, 1, 2]]),
    )
    .unwrap();
    e.scene.selection.item.unwrap()
}

#[test]
fn an_empty_scene_has_nothing_selected() {
    let mut e = Editor::default();
    e.scene.items.clear();
    e.scene.selection = Default::default();
    let s = read(&e, "operandi.selection.query");
    assert_eq!(s["item"], Value::Null);
    assert_eq!(s["items"], json!([]));
    assert_eq!(s["vertices"], json!([]));
    assert_eq!(s["meshes"], json!([]));
    assert_eq!(s["on_stack"], Value::Null);
}

#[test]
fn every_mode_and_every_active_mesh_is_read_and_nothing_changes() {
    let mut e = Editor::default();
    let first = triangle(&mut e);
    let second = triangle(&mut e);
    e.scene.selection.item = Some(first);
    e.scene.selection.also = vec![second].into();
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.vertices = vec![2, 0].into();
    e.scene.selection.edges = vec![(0, 1)].into();
    e.scene.selection.others.insert(
        second,
        operandi_core::multi_active::ComponentSelection {
            faces: vec![0].into(),
            ..Default::default()
        },
    );
    let (scene, steps) = (e.scene.clone(), e.history.undo.len());

    let s = read(&e, "operandi.selection.query");
    assert_eq!(s["mode"], "edge");
    assert_eq!(s["tag_mode"], Value::Null);
    assert_eq!(s["item"], json!(first));
    assert_eq!(s["items"], json!([first, second]));
    assert_eq!(s["vertices"], json!([2, 0]), "pick order");
    assert_eq!(s["edges"], json!([[0, 1]]));
    assert_eq!(
        s["meshes"],
        json!([
            {"item": first, "vertices": [2, 0], "edges": [[0, 1]], "faces": []},
            {"item": second, "vertices": [], "edges": [], "faces": [0]},
        ])
    );

    let other = read(&e, &format!("operandi.selection.query item:{second}"));
    assert_eq!(other["item"], json!(second));
    assert_eq!(other["faces"], json!([0]));
    assert_eq!(other["edges"], json!([]));
    assert!(other.get("meshes").is_none());

    assert!(e.scene == scene, "a query changes nothing");
    assert_eq!(e.history.undo.len(), steps);
}

#[test]
fn an_item_that_is_not_there_is_refused() {
    let e = Editor::default();
    let said = answer_line(&e, "operandi.selection.query item:999").unwrap();
    assert_eq!(said, Err("No item 999".into()));
}

/// Picks on a Mesh Stack's result number that result, so they come apart
/// from the mesh's own lists (MSS-30).
#[test]
fn picks_on_a_mesh_stack_say_whose_numbers_they_are() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    e.scene.select_item(Some(id));
    e.dispatch(Command::MeshOpCreate("prim.cube.item".into()))
        .unwrap();
    let op = e.meshop_row.unwrap().op.unwrap();
    e.dispatch(Command::MeshOpSelect(Some(OpRow {
        item: id,
        op: Some(op),
    })))
    .unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.dispatch(Command::Select {
        item: id,
        hit: Component::Polygon(3),
        replace: true,
        remove: false,
    })
    .unwrap();
    let s = read(&e, "operandi.selection.query");
    assert_eq!(s["faces"], json!([]), "the mesh itself is empty");
    assert_eq!(s["on_stack"]["level"], json!(op));
    assert_eq!(s["on_stack"]["faces"], json!([3]));
}
