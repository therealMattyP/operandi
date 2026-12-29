//! Mesh Instances of an item with a Mesh Stack (instance_stacks.rs; AI
//! skills testing 2026-12-24: instances showed the source's Base Mesh).
//! Acceptance criteria:
//!
//! 1. An instance shows its source's result, in renders and the viewport,
//!    sharing its storage, and follows later edits to the stack.
//! 2. An instance made after the stack carries no copy of it (Duplicate
//!    tools and the Item menu's Instance).
//! 3. A Mesh Operation that reads the instance gets the result too; one on
//!    the source itself doesn't loop.
//! 4. Convert to Mesh, and deleting the source, keep what it shows.
//! 5. Edit Base Mesh shows the Base Mesh on the source and its instances.
use crate::mesh_stack_tools::{add, cube, with_base};
use glam::DVec3;
use operandi_core::evaluate::Purpose;
use operandi_core::*;
use serde_json::json;

/// A cube with a Subdivide step (24 polygons), and an instance of it.
fn scene() -> (Editor, u64, u64) {
    let (mut e, source) = with_base(cube());
    add(&mut e, source, "subdivide.tool.item", json!({}));
    let instance = instance_of(&mut e, source);
    (e, source, instance)
}

fn instance_of(e: &mut Editor, source: u64) -> u64 {
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::SelectItem(Some(source))).unwrap();
    e.dispatch(Command::InstanceItems).unwrap();
    let id = e.scene.selection.item.unwrap();
    assert_eq!(e.scene.item(id).unwrap().instance_of, Some(source));
    id
}

fn faces(e: &Editor, id: u64, purpose: Purpose) -> usize {
    e.evaluated(purpose).item(id).unwrap().mesh.faces.len()
}

#[test]
fn an_instance_shows_its_sources_result() {
    let (mut e, source, instance) = scene();
    assert!(e.scene.item(instance).unwrap().mesh_stack.is_none());
    let shown = e.evaluated(Purpose::Final).into_owned();
    let mesh = |id| &shown.item(id).unwrap().mesh;
    assert_eq!(mesh(source).faces.len(), 24);
    assert!(MeshSlot::same(mesh(source), mesh(instance)), "one mesh");
    // The viewport's copy, once the result is in.
    let display = Purpose::Display { base_edit: None };
    assert_eq!(faces(&e, instance, display), 24);
    // A later step on the source reaches it.
    add(&mut e, source, "subdivide.tool.item", json!({}));
    assert_eq!(faces(&e, instance, Purpose::Final), 96);
    let editing = Purpose::Display {
        base_edit: Some(source),
    };
    assert_eq!(faces(&e, instance, editing), 6);
}

#[test]
fn a_mesh_operation_reads_the_instances_result() {
    let (mut e, source, instance) = scene();
    e.scene.new_mesh().unwrap();
    let reader = e.scene.items.last().unwrap().id;
    add(
        &mut e,
        reader,
        "pmodel.meshmerge",
        json!({"sources": [instance]}),
    );
    assert_eq!(faces(&e, reader, Purpose::Final), 24);
    // The source reading its own instance would loop: it reads the Base
    // Mesh, as it did.
    add(
        &mut e,
        source,
        "pmodel.meshmerge",
        json!({"sources": [instance]}),
    );
    assert_eq!(faces(&e, source, Purpose::Final), 24 + 6);
}

#[test]
fn it_keeps_its_look_when_it_stops_being_an_instance() {
    let (mut e, source, first) = scene();
    let second = instance_of(&mut e, source);
    e.dispatch(Command::SelectItem(Some(first))).unwrap();
    command_line::run_line(&mut e, "item.instanceToMesh")
        .expect("headless")
        .unwrap();
    assert_eq!(e.scene.item(first).unwrap().instance_of, None);
    assert_eq!(faces(&e, first, Purpose::Final), 24);
    // Its stack is its own now.
    add(&mut e, first, "subdivide.tool.item", json!({}));
    assert_eq!(faces(&e, first, Purpose::Final), 96);
    assert_eq!(faces(&e, second, Purpose::Final), 24);

    let third = instance_of(&mut e, source);
    e.dispatch(Command::SelectItem(Some(source))).unwrap();
    e.dispatch(Command::DeleteItem).unwrap();
    assert!(e.scene.item(source).is_none());
    for id in [second, third] {
        assert_eq!(faces(&e, id, Purpose::Final), 24);
    }
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.item(second).unwrap().instance_of, Some(source));
    assert!(e.scene.item(second).unwrap().mesh_stack.is_none());
}

#[test]
fn places_stay_with_each_instance() {
    let (mut e, _, instance) = scene();
    e.scene.item_mut(instance).unwrap().transform.translation = DVec3::new(4., 0., 0.);
    let shown = e.evaluated(Purpose::Final).into_owned();
    let world = shown.world_matrix(instance).unwrap();
    assert_eq!(world.transform_point3(DVec3::ZERO), DVec3::new(4., 0., 0.));
}
