//! Convert to Mesh for instances (instance-to-mesh spec IM-01..IM-15).
//! Acceptance criteria:
//!
//! 1. The instance becomes an independent mesh: same geometry, same world
//!    matrix, same name, parent, place among siblings and visibility; its
//!    own mesh edits no longer reach the source (IM-03..06).
//! 2. The source and its other instances are untouched; converting one of
//!    several leaves the rest linked (IM-09).
//! 3. Several instances convert at once; non-instances are left alone; the
//!    converted items end the selection (IM-10, IM-11).
//! 4. Works with a component mode on and keeps the mode (IM-12).
//! 5. Refused, scene unchanged, when no selected item is an instance (IM-14).
//! 6. One undo step: Undo restores the instance and the selection.
use glam::DVec3;
use operandi_core::*;

struct Fixture {
    e: Editor,
    s: u64,
    i1: u64,
    i2: u64,
    plain: u64,
}

fn mesh(e: &mut Editor, at: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.selection.item.unwrap();
    e.scene.item_mut(id).unwrap().mesh = Mesh::box_mesh(at, DVec3::ONE, 0).unwrap().into();
    id
}

fn fixture() -> Fixture {
    let mut e = Editor::default();
    let s = mesh(&mut e, DVec3::ZERO);
    let (i1, i2, plain) = (
        mesh(&mut e, DVec3::ZERO),
        mesh(&mut e, DVec3::ZERO),
        mesh(&mut e, DVec3::ZERO),
    );
    for id in [i1, i2] {
        e.scene.item_mut(id).unwrap().instance_of = Some(s);
    }
    e.scene.sync_instances(None);
    Fixture {
        e,
        s,
        i1,
        i2,
        plain,
    }
}

/// Picks `ids` in that order (the last is the primary item).
fn select(e: &mut Editor, ids: &[u64]) {
    let mut order = ids.to_vec();
    order.rotate_right(1);
    e.dispatch(Command::SelectItems(order)).unwrap();
}

fn run(e: &mut Editor, line: &str) -> Result<()> {
    command_line::run_line(e, line)
        .expect("headless")
        .map(|_| ())
}

#[test]
fn the_instance_becomes_an_independent_mesh() {
    let mut f = fixture();
    let (name, world) = {
        let i = f.e.scene.item(f.i1).unwrap();
        (i.name.clone(), f.e.scene.world_matrix(f.i1).unwrap())
    };
    select(&mut f.e, &[f.i1]);
    run(&mut f.e, "item.instanceToMesh").unwrap();
    let i = f.e.scene.item(f.i1).unwrap();
    assert_eq!(i.instance_of, None);
    assert_eq!(i.name, name);
    assert_eq!(f.e.scene.world_matrix(f.i1).unwrap(), world);
    assert_eq!(
        i.mesh.vertices.len(),
        f.e.scene.item(f.s).unwrap().mesh.vertices.len()
    );
    // Editing it no longer reaches the source or the other instance.
    let source_before = f.e.scene.item(f.s).unwrap().mesh.clone();
    f.e.scene.item_mut(f.i1).unwrap().mesh =
        Mesh::box_mesh(DVec3::X, DVec3::ONE, 0).unwrap().into();
    f.e.scene.sync_instances(None);
    assert!(MeshSlot::same(
        &f.e.scene.item(f.s).unwrap().mesh,
        &source_before
    ));
    assert!(MeshSlot::same(
        &f.e.scene.item(f.i2).unwrap().mesh,
        &source_before
    ));
}

#[test]
fn the_source_and_other_instances_stay_linked() {
    let mut f = fixture();
    select(&mut f.e, &[f.i1]);
    run(&mut f.e, "item.instanceToMesh").unwrap();
    assert_eq!(f.e.scene.instance_source(f.i2), Some(f.s));
    assert_eq!(f.e.scene.item(f.s).unwrap().instance_of, None);
}

#[test]
fn several_convert_others_stay_and_converted_end_the_selection() {
    let mut f = fixture();
    select(&mut f.e, &[f.i1, f.plain, f.i2]);
    run(&mut f.e, "item.instanceToMesh").unwrap();
    assert_eq!(f.e.scene.item(f.i1).unwrap().instance_of, None);
    assert_eq!(f.e.scene.item(f.i2).unwrap().instance_of, None);
    assert_eq!(f.e.scene.picked_items(), vec![f.plain, f.i1, f.i2]);
    select(&mut f.e, &[f.i1, f.plain]);
    assert!(
        run(&mut f.e, "item.instanceToMesh").is_err(),
        "nothing left to convert"
    );
    assert_eq!(f.e.scene.picked_items(), vec![f.i1, f.plain]);
}

#[test]
fn works_in_a_component_mode_and_keeps_it() {
    let mut f = fixture();
    f.e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    select(&mut f.e, &[f.i1]);
    run(&mut f.e, "item.instanceToMesh").unwrap();
    assert_eq!(f.e.scene.item(f.i1).unwrap().instance_of, None);
    assert_eq!(f.e.scene.selection.mode, Mode::Polygon);
}

#[test]
fn nothing_to_convert_is_refused() {
    let mut f = fixture();
    let steps = f.e.history.undo.len();
    for pick in [vec![f.s], vec![f.plain], vec![]] {
        if pick.is_empty() {
            f.e.dispatch(Command::SelectItem(None)).unwrap();
        } else {
            select(&mut f.e, &pick);
        }
        assert!(!instance_to_mesh::can_convert(&f.e.scene));
        assert!(run(&mut f.e, "item.instanceToMesh").is_err());
    }
    assert_eq!(f.e.history.undo.len(), steps);
}

#[test]
fn one_undo_step_restores_the_instance_and_selection() {
    let mut f = fixture();
    select(&mut f.e, &[f.i1, f.plain]);
    let steps = f.e.history.undo.len();
    run(&mut f.e, "item.instanceToMesh").unwrap();
    assert_eq!(f.e.history.undo.len(), steps + 1);
    f.e.dispatch(Command::Undo).unwrap();
    assert_eq!(f.e.scene.instance_source(f.i1), Some(f.s));
    assert_eq!(f.e.scene.picked_items(), vec![f.i1, f.plain]);
    f.e.dispatch(Command::Redo).unwrap();
    assert_eq!(f.e.scene.item(f.i1).unwrap().instance_of, None);
}
