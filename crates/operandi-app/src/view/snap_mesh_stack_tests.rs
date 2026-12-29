//! #1815: snapping sees what a Mesh Stack makes (a Thicken's back side
//! and walls), not only the Base Mesh, except on the meshes a component
//! tool is editing (`Operandi::snap_scene`).
use crate::*;
use operandi_core::mesh_stack::{MeshOp, MeshStack, OpKind};

/// A unit quad in XZ with a Thicken op of Offset 0.5 m on it, and a second
/// plain mesh after it.
fn thickened() -> (Operandi, u64, u64) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let mut mesh = operandi_core::Mesh::default();
    for (x, z) in [(0., 0.), (0., 1.), (1., 1.), (1., 0.)] {
        mesh.vertices.push(DVec3::new(x, 0., z));
    }
    mesh.faces.push(crate::tests::face(vec![0, 1, 2, 3]));
    let mut kind = OpKind::new("poly.thicken.item").unwrap();
    if let OpKind::Op { values, .. } = &mut kind {
        values["shift"] = serde_json::json!(0.5);
    }
    let item = a.editor.scene.active_mut().unwrap();
    item.mesh = mesh.into();
    item.mesh_stack = Some(MeshStack {
        layout: Default::default(),
        elbows: Vec::new(),
        ops: vec![MeshOp {
            name: None,
            id: 0,
            enabled: true,
            kind,
            selection: Vec::new(),
            falloffs: Vec::new(),
            stash: None,
            unplugged: false,
        }],
        next_id: 1,
    });
    let stacked = item.id;
    a.run(Command::NewMesh);
    let other = a.editor.scene.active().unwrap().id;
    (a, stacked, other)
}

fn points(scene: &operandi_core::Scene, id: u64) -> Vec<DVec3> {
    scene.item(id).unwrap().mesh.vertices.to_vec()
}

#[test]
fn snap_targets_include_a_thickens_new_points() {
    let (mut a, stacked, _) = thickened();
    a.editor.scene.selection.mode = operandi_core::Mode::Item;
    let scene = a.snap_scene(&a.editor.scene).expect("a stack is shown");
    let shown = points(&scene, stacked);
    assert_eq!(shown.len(), 8, "the front and the back of the sheet");
    assert!(
        shown.iter().any(|p| (p.y.abs() - 0.5).abs() < 1e-9),
        "{shown:?}"
    );
    // The shared target list carries them.
    let world = a.snap_service.world(&scene);
    for p in &shown {
        assert!(
            (0..8).any(|v| world.point_of(stacked, v) == Some(*p)),
            "{p} is a target"
        );
    }
}

#[test]
fn a_component_tools_own_mesh_keeps_its_base_points() {
    let (mut a, stacked, other) = thickened();
    a.editor.scene.selection.mode = operandi_core::Mode::Vertex;
    // Editing the other mesh: the thickened one is a full target.
    let scene = a.snap_scene(&a.editor.scene).unwrap();
    assert_eq!(points(&scene, stacked).len(), 8);
    // Editing the thickened mesh itself: its points stay the Base Mesh's,
    // numbered as the tool moves them.
    a.editor.scene.select_item(Some(stacked));
    a.editor.scene.selection.mode = operandi_core::Mode::Vertex;
    let scene = a.snap_scene(&a.editor.scene).unwrap();
    assert_eq!(points(&scene, stacked), points(&a.editor.scene, stacked));
    assert_eq!(scene.selection, a.editor.scene.selection);
    let _ = other;
}

#[test]
fn no_stack_means_the_scene_as_it_is() {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    assert!(a.snap_scene(&a.editor.scene).is_none());
}
