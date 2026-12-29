//! A mesh packed while the app is idle (items/idle_packer.rs) keeps its
//! point dots and UV seam strokes: drawing them again neither opens the mesh
//! nor makes a new generation, which would start the view's progressive
//! antialiasing over.
use crate::gpu_scene::Resident;
use glam::{DMat4, DVec3};
use operandi_core::{Command, Editor, Item, radial};
use std::collections::BTreeSet;

/// An editor with one item: a sphere of 2,048 polygons, big enough to pack.
fn sphere() -> Editor {
    let mut editor = Editor::default();
    editor.dispatch(Command::NewMesh).unwrap();
    let parameters = radial::RadialParameters {
        radius: DVec3::ONE,
        sides: 64,
        segments: 32,
    };
    let mesh = radial::globe_geometry(DVec3::ZERO, parameters).unwrap();
    editor.scene.active_mut().unwrap().mesh = mesh.into();
    editor
}

/// The generations of `item`'s point dots and UV seams.
fn generations(resident: &mut Resident, item: &Item) -> [u64; 2] {
    let dots = resident.dots(
        item,
        DMat4::IDENTITY,
        false,
        true,
        false,
        &[],
        &BTreeSet::new(),
        [3., 4.],
        false,
        &|| None,
        None,
    );
    let seams = resident.seams(item, DMat4::IDENTITY, false);
    [dots.1, seams.1]
}

#[test]
fn a_mesh_packed_while_idle_keeps_its_dots_and_seams() {
    let mut editor = sphere();
    let mut resident = Resident::default();
    let built = generations(&mut resident, editor.scene.active().unwrap());

    let job = editor.scene.active().unwrap().mesh.pack_job().unwrap();
    assert!(job.run());
    editor.shed_open_copies();
    let item = editor.scene.active().unwrap();
    assert!(item.mesh.is_packed());

    assert_eq!(generations(&mut resident, item), built);
    assert!(item.mesh.is_packed(), "drawing them opened the mesh");

    // An edit still shows.
    editor.scene.active_mut().unwrap().mesh.vertices[0] += DVec3::X;
    let edited = generations(&mut resident, editor.scene.active().unwrap());
    assert!(edited[0] != built[0] && edited[1] != built[1]);
}
