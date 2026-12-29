//! Select Error UVs as a command (uv_errors.rs; SEU-01, SEU-08): what it
//! does to the selection, on which meshes and map, and what it says. The
//! checks themselves are tested beside their code.
use glam::{DVec2, DVec3};
use operandi_core::command_line::run_line;
use operandi_core::*;

const LINE: &str = "operandi.uv.selectErrors";

/// Separate quads whose lower-left UV corners are at `at`, 1 unit wide,
/// wound clockwise where the flag is set.
fn quads(at: &[(f64, f64, bool)]) -> Mesh {
    let mut mesh = Mesh::default();
    let mut rows = Vec::new();
    for (i, &(u, v, flipped)) in at.iter().enumerate() {
        let first = 4 * i as u32;
        let mut corners = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)];
        for (x, z) in corners {
            mesh.vertices.push(DVec3::new(2. * i as f64 + x, 0., z));
        }
        mesh.faces.push(Face {
            vertices: (first..first + 4).collect(),
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        });
        if flipped {
            corners.reverse();
        }
        rows.push(
            corners
                .iter()
                .map(|&(x, y)| Some(DVec2::new(u + x, v + y)))
                .collect(),
        );
    }
    mesh.uv_maps.insert("Texture".into(), rows);
    mesh.attributes.current_uv_map = Some("Texture".into());
    mesh
}

fn add(e: &mut Editor, mesh: Mesh) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = mesh.into();
    item.id
}

/// One mesh: polygon 1 is flipped, polygons 2 and 3 overlap.
fn editor(mode: Mode) -> Editor {
    let mut e = Editor::default();
    add(
        &mut e,
        quads(&[
            (0., 0., false),
            (3., 0., true),
            (6., 0., false),
            (6.5, 0.5, false),
        ]),
    );
    e.dispatch(Command::Mode(mode)).unwrap();
    e
}

fn run(e: &mut Editor, line: &str) -> String {
    run_line(e, line).unwrap().unwrap();
    e.command_note.take().unwrap()
}

#[test]
fn it_adds_to_the_selection_in_one_undo_step() {
    let mut e = editor(Mode::Polygon);
    e.scene.selection.faces = vec![3, 0].into();
    let steps = e.history.undo.len();
    assert_eq!(run(&mut e, LINE), "3 polygons with UV problems");
    assert_eq!(e.scene.selection.faces, vec![3, 0, 1, 2]);
    assert_eq!(e.history.undo.len(), steps + 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.selection.faces, vec![3, 0]);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.selection.faces, vec![3, 0, 1, 2]);
    // Again: the same polygons, nothing new to undo.
    assert_eq!(run(&mut e, LINE), "3 polygons with UV problems");
    assert_eq!(e.history.undo.len(), steps + 1);
}

#[test]
fn it_switches_to_polygon_mode_and_undo_goes_back() {
    for mode in [Mode::Vertex, Mode::Edge, Mode::Item] {
        let mut e = editor(mode);
        if mode == Mode::Vertex {
            e.scene.selection.vertices = vec![2, 5].into();
        }
        let before = e.scene.selection.clone();
        run(&mut e, &format!("{LINE} cross:false"));
        assert_eq!(e.scene.selection.mode, Mode::Polygon, "from {mode:?}");
        assert_eq!(e.scene.selection.faces, vec![1], "from {mode:?}");
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene.selection, before, "back to {mode:?}");
    }
}

#[test]
fn a_clean_map_says_so_and_changes_nothing() {
    let mut e = editor(Mode::Edge);
    let (before, steps) = (e.scene.selection.clone(), e.history.undo.len());
    let line = format!("{LINE} cross:false flipped:false");
    assert_eq!(run(&mut e, &line), "No UV problems found");
    assert_eq!(e.scene.selection, before);
    assert_eq!(e.history.undo.len(), steps);
}

#[test]
fn stacked_and_tile_borders_are_off_until_asked_for() {
    let mut e = Editor::default();
    add(
        &mut e,
        quads(&[(0., 0., false), (0., 0., false), (2.5, 0., false)]),
    );
    assert_eq!(run(&mut e, LINE), "No UV problems found");
    run(&mut e, &format!("{LINE} stacked:true"));
    assert_eq!(e.scene.selection.faces, vec![0, 1]);
    run(&mut e, &format!("{LINE} udim:true"));
    assert_eq!(e.scene.selection.faces, vec![0, 1, 2]);
}

#[test]
fn every_selected_mesh_is_checked_by_itself() {
    let mut e = Editor::default();
    let first = add(&mut e, quads(&[(0., 0., false), (3., 0., true)]));
    // Overlaps the first mesh's polygon 0, which doesn't count.
    let second = add(&mut e, quads(&[(6., 0., true), (0.5, 0.5, false)]));
    let third = add(&mut e, Mesh::default());
    e.scene.selection.item = Some(first);
    e.scene.selection.also = vec![second, third].into();
    assert_eq!(
        run(&mut e, LINE),
        "2 polygons with UV problems (1 selected mesh has no UV map \"Texture\")"
    );
    assert_eq!(e.scene.selection.item, Some(first));
    assert_eq!(e.scene.selection.faces_of(first), [1]);
    assert_eq!(e.scene.selection.faces_of(second), [0]);
}

#[test]
fn hidden_and_locked_polygons_are_checked_but_not_selected() {
    for kind in [ElementKind::Hide, ElementKind::Lock] {
        let mut e = editor(Mode::Polygon);
        let elements = &mut e.scene.active_mut().unwrap().elements;
        let mask = match kind {
            ElementKind::Hide => &mut elements.hidden,
            ElementKind::Lock => &mut elements.locked,
        };
        mask.faces.insert(1);
        mask.faces.insert(3);
        assert_eq!(
            run(&mut e, LINE),
            "1 polygon with UV problems; 2 more hidden or locked, not selected"
        );
        assert_eq!(e.scene.selection.faces, vec![2]);
        assert_eq!(
            run(&mut e, &format!("{LINE} cross:false")),
            "1 polygon with UV problems, hidden or locked, so not selected"
        );
    }
}

#[test]
fn it_checks_the_named_map_whichever_is_selected() {
    let mut e = editor(Mode::Polygon);
    let mesh = &mut e.scene.active_mut().unwrap().mesh;
    let clean = quads(&[
        (0., 0., false),
        (2., 0., false),
        (4., 0., false),
        (6., 0., false),
    ]);
    mesh.uv_maps
        .insert("Clean".into(), clean.uv_maps["Texture"].clone());
    mesh.attributes.current_uv_map = Some("Clean".into());
    assert_eq!(run(&mut e, LINE), "No UV problems found");
    run(&mut e, &format!("{LINE} map:Texture"));
    assert_eq!(e.scene.selection.faces, vec![1, 2, 3]);
}

#[test]
fn it_refuses_with_nothing_to_check() {
    let mut e = editor(Mode::Edge);
    let before = e.scene.clone();
    let mut refused = |line: &str| run_line(&mut e, line).unwrap().unwrap_err();
    assert!(refused(&format!("{LINE} map:Missing")).contains("Missing"));
    let none = format!("{LINE} cross:false self:false flipped:false zero:false");
    assert!(refused(&none).contains("at least one check"));
    assert_eq!(e.scene, before);
    let mut bare = Editor::default();
    add(&mut bare, Mesh::default());
    let error = run_line(&mut bare, LINE).unwrap().unwrap_err();
    assert!(error.contains("no UV map"), "{error}");
}
