//! Node graph 4.5 (#1407): the Stash step (`operandi.stash.meshop`, spec
//! NG-288a). It stores the mesh coming into it when Stash is pressed and
//! passes that copy on, so the steps below can change without the steps
//! above it recomputing; Clear passes the live mesh again.
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_stash::{STASH_ID, STASHED_NOTE};
use operandi_core::*;

const CUBE: &str = "prim.cube.item";
const TRIANGULATE: &str = "pmodel.triangulate.item";

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("headless")
}

/// A mesh with `types` added bottom to top; its id and the steps' ids.
fn stack(types: &[&str]) -> (Editor, u64, Vec<u64>) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items[0].id;
    for t in types {
        e.dispatch(Command::MeshOpCreate((*t).into())).unwrap();
    }
    let ops = e.scene.items[0]
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops
        .iter()
        .map(|o| o.id)
        .collect();
    (e, id, ops)
}

/// The stack's result as it is now.
fn result(e: &Editor, id: u64) -> mesh_stack::Evaluated {
    e.mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .expect("a result")
}

/// Makes the cube at `op` `size` wide.
fn resize(e: &mut Editor, id: u64, op: u64, size: f64) {
    let mut values = serde_json::Map::new();
    values.insert("sizeX".into(), size.into());
    e.dispatch(Command::MeshOpSet {
        op: OpRef { item: id, op },
        values,
    })
    .unwrap();
}

fn width(m: &Mesh) -> f64 {
    let xs = m.vertices.iter().map(|v| v.x);
    xs.clone().fold(f64::MIN, f64::max) - xs.fold(f64::MAX, f64::min)
}

fn stash(e: &mut Editor, id: u64, op: u64, extra: &str) {
    line(e, &format!("deformer.stash deformer:op:{id}:{op}{extra}")).unwrap();
}

#[test]
fn ng288a_a_stash_step_passes_its_stored_mesh_on_until_cleared() {
    let (mut e, id, ops) = stack(&[CUBE, STASH_ID]);
    let before = width(&result(&e, id).mesh);
    stash(&mut e, id, ops[1], "");
    resize(&mut e, id, ops[0], before * 2.);
    let r = result(&e, id);
    assert!((width(&r.mesh) - before).abs() < 1e-9, "the stored cube");
    assert!(matches!(&r.statuses[1], mesh_stack::OpStatus::Noted(n) if n[0].text == STASHED_NOTE));
    // Update Stash takes the mesh coming in now.
    stash(&mut e, id, ops[1], "");
    assert!((width(&result(&e, id).mesh) - before * 2.).abs() < 1e-9);
    // Clear: the live mesh again.
    resize(&mut e, id, ops[0], before * 3.);
    stash(&mut e, id, ops[1], " clear:true");
    assert!((width(&result(&e, id).mesh) - before * 3.).abs() < 1e-9);
}

#[test]
fn ng288a_the_steps_above_a_stash_dont_recompute_when_a_step_below_changes() {
    let (mut e, id, ops) = stack(&[CUBE, STASH_ID, TRIANGULATE]);
    stash(&mut e, id, ops[1], "");
    let top = result(&e, id).mesh;
    let runs = e.mesh_stack.op_runs();
    resize(&mut e, id, ops[0], 7.);
    let again = result(&e, id).mesh;
    assert_eq!(e.mesh_stack.op_runs() - runs, 1, "only the cube runs again");
    assert!(Shared::same(&top, &again), "Triangulate's result is reused");
}

#[test]
fn ng288a_turned_off_it_passes_the_live_mesh_and_keeps_what_it_stored() {
    let (mut e, id, ops) = stack(&[CUBE, STASH_ID]);
    let before = width(&result(&e, id).mesh);
    stash(&mut e, id, ops[1], "");
    resize(&mut e, id, ops[0], before * 2.);
    line(
        &mut e,
        &format!("deformer.enable deformer:op:{id}:{} enable:false", ops[1]),
    )
    .unwrap();
    assert!((width(&result(&e, id).mesh) - before * 2.).abs() < 1e-9);
    line(
        &mut e,
        &format!("deformer.enable deformer:op:{id}:{} enable:true", ops[1]),
    )
    .unwrap();
    assert!((width(&result(&e, id).mesh) - before).abs() < 1e-9);
}

#[test]
fn ng288a_stash_is_one_undo_step_and_only_for_stash_steps() {
    let (mut e, id, ops) = stack(&[CUBE, STASH_ID]);
    let before = e.scene.clone();
    stash(&mut e, id, ops[1], "");
    assert!(
        e.scene.items[0].mesh_stack.as_ref().unwrap().ops[1]
            .stash
            .is_some()
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    let err = line(
        &mut e,
        &format!("deformer.stash deformer:op:{id}:{}", ops[0]),
    )
    .unwrap_err();
    assert_eq!(err.to_string(), "Only a Stash step can stash a mesh");
}

#[test]
fn ng288a_the_stored_mesh_is_saved_with_the_scene() {
    let (mut e, id, ops) = stack(&[CUBE, STASH_ID]);
    let before = width(&result(&e, id).mesh);
    stash(&mut e, id, ops[1], "");
    resize(&mut e, id, ops[0], before * 2.);
    let bytes = persistence::encode(&e.scene).unwrap();
    let scene = persistence::decode(&bytes).unwrap();
    let mut reopened = Editor {
        scene,
        ..Default::default()
    };
    assert_eq!(reopened.scene, e.scene);
    assert!((width(&result(&reopened, id).mesh) - before).abs() < 1e-9);
    // Clearing it saves without it.
    stash(&mut reopened, id, ops[1], " clear:true");
    let bytes = persistence::encode(&reopened.scene).unwrap();
    assert!(
        persistence::decode(&bytes).unwrap().items[0]
            .mesh_stack
            .as_ref()
            .unwrap()
            .ops[1]
            .stash
            .is_none()
    );
}
