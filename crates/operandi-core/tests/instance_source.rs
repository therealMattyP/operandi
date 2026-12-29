//! Change Source of Instance (our own command, agreed 2026-12-21).
//! Acceptance criteria:
//!
//! 1. The selected instances take the last-picked mesh as their source and
//!    show its mesh; their transform, name and parent stay.
//! 2. An instance picked as the new source stands for its own source (no
//!    chains).
//! 3. Plain meshes in the selection are left alone, not converted.
//! 4. Refused, scene unchanged: no instance selected, a source that isn't a
//!    mesh, instances that already have that source.
//! 5. One undo step; redo gives it back.
//! 6. The named form `item:` and `items:` works without a selection.
use glam::DVec3;
use operandi_core::item_list::AddItemKind;
use operandi_core::*;

struct Fixture {
    e: Editor,
    s: u64,
    i1: u64,
    i2: u64,
    plain: u64,
    s2: u64,
    i3: u64,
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
        mesh(&mut e, DVec3::X),
        mesh(&mut e, DVec3::Y),
        mesh(&mut e, DVec3::Z),
    );
    let s2 = mesh(&mut e, DVec3::splat(5.0));
    let i3 = mesh(&mut e, DVec3::splat(9.0));
    for (id, of) in [(i1, s), (i2, s), (i3, s2)] {
        e.scene.item_mut(id).unwrap().instance_of = Some(of);
    }
    e.scene.sync_instances(None);
    Fixture {
        e,
        s,
        i1,
        i2,
        plain,
        s2,
        i3,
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

fn shows(e: &Editor, id: u64, of: u64) -> bool {
    let (a, b) = (e.scene.item(id).unwrap(), e.scene.item(of).unwrap());
    e.scene.instance_source(id) == Some(of) && MeshSlot::same(&a.mesh, &b.mesh)
}

#[test]
fn instances_take_the_last_picked_mesh() {
    let mut f = fixture();
    let name = f.e.scene.item(f.i1).unwrap().name.clone();
    select(&mut f.e, &[f.i1, f.i2, f.s2]);
    run(&mut f.e, "item.instanceSource").unwrap();
    assert!(shows(&f.e, f.i1, f.s2) && shows(&f.e, f.i2, f.s2));
    assert_eq!(f.e.scene.item(f.i1).unwrap().name, name);
    assert_eq!(f.e.scene.instance_source(f.i3), Some(f.s2));
}

#[test]
fn an_instance_as_new_source_means_its_source() {
    let mut f = fixture();
    select(&mut f.e, &[f.i1, f.i3]);
    run(&mut f.e, "item.instanceSource").unwrap();
    assert_eq!(f.e.scene.item(f.i1).unwrap().instance_of, Some(f.s2));
    assert!(shows(&f.e, f.i1, f.s2));
}

#[test]
fn plain_meshes_are_left_alone() {
    let mut f = fixture();
    select(&mut f.e, &[f.i1, f.plain, f.s2]);
    run(&mut f.e, "item.instanceSource").unwrap();
    assert!(shows(&f.e, f.i1, f.s2));
    assert_eq!(f.e.scene.item(f.plain).unwrap().instance_of, None);
}

#[test]
fn refusals_leave_the_scene_alone() {
    let mut f = fixture();
    let before = f.e.scene.clone();
    let marks = f.e.history.undo.len();
    select(&mut f.e, &[f.plain, f.s2]);
    assert!(run(&mut f.e, "item.instanceSource").is_err(), "no instance");
    select(&mut f.e, &[f.i1, f.i2]);
    assert!(run(&mut f.e, "item.instanceSource").is_err(), "same source");
    select(&mut f.e, &[f.s2]);
    assert!(run(&mut f.e, "item.instanceSource").is_err(), "alone");
    f.e.dispatch(Command::AddItem(AddItemKind::Locator))
        .unwrap();
    let locator = f.e.scene.selection.item.unwrap();
    select(&mut f.e, &[f.i1, locator]);
    assert!(run(&mut f.e, "item.instanceSource").is_err(), "not a mesh");
    assert_eq!(
        f.e.history.undo.len(),
        marks + 1,
        "only the locator was added"
    );
    assert_eq!(
        f.e.scene.item(f.i1).unwrap().instance_of,
        before.item(f.i1).unwrap().instance_of
    );
}

#[test]
fn one_undo_step_and_redo() {
    let mut f = fixture();
    select(&mut f.e, &[f.i1, f.i2, f.s2]);
    let steps = f.e.history.undo.len();
    run(&mut f.e, "item.instanceSource").unwrap();
    assert_eq!(f.e.history.undo.len(), steps + 1);
    f.e.dispatch(Command::Undo).unwrap();
    assert!(shows(&f.e, f.i1, f.s) && shows(&f.e, f.i2, f.s));
    f.e.dispatch(Command::Redo).unwrap();
    assert!(shows(&f.e, f.i1, f.s2) && shows(&f.e, f.i2, f.s2));
}

#[test]
fn named_form_needs_no_selection() {
    let mut f = fixture();
    f.e.dispatch(Command::SelectItem(None)).unwrap();
    run(
        &mut f.e,
        &format!("item.instanceSource item:{} items:{},{}", f.s2, f.i1, f.i2),
    )
    .unwrap();
    assert!(shows(&f.e, f.i1, f.s2) && shows(&f.e, f.i2, f.s2));
    assert!(run(&mut f.e, "item.instanceSource item:999 items:2").is_err());
}
