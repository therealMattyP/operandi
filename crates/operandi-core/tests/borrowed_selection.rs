//! Find's "Convert To" rows (the maintainer, 2026-12-25): a command that
//! doesn't work out its own elements runs on the converted selection, and
//! the user's selection and mode come back.
//!
//! 1. Polygons give their outline; a closed mesh gives every edge.
//! 2. Points and edges give only whole polygons.
//! 3. After the command: the mode and selection from before; one undo puts
//!    the mesh and that selection back; redo agrees.
//! 4. A command that does nothing leaves everything as it was, undo list
//!    included.
//! 5. A mode the user moved to meanwhile is kept.
//! 6. It refuses with a tool open.
use glam::DVec3;
use operandi_core::*;

/// 3×3 quads; polygon 4 is the middle one.
fn grid(mode: Mode) -> Editor {
    let mut m = Mesh {
        vertices: (0..16)
            .map(|i| DVec3::new((i % 4) as f64, (i / 4) as f64, 0.))
            .collect(),
        ..Default::default()
    };
    for r in 0..3 {
        for c in 0..3 {
            let i = r * 4 + c;
            m.faces.push(Face {
                vertices: vec![i, i + 1, i + 5, i + 4],
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = m.into();
    e.synchronize_identities().unwrap();
    e.scene.selection.mode = mode;
    e
}

fn counts(e: &Editor, target: Mode) -> (usize, usize, bool) {
    let c = e.conversion_to(target);
    (c.selected, c.made, c.every_edge)
}

#[test]
fn polygons_give_their_outline_and_points() {
    let mut e = grid(Mode::Polygon);
    assert_eq!(counts(&e, Mode::Edge), (0, 0, false));
    // A 2×2 patch: 12 edges, 8 of them round the outside.
    e.scene.selection.faces = vec![0, 1, 3, 4].into();
    assert_eq!(counts(&e, Mode::Edge), (4, 8, false));
    assert_eq!(counts(&e, Mode::Vertex), (4, 9, false));

    let cube = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    e.scene.active_mut().unwrap().mesh = cube.into();
    e.synchronize_identities().unwrap();
    e.scene.selection.faces = (0..6).collect();
    assert_eq!(counts(&e, Mode::Edge), (6, 12, true));
}

#[test]
fn points_and_edges_give_only_whole_polygons() {
    let mut e = grid(Mode::Vertex);
    e.scene.selection.vertices = vec![0, 1].into();
    assert_eq!(counts(&e, Mode::Polygon), (2, 0, false));
    assert_eq!(counts(&e, Mode::Edge), (2, 1, false));
    e.scene.selection.vertices = vec![0, 1, 5, 4].into();
    assert_eq!(counts(&e, Mode::Polygon), (4, 1, false));

    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = vec![(0, 1), (1, 5), (4, 5)].into();
    assert_eq!(counts(&e, Mode::Polygon), (3, 0, false));
    e.scene.selection.edges.push((0, 4));
    assert_eq!(counts(&e, Mode::Polygon), (4, 1, false));
    // The same answer the Convert command gives.
    e.dispatch(Command::Selection(SelectionOperation::Convert(
        Mode::Polygon,
    )))
    .unwrap();
    assert_eq!(e.scene.selection.faces, vec![0]);
}

#[test]
fn the_selection_comes_back_and_one_undo_restores_everything() {
    let mut e = grid(Mode::Vertex);
    e.scene.selection.vertices = vec![5, 6].into();
    let before = e.scene.clone();
    let steps = e.history.undo.len();
    let borrowed = e.borrow_selection(Mode::Edge).unwrap();
    assert_eq!(e.scene.selection.mode, Mode::Edge);
    assert_eq!(e.scene.selection.edges, vec![(5, 6)]);
    e.dispatch(Command::DeleteComponents).unwrap();
    e.return_selection(borrowed);

    let after = e.scene.clone();
    assert_ne!(after.active().unwrap().mesh, before.active().unwrap().mesh);
    assert_eq!(after.selection.mode, Mode::Vertex);
    assert_eq!(e.history.undo.len(), steps + 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, after);
}

#[test]
fn nothing_done_leaves_nothing_behind() {
    let mut e = grid(Mode::Polygon);
    e.scene.selection.faces = vec![4].into();
    let (before, steps) = (e.scene.clone(), e.history.undo.len());
    let borrowed = e.borrow_selection(Mode::Vertex).unwrap();
    assert_eq!(e.scene.selection.vertices.len(), 4);
    e.return_selection(borrowed);
    assert_eq!(e.scene, before);
    assert_eq!(e.history.undo.len(), steps);
}

#[test]
fn a_mode_picked_meanwhile_stays() {
    let mut e = grid(Mode::Polygon);
    e.scene.selection.faces = vec![4].into();
    let borrowed = e.borrow_selection(Mode::Edge).unwrap();
    e.scene.selection.mode = Mode::Item;
    e.return_selection(borrowed);
    assert_eq!(e.scene.selection.mode, Mode::Item);
}

#[test]
fn it_refuses_with_a_tool_open_or_nothing_to_turn_into() {
    let mut e = grid(Mode::Polygon);
    e.scene.selection.faces = vec![4].into();
    assert!(e.borrow_selection(Mode::Polygon).is_err());
    assert!(e.borrow_selection(Mode::Item).is_err());
    e.dispatch(Command::Activate(Tool::Bevel)).unwrap();
    let before = e.scene.clone();
    assert!(e.borrow_selection(Mode::Edge).is_err());
    assert_eq!(e.scene, before);
}
