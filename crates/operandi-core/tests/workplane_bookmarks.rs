//! Work plane bookmarks (GS-42), through the registered command lines.
use glam::DVec3;
use operandi_core::workplane_bookmarks::bookmark_names;
use operandi_core::{Command, Editor, Mesh, Mode, SetKind, Workplane, command_line, persistence};

const NEAR: f64 = 1e-9;

fn run(e: &mut Editor, line: &str) {
    command_line::run_line(e, line).unwrap().unwrap();
}

fn refused(e: &mut Editor, line: &str) -> String {
    let before = e.scene.clone();
    let error = command_line::run_line(e, line).unwrap().unwrap_err();
    assert_eq!(e.scene, before, "{line}");
    error
}

/// A two-metre box with no polygon selected, in Polygons mode.
fn box_editor() -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(2.), 1)
        .unwrap()
        .into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

fn names(e: &Editor) -> Vec<String> {
    bookmark_names(mesh(e))
}

/// The polygon of the box facing `normal`.
fn facing(e: &Editor, normal: DVec3) -> u32 {
    let mesh = mesh(e);
    (0..mesh.faces.len())
        .find(|&f| mesh.normal(f).normalize().dot(normal) > 0.9)
        .unwrap() as u32
}

fn pick(e: &mut Editor, faces: &[u32]) {
    e.scene.selection.faces = faces.to_vec().into();
}

/// The bookmark's polygons, as using it selects them.
fn members(e: &mut Editor, name: &str) -> Vec<u32> {
    let (selection, plane) = (e.scene.selection.clone(), e.scene.workplane.clone());
    run(e, &format!("operandi.workPlane.useBookmark {name}"));
    let mut found = e.scene.selection.faces.to_vec();
    found.sort_unstable();
    (e.scene.selection, e.scene.workplane) = (selection, plane);
    found
}

#[test]
fn using_a_bookmark_selects_its_polygons_and_follows_them() {
    let mut e = box_editor();
    let side = facing(&e, DVec3::X);
    pick(&mut e, &[side]);
    run(&mut e, "operandi.workPlane.addBookmark Side");
    assert_eq!(names(&e), ["Side"]);
    assert_eq!(
        e.scene.workplane,
        Workplane::default(),
        "adding moves nothing"
    );

    pick(&mut e, &[]);
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.scene.active_mut().unwrap().transform.translation = DVec3::new(5., 0., 0.);
    let before = e.scene.clone();
    run(&mut e, "operandi.workPlane.useBookmark Side");
    assert_eq!(e.scene.selection.mode, Mode::Polygon);
    assert_eq!(e.scene.selection.faces.to_vec(), [side]);
    let plane = &e.scene.workplane;
    assert!(plane.fixed);
    assert!(plane.frame().y_axis.distance(DVec3::X) < NEAR);
    assert!((plane.center.x - 6.).abs() < NEAR, "{}", plane.center);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before, "one undo step");
}

#[test]
fn adding_with_nothing_selected_names_the_whole_mesh() {
    let mut e = box_editor();
    run(&mut e, "operandi.workPlane.addBookmark All");
    assert_eq!(members(&mut e, "All"), [0, 1, 2, 3, 4, 5]);
    // The fit is the mesh's own (WP-42c): the plane given plays no part.
    let mut planes = (0..3).map(|plane| {
        let line = format!("operandi.workPlane.useBookmark All plane:{plane}");
        run(&mut e, &line);
        e.scene.workplane.clone()
    });
    let first = planes.next().unwrap();
    assert!(first.center.distance(DVec3::ZERO) < NEAR);
    assert!(planes.all(|plane| plane == first));
}

#[test]
fn removing_ignores_the_selection() {
    let mut e = box_editor();
    pick(&mut e, &[0, 1, 2]);
    run(&mut e, "operandi.workPlane.addBookmark Roof");
    pick(&mut e, &[1]);
    let before = e.scene.clone();
    run(&mut e, "operandi.workPlane.removeBookmark Roof");
    assert!(names(&e).is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert!(names(&e).is_empty());
}

#[test]
fn renaming_takes_the_selected_polygons_or_all_of_them() {
    let mut e = box_editor();
    pick(&mut e, &[0, 1, 2]);
    run(&mut e, "operandi.workPlane.addBookmark Roof");
    pick(&mut e, &[1, 4]);
    run(&mut e, "operandi.workPlane.renameBookmark Roof Lid");
    assert_eq!(members(&mut e, "Roof"), [0, 2]);
    assert_eq!(members(&mut e, "Lid"), [1], "4 never carried it");
    pick(&mut e, &[]);
    run(&mut e, "operandi.workPlane.renameBookmark Roof Lid");
    assert_eq!(names(&e), ["Lid"]);
    assert_eq!(members(&mut e, "Lid"), [0, 1, 2]);
}

#[test]
fn bad_names_change_nothing() {
    let mut e = box_editor();
    for line in ["useBookmark", "removeBookmark"] {
        let error = refused(&mut e, &format!("operandi.workPlane.{line} Roof"));
        assert!(error.contains("Roof"), "{error}");
    }
    refused(&mut e, "operandi.workPlane.renameBookmark Roof Lid");
    refused(&mut e, "operandi.workPlane.addBookmark \"  \"");
    let mut empty = Editor::default();
    refused(&mut empty, "operandi.workPlane.addBookmark Roof");
}

#[test]
fn bookmarks_are_saved_and_survive_a_deleted_polygon() {
    let mut e = box_editor();
    pick(&mut e, &[3, 5]);
    run(&mut e, "operandi.workPlane.addBookmark Roof");
    let file = persistence::encode(&e.scene).unwrap();
    let reopened = persistence::decode(&file).unwrap();
    assert_eq!(reopened.items, e.scene.items);

    let left = mesh(&e).faces[5].vertices.clone();
    pick(&mut e, &[0, 3]);
    e.dispatch(Command::RemovePolygons).unwrap();
    let still = members(&mut e, "Roof");
    assert_eq!(still.len(), 1);
    assert_eq!(mesh(&e).faces[still[0] as usize].vertices, left);
}

/// Bookmarks share the selection sets' storage but are never listed,
/// offered or exported as selection sets.
#[test]
fn a_bookmark_is_not_a_selection_set() {
    let mut e = box_editor();
    pick(&mut e, &[2]);
    e.dispatch(Command::AssignSelectionSet("Front".into()))
        .unwrap();
    run(&mut e, "operandi.workPlane.addBookmark Roof");
    assert_eq!(e.selection_set_names(), ["Front"]);
    let listed = operandi_core::selection_sets::set_names(mesh(&e), SetKind::Polygon);
    assert_eq!(listed, ["Front"]);
    let tag = operandi_core::PolygonTagKind::SelectionSet;
    assert_eq!(e.scene.polygon_tag_names(tag), ["Front"]);
    e.dispatch(Command::DeleteSelectionSet(None)).unwrap();
    assert_eq!(names(&e), ["Roof"], "deleting every set keeps it");
}

/// GS-42b: everything works on all selected meshes, and using a bookmark
/// fits one plane to its polygons on all of them.
#[test]
fn several_meshes_share_a_bookmark() {
    let mut e = Editor::default();
    let mut quad = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(2.), 1).unwrap();
    let top = (0..6).find(|&f| quad.normal(f).y > 0.5).unwrap();
    quad.faces = vec![quad.faces[top].clone()].into();
    quad.attributes.representations.clear();
    let mut ids = Vec::new();
    for at in [DVec3::ZERO, DVec3::new(4., 4., 0.)] {
        e.scene.new_mesh().unwrap();
        let item = e.scene.active_mut().unwrap();
        item.mesh = quad.clone().into();
        item.transform.translation = at;
        ids.push(item.id);
    }
    e.dispatch(Command::SelectItems(ids.clone())).unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    assert_eq!(e.scene.active_meshes().len(), 2);
    let before = e.scene.clone();
    run(&mut e, "operandi.workPlane.addBookmark Roof");
    run(&mut e, "operandi.workPlane.useBookmark Roof");
    let plane = &e.scene.workplane;
    assert!(plane.center.distance(DVec3::new(2., 3., 0.)) < NEAR);
    assert!(plane.frame().abs_diff_eq(glam::DMat3::IDENTITY, NEAR));
    for &id in &ids {
        assert_eq!(e.scene.selection.faces_of(id), [0]);
    }
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);

    // Polygons selected on one mesh only: the other gets nothing.
    e.scene.selection.faces = vec![0].into();
    let primary = e.scene.selection.item.unwrap();
    run(&mut e, "operandi.workPlane.addBookmark One");
    for &id in &ids {
        let has = !bookmark_names(&e.scene.item(id).unwrap().mesh).is_empty();
        assert_eq!(has, id == primary);
    }
}

/// GS-42a.
#[test]
fn a_polygon_holds_several_bookmarks() {
    let mut e = box_editor();
    pick(&mut e, &[2]);
    run(&mut e, "operandi.workPlane.addBookmark A");
    run(&mut e, "operandi.workPlane.addBookmark B");
    assert_eq!(members(&mut e, "A"), [2]);
    assert_eq!(members(&mut e, "B"), [2]);
}

/// GS-42b: with no mesh selected, the last selected one counts.
#[test]
fn the_last_selected_mesh_counts_when_none_is() {
    let mut e = box_editor();
    let id = e.scene.selection.item.unwrap();
    e.scene.note_last_mesh();
    e.scene.select_item(None);
    assert!(e.scene.active_meshes().is_empty());
    refused(&mut e, "operandi.workPlane.useBookmark Roof");
    run(&mut e, "operandi.workPlane.addBookmark Roof");
    assert_eq!(bookmark_names(&e.scene.item(id).unwrap().mesh), ["Roof"]);
}
