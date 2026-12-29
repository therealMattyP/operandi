//! Create panel Edit group: Cut, Copy, Paste, Paste Tool (CLP/PST).
use glam::DVec3;
use operandi_core::*;
use std::sync::Arc;

fn cube_editor() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    e.synchronize_identities().unwrap();
    e.history.undo.clear();
    e
}
fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

#[test]
fn copy_then_paste_adds_a_selected_copy_in_place_as_one_step() {
    let mut e = cube_editor();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![0].into();
    let undo = e.history.undo.len();
    e.copy_selection().unwrap();
    assert_eq!(e.history.undo.len(), undo, "Copy isn't an undo step");
    e.dispatch(Command::PasteSelection).unwrap();
    let m = mesh(&e);
    assert_eq!((m.vertices.len(), m.faces.len()), (12, 7), "not welded");
    assert_eq!(e.scene.selection.faces, vec![6]);
    let copy: Vec<DVec3> = m.faces[6]
        .vertices
        .iter()
        .map(|&v| m.vertices[v as usize])
        .collect();
    let original: Vec<DVec3> = m.faces[0]
        .vertices
        .iter()
        .map(|&v| m.vertices[v as usize])
        .collect();
    assert_eq!(copy, original);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e).faces.len(), 6);
}

#[test]
fn cut_polygon_keeps_shared_points_and_undo_brings_it_back() {
    let mut e = cube_editor();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![2].into();
    e.dispatch(Command::CutSelection).unwrap();
    assert_eq!((mesh(&e).vertices.len(), mesh(&e).faces.len()), (8, 5));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e).faces.len(), 6);
    // Paste with the cut piece puts it back where it was.
    e.dispatch(Command::Redo).unwrap();
    e.dispatch(Command::PasteSelection).unwrap();
    assert_eq!(mesh(&e).faces.len(), 6);
}

#[test]
fn cut_vertex_takes_the_corner_and_edges_paste_as_lines() {
    let mut e = cube_editor();
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = vec![0].into();
    e.dispatch(Command::CutSelection).unwrap();
    let m = mesh(&e);
    assert_eq!(m.vertices.len(), 7);
    assert_eq!(m.faces.iter().filter(|f| f.vertices.len() == 3).count(), 3);
    // Pasted vertices are loose points, selected.
    e.dispatch(Command::PasteSelection).unwrap();
    assert_eq!(mesh(&e).vertices.len(), 8);
    assert_eq!(e.scene.selection.vertices, vec![7]);

    let mut e = cube_editor();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    let (a, b) = {
        let f = &mesh(&e).faces[0].vertices;
        (f[0].min(f[1]), f[0].max(f[1]))
    };
    e.scene.selection.edges = vec![(a, b)].into();
    e.copy_selection().unwrap();
    e.dispatch(Command::PasteSelection).unwrap();
    let m = mesh(&e);
    assert_eq!(m.faces.len(), 7);
    assert!(m.is_polyline(6));
    assert_eq!(m.faces[6].vertices.len(), 2);
    assert_eq!(e.scene.selection.edges.len(), 1);
}

#[test]
fn paste_keeps_world_position_in_a_moved_mesh() {
    let mut e = cube_editor();
    e.scene.active_mut().unwrap().transform.translation = DVec3::X;
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![0].into();
    e.copy_selection().unwrap();
    // Into a new mesh at the origin.
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::NewMesh).unwrap();
    e.dispatch(Command::PasteSelection).unwrap();
    let m = mesh(&e);
    let x: f64 = m.vertices.iter().map(|v| v.x).sum::<f64>() / m.vertices.len() as f64;
    let centre = cube_editor().scene.active().unwrap().mesh.center(0).x + 1.;
    assert!((x - centre).abs() < 1e-9, "{x} vs {centre}");
}

#[test]
fn paste_with_an_empty_clipboard_is_refused_without_change() {
    let mut e = cube_editor();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    assert!(e.dispatch(Command::PasteSelection).is_err());
    assert_eq!(mesh(&e).faces.len(), 6);
}

/// Nothing selected = everything: Copy takes the whole mesh in every
/// component mode, and Paste selects all of it in that mode.
#[test]
fn copy_with_nothing_selected_takes_the_whole_mesh_in_every_mode() {
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon] {
        let mut e = cube_editor();
        e.dispatch(Command::Mode(mode)).unwrap();
        let undo = e.history.undo.len();
        e.copy_selection().unwrap();
        assert_eq!(
            e.history.undo.len(),
            undo,
            "{mode:?}: Copy isn't an undo step"
        );
        let clip = e.clipboard.as_ref().unwrap();
        assert_eq!(clip.mode, mode);
        assert_eq!(
            clip.mesh,
            *mesh(&e),
            "{mode:?}: the whole cube, polygons too"
        );
        e.dispatch(Command::PasteSelection).unwrap();
        let m = mesh(&e);
        assert_eq!((m.vertices.len(), m.faces.len()), (16, 12), "{mode:?}");
        let sel = &e.scene.selection;
        match mode {
            Mode::Vertex => assert_eq!(sel.vertices.to_vec(), (8..16).collect::<Vec<u32>>()),
            Mode::Edge => {
                assert_eq!(sel.edges.len(), 12, "{mode:?}: the copy's 12 edges");
                assert!(sel.edges.iter().all(|&(a, b)| a >= 8 && b >= 8 && a < b));
            }
            _ => assert_eq!(sel.faces.to_vec(), (6..12).collect::<Vec<u32>>()),
        }
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(mesh(&e).faces.len(), 6, "{mode:?}");
    }
}

#[test]
fn cut_with_nothing_selected_takes_the_whole_mesh_and_paste_puts_it_back() {
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon] {
        let mut e = cube_editor();
        e.dispatch(Command::Mode(mode)).unwrap();
        let cube = mesh(&e).clone();
        e.dispatch(Command::CutSelection).unwrap();
        let m = mesh(&e);
        assert_eq!((m.vertices.len(), m.faces.len()), (0, 0), "{mode:?}");
        assert_eq!(e.clipboard.as_ref().unwrap().mesh, cube, "{mode:?}");
        e.dispatch(Command::PasteSelection).unwrap();
        assert_eq!(*mesh(&e), cube, "{mode:?}: pasted back as it was");
        e.dispatch(Command::Undo).unwrap();
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(*mesh(&e), cube, "{mode:?}: undo brings it back");
    }
}

#[test]
fn copy_or_cut_with_nothing_to_take_is_refused_without_change() {
    // An empty mesh has nothing to copy, even with nothing selected.
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    let undo = e.history.undo.len();
    assert!(e.copy_selection().is_err());
    assert!(e.dispatch(Command::CutSelection).is_err());
    assert!(e.clipboard.is_none());
    assert_eq!(e.history.undo.len(), undo);
    // Item mode: Copy needs a selected item (#1467); Cut of items isn't
    // built.
    let mut e = cube_editor();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    assert!(e.dispatch(Command::CutSelection).is_err());
    assert_eq!(mesh(&e).faces.len(), 6);
    e.scene.selection.item = None;
    e.scene.selection.also.clear();
    assert!(e.copy_selection().is_err());
    assert!(e.clipboard.is_none());
}

/// #1467: Item-mode Copy, then Paste in another open scene, adds the items
/// (same world place, selected), one undo step; the clipboard follows the
/// user between scenes.
#[test]
fn items_copy_into_another_scene() {
    let mut e = cube_editor();
    e.scene.active_mut().unwrap().transform.translation = DVec3::new(2., 0., 0.);
    e.scene.active_mut().unwrap().name = "Copied Cube".into();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    let steps = e.history.undo.len();
    e.copy_selection().unwrap();
    assert_eq!(e.history.undo.len(), steps, "Copy isn't an undo step");
    // Switch to a second, empty scene.
    let mut other = Editor::default();
    e.swap_document_state(&mut other);
    let items_before = e.scene.items.len();
    e.dispatch(Command::PasteSelection).unwrap();
    let pasted = e
        .scene
        .items
        .iter()
        .find(|i| i.name == "Copied Cube")
        .expect("the cube arrived");
    assert_eq!(pasted.mesh.faces.len(), 6);
    let at = e.scene.world_matrix(pasted.id).unwrap().w_axis.truncate();
    assert!((at - DVec3::new(2., 0., 0.)).length() < 1e-9, "{at}");
    assert!(e.scene.selected_items().contains(&pasted.id));
    assert_eq!(e.history.undo.last().unwrap().label, "Paste");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), items_before);
    // The Paste Tool places geometry only.
    e.dispatch(Command::Redo).unwrap();
    assert!(
        e.dispatch(Command::PasteAt(PastePlacement::default()))
            .is_err()
    );
}

#[test]
fn paste_tool_centres_scales_and_biases_in_world_space() {
    let mut e = cube_editor();
    e.scene.active_mut().unwrap().transform.translation = DVec3::new(1., 0., 0.);
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = (0..6).collect();
    e.copy_selection().unwrap();
    e.dispatch(Command::PasteAt(PastePlacement {
        center: DVec3::new(0., 5., 0.),
        size: DVec3::splat(2.),
        bias: DVec3::new(0., 0., 1.),
    }))
    .unwrap();
    let item = e.scene.active().unwrap();
    let world: Vec<DVec3> = item.mesh.vertices[8..]
        .iter()
        .map(|v| e.scene.world_point(item.id, *v))
        .collect();
    let (lo, hi) = world.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), v| (lo.min(*v), hi.max(*v)),
    );
    // PST-Q05 decided: centred on the world Center, not Modo's offset.
    assert!(((lo + hi) / 2. - DVec3::new(0., 5., 1.)).length() < 1e-9);
    assert!((hi - lo - DVec3::splat(2.)).length() < 1e-9);
}

/// Every command runs on a copy of the editor. The clipboards (and a
/// remesh worked out ahead) hold whole meshes, so that copy must share
/// them: after Copy on a 2M-polygon mesh every later command, and every
/// frame of a drag, used to copy the 2M polygons again.
#[test]
fn commands_share_the_clipboards_instead_of_copying_them() {
    let mut e = cube_editor();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![0].into();
    e.dispatch(Command::UvMap(uv_maps::UvMapEdit::New(Some(
        "Texture".into(),
    ))))
    .unwrap();
    e.copy_selection().unwrap();
    e.dispatch(Command::UvMap(uv_maps::UvMapEdit::Copy("Texture".into())))
        .unwrap();
    e.uv_clipboard = Some(Arc::new(uv_ops::UvClipboard {
        rows: Vec::new(),
        source: Some((mesh(&e).clone(), vec![0])),
    }));
    e.remesh_prepared = Some(Arc::new(remesh::RemeshPrepared {
        revision: u64::MAX,
        item: 0,
        op: RemeshOp::Voxel(Default::default()),
        mesh: mesh(&e).clone(),
    }));
    let held = |e: &Editor| {
        (
            e.clipboard.clone().unwrap(),
            e.uv_map_clipboard.clone().unwrap(),
            e.uv_clipboard.clone().unwrap(),
            e.remesh_prepared.clone().unwrap(),
        )
    };
    let before = held(&e);
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.dispatch(Command::Undo).unwrap();
    let after = held(&e);
    assert!(Arc::ptr_eq(&before.0, &after.0), "geometry clipboard");
    assert!(Arc::ptr_eq(&before.1, &after.1), "UV map clipboard");
    assert!(Arc::ptr_eq(&before.2, &after.2), "UV clipboard");
    assert!(Arc::ptr_eq(&before.3, &after.3), "prepared remesh");
}
