//! What Add Loop cuts and leaves selected when polygons are selected (spec
//! selection-after-slicing-2027-01-01, SAS-30..32).
use glam::DVec3;
use operandi_core::*;

/// `nx` x `nz` unit quads in XZ: point (i, j) at j*(nx+1)+i, polygon (i, j)
/// at j*nx+i.
fn grid(nx: u32, nz: u32) -> Mesh {
    let mut mesh = Mesh::default();
    for j in 0..=nz {
        for i in 0..=nx {
            mesh.vertices.push(DVec3::new(i as f64, 0., j as f64));
        }
    }
    for j in 0..nz {
        for i in 0..nx {
            let a = j * (nx + 1) + i;
            mesh.faces.push(Face {
                vertices: vec![a, a + nx + 1, a + nx + 2, a + 1],
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    mesh
}

/// The 6 x 3 grid in Polygon mode with `faces` selected.
fn editor(faces: &[u32]) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = grid(6, 3).into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = faces.to_vec().into();
    e
}

/// The middle row's squares 1 to 4.
const ROW: [u32; 4] = [7, 8, 9, 10];
/// The side squares 2 and 3 of the middle row share.
const INSIDE: (u32, u32) = (10, 17);

fn add_loop(e: &mut Editor, (a, b): (u32, u32), options: EdgeInsertOptions) -> Result<()> {
    let t = 0.5;
    e.dispatch(Command::AddEdgeLoopWith { a, b, t, options })
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

fn counts(e: &Editor) -> (usize, usize, usize) {
    let s = &e.scene.selection;
    (s.vertices.len(), s.edges.len(), s.faces.len())
}

#[test]
fn only_the_selected_polygons_are_cut_and_what_it_made_is_selected() {
    let mut e = editor(&ROW);
    let before = e.scene.clone();
    add_loop(&mut e, INSIDE, Default::default()).unwrap();
    // SAS-30: a row of 4 gives 5 points, 4 edges, 8 polygons.
    assert_eq!(counts(&e), (5, 4, 8));
    assert_eq!(mesh(&e).faces.len(), 18 + 4);
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    assert_eq!(e.scene.selection.edges.len(), 4);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
}

/// SAS-31: nothing selected, the whole row is cut and nothing is selected.
#[test]
fn with_nothing_selected_the_whole_row_is_cut() {
    let mut e = editor(&[]);
    add_loop(&mut e, INSIDE, Default::default()).unwrap();
    assert_eq!(mesh(&e).faces.len(), 18 + 6);
    assert_eq!(counts(&e), (0, 0, 0));
}

/// SAS-32: the earlier selection stays except a split edge, and a click away
/// from the selected polygons cuts nothing.
#[test]
fn the_earlier_selection_stays_and_far_polygons_cut_nothing() {
    let mut e = editor(&[7, 8, 9, 10, 17]);
    e.scene.selection.vertices = vec![0].into();
    e.scene.selection.edges = vec![(0, 1), INSIDE].into();
    add_loop(&mut e, INSIDE, Default::default()).unwrap();
    assert_eq!(counts(&e), (6, 5, 9));
    assert!(!e.scene.selection.edges.contains(&INSIDE));

    let mut e = editor(&[17]);
    let before = e.scene.clone();
    assert!(add_loop(&mut e, INSIDE, Default::default()).is_err());
    assert_eq!(e.scene, before);
}

/// Split cuts only the selected polygons too, and selects both sides.
#[test]
fn split_keeps_to_the_selected_polygons() {
    for gap in [0., 0.1] {
        let options = EdgeInsertOptions {
            split: true,
            gap,
            ..Default::default()
        };
        let mut e = editor(&[7, 8, 9, 10, 17]);
        add_loop(&mut e, INSIDE, options).unwrap();
        let (m, s) = (mesh(&e), &e.scene.selection);
        assert_eq!(s.faces.len(), 8 + 1, "gap {gap}");
        assert_eq!(s.edges.len(), 2 * 4, "gap {gap}");
        let last = |f: &&u32| m.center(**f as usize).distance(DVec3::new(5.5, 0., 2.5)) < 1e-9;
        assert_eq!(s.faces.iter().filter(last).count(), 1, "gap {gap}");
    }
}
