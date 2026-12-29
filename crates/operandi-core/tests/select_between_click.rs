//! Shift + right-click (#2822): what `SelectBetweenClick` adds, SRB-02..06
//! and SRB-09.
use glam::DVec3;
use operandi_core::*;

/// Points along one side of the flat grid (5 × 5 polygons).
const POINTS: u32 = 6;

fn grid_mesh() -> Mesh {
    let vertices = (0..POINTS * POINTS)
        .map(|i| DVec3::new((i % POINTS) as f64 - 2.5, (i / POINTS) as f64, 0.))
        .collect();
    let faces: Vec<Face> = (0..(POINTS - 1) * (POINTS - 1))
        .map(|f| {
            let v = f / (POINTS - 1) * POINTS + f % (POINTS - 1);
            Face {
                vertices: vec![v, v + 1, v + POINTS + 1, v + POINTS],
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            }
        })
        .collect();
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

fn grid(mode: Mode) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = grid_mesh().into();
    e.dispatch(Command::Mode(mode)).unwrap();
    e
}

fn click(e: &mut Editor, hit: Component) {
    let item = e.scene.active().unwrap().id;
    e.dispatch(Command::SelectBetweenClick { item, hit })
        .unwrap();
}

fn sorted<T: Ord + Clone>(picked: &[T]) -> Vec<T> {
    let mut picked = picked.to_vec();
    picked.sort_unstable();
    picked
}

#[test]
fn it_fills_from_the_last_pick_and_keeps_the_rest() {
    let mut e = grid(Mode::Polygon);
    e.scene.selection.faces = vec![24, 0].into();
    let undo = e.history.undo.len();
    let before = e.scene.clone();
    click(&mut e, Component::Polygon(3));
    assert_eq!(sorted(&e.scene.selection.faces), [0, 1, 2, 3, 24]);
    let after = e.scene.clone();
    assert_eq!(e.history.undo.len(), undo + 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, after);
}

#[test]
fn with_nothing_between_only_the_element_is_added() {
    let mut e = grid(Mode::Polygon);
    click(&mut e, Component::Polygon(7));
    assert_eq!(e.scene.selection.faces, vec![7]);

    let mut e = grid(Mode::Vertex);
    e.scene.selection.vertices = vec![0].into();
    click(&mut e, Component::Vertex(14));
    assert_eq!(e.scene.selection.vertices, vec![0, 14]);

    // Across a corner, and parallel in another row and column.
    for (a, b) in [(9, 15), (14, 15)] {
        let mut e = grid(Mode::Edge);
        e.scene.selection.edges = vec![(0, 1)].into();
        let undo = e.history.undo.len();
        click(&mut e, Component::Edge(a, b));
        assert_eq!(e.scene.selection.edges, vec![(0, 1), (a, b)]);
        assert_eq!(e.history.undo.len(), undo + 1);
    }
}

#[test]
fn a_selected_element_fills_to_the_last_pick() {
    let mut e = grid(Mode::Polygon);
    e.scene.selection.faces = vec![0, 24, 4].into();
    click(&mut e, Component::Polygon(0));
    assert_eq!(sorted(&e.scene.selection.faces), [0, 1, 2, 3, 4, 24]);
    // The last pick itself: nothing changes, no step.
    let mut e = grid(Mode::Polygon);
    e.scene.selection.faces = vec![0, 4].into();
    let undo = e.history.undo.len();
    click(&mut e, Component::Polygon(4));
    assert_eq!(e.scene.selection.faces, vec![0, 4]);
    assert_eq!(e.history.undo.len(), undo);
}

#[test]
fn another_mesh_only_gets_the_element() {
    let mut e = grid(Mode::Item);
    let first = e.scene.active().unwrap().id;
    e.dispatch(Command::NewMesh).unwrap();
    let second = e.scene.active().unwrap().id;
    e.scene.active_mut().unwrap().mesh = grid_mesh().into();
    e.dispatch(Command::SelectItems(vec![first, second]))
        .unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    for (item, face) in [(first, 0), (second, 3)] {
        let hit = Component::Polygon(face);
        e.dispatch(Command::SelectBetweenClick { item, hit })
            .unwrap();
    }
    assert_eq!(e.scene.selection.faces_of(first), [0]);
    assert_eq!(e.scene.selection.faces_of(second), [3]);
}

#[test]
fn symmetry_fills_the_mirror_side_too() {
    let mut e = grid(Mode::Polygon);
    e.dispatch(Command::Symmetry(Symmetry {
        axis: Some(0),
        ..Default::default()
    }))
    .unwrap();
    click(&mut e, Component::Polygon(0));
    assert_eq!(sorted(&e.scene.selection.faces), [0, 4]);
    click(&mut e, Component::Polygon(10));
    assert_eq!(sorted(&e.scene.selection.faces), [0, 4, 5, 9, 10, 14]);
}

#[test]
fn a_hit_of_another_mode_is_refused() {
    let mut e = grid(Mode::Polygon);
    let item = e.scene.active().unwrap().id;
    let before = e.scene.clone();
    let hit = Component::Vertex(0);
    assert!(
        e.dispatch(Command::SelectBetweenClick { item, hit })
            .is_err()
    );
    assert_eq!(e.scene, before);
}
