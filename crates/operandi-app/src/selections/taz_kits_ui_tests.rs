//! Taz' kits in the app: the Select > Conditional menu, Heat Weight...,
//! Auto Part by Distance..., CDT Triangulation... and the Smart Inset
//! tool, by their command
//! lines and dialogs.
use crate::tests::{box_app, draw};
use crate::*;

#[test]
fn conditional_selection_runs_from_the_command_line_or_opens_its_dialog() {
    let ctx = Context::default();
    let size = vec2(1440., 1000.);
    let mut a = box_app();
    draw(&mut a, &ctx, size, vec![]);
    // Bare: the dialog. With arguments: at once, one undo step.
    a.execute("operandi.select.edgeLength");
    assert!(a.select_dialog.is_some(), "{}", a.status);
    a.select_dialog = None;
    let undo = a.editor.history.undo.len();
    a.execute("operandi.select.edgeLength compare:greater value:1.5");
    assert_eq!(a.editor.scene.selection.mode, Mode::Edge, "{}", a.status);
    assert_eq!(a.editor.scene.selection.edges.len(), 12, "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    a.execute("operandi.select.edgeLength compare:greater value:1.5 deselect:true");
    assert!(a.editor.scene.selection.edges.is_empty(), "{}", a.status);
    a.execute("operandi.select.polygonArea compare:range min:3 max:5");
    assert_eq!(a.editor.scene.selection.faces.len(), 6, "{}", a.status);
    // Bad words are refused with a reason.
    a.execute("operandi.select.edgeLength compare:sideways");
    assert!(a.status.contains("compare is one of"), "{}", a.status);
    for line in [
        "operandi.select.edgeNormal",
        "operandi.select.edgeDirection",
        "operandi.select.random",
        "operandi.select.nonAdjacent",
        "operandi.select.nonAdjacentVertices",
        "operandi.select.edgePolygonAngle",
        "operandi.select.vertexColinearAngle",
    ] {
        a.execute(line);
        assert!(a.select_dialog.is_some(), "{line}: {}", a.status);
        a.select_dialog = None;
    }
}

#[test]
fn heat_weight_and_auto_part_run_from_their_command_lines() {
    let ctx = Context::default();
    let size = vec2(1440., 1000.);
    let mut a = box_app();
    draw(&mut a, &ctx, size, vec![]);
    a.execute("operandi.heatWeight");
    assert!(a.kit_dialog.is_some(), "{}", a.status);
    a.kit_dialog = None;
    a.editor.scene.selection.mode = Mode::Vertex;
    a.editor.scene.selection.vertices = vec![0].into();
    a.execute("operandi.heatWeight map:Heat shape:smooth");
    let mesh = &a.editor.scene.active().unwrap().mesh;
    let w = &mesh.attributes.point_weights["Heat"];
    assert_eq!(w.len(), 8, "{}", a.status);
    assert!(w[&0] > 0.99);
    a.execute("operandi.autoPart random:false prefix:Box");
    let mesh = &a.editor.scene.active().unwrap().mesh;
    assert!(
        mesh.faces.iter().all(|f| f.part.as_deref() == Some("Box0")),
        "{}",
        a.status
    );
    a.execute("operandi.autoPart");
    assert!(a.kit_dialog.is_some(), "{}", a.status);
}

#[test]
fn straight_skeleton_runs_from_its_command_line() {
    let mut a = box_app();
    a.execute("poly.skeleton");
    assert!(a.kit_dialog.is_some(), "{}", a.status);
    a.kit_dialog = None;
    a.editor.scene.selection.mode = Mode::Polygon;
    a.editor.scene.selection.faces = vec![0].into();
    let before = a.editor.scene.active().unwrap().mesh.faces.len();
    // A closed box: only the selected square, open on its own, is used.
    a.execute("poly.skeleton mode:roof scale:50");
    let mesh = &a.editor.scene.active().unwrap().mesh;
    assert_eq!(mesh.faces.len(), before - 1 + 4, "{}", a.status);
    assert_eq!(a.editor.scene.selection.faces.len(), 4);
    a.execute("poly.skeleton mode:sideways");
    assert!(a.status.contains("mode is one of"), "{}", a.status);
}

#[test]
fn cdt_triangulation_runs_from_its_command_line() {
    let mut a = box_app();
    a.execute("CDT Triangulation...");
    assert!(a.kit_dialog.is_some(), "{}", a.status);
    a.kit_dialog = None;
    a.editor.scene.selection.mode = Mode::Polygon;
    a.editor.scene.selection.faces = vec![0].into();
    let before = a.editor.scene.active().unwrap().mesh.faces.len();
    // The kit's own argument names and values.
    a.execute("poly.cdt type:constraint quad:shortest");
    let mesh = &a.editor.scene.active().unwrap().mesh;
    assert_eq!(mesh.faces.len(), before + 1, "{}", a.status);
    assert_eq!(a.editor.scene.selection.faces.len(), 2);
    assert!(a.status.contains("CDT Triangulation"), "{}", a.status);
    a.execute("poly.cdt type:conforming edge:length edgeSize:0.5 angle:25");
    assert!(
        a.editor.scene.active().unwrap().mesh.vertices.len() > 8,
        "{}",
        a.status
    );
    a.execute("poly.cdt type:sideways");
    assert!(a.status.contains("type is one of"), "{}", a.status);
}

#[test]
fn smart_inset_starts_from_its_name() {
    let mut a = box_app();
    a.editor.scene.selection.mode = Mode::Polygon;
    a.editor.scene.selection.faces = vec![0].into();
    a.execute("tool.set poly.smartInset on");
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::SmartInset),
        "{}",
        a.status
    );
}

#[test]
fn grow_pattern_menu_dialog_and_undo() {
    let mut a = box_app();
    a.editor.scene.selection.mode = Mode::Polygon;
    a.editor.scene.selection.faces = vec![0].into();
    a.execute("Grow with Pattern...");
    assert!(a.select_dialog.is_some(), "{}", a.status);
    draw(&mut a, &Context::default(), vec2(1440., 1000.), vec![]);
    a.select_dialog = None;
    let before = a.editor.scene.selection.clone();
    a.execute("operandi.select.growPattern steps:1 offset:-1 pattern:10");
    assert_eq!(a.editor.scene.selection.faces.len(), 4, "{}", a.status);
    assert!(!a.editor.scene.selection.faces.contains(&0));
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.selection, before);
    a.run(Command::Redo);
    assert_eq!(a.editor.scene.selection.faces.len(), 4);
}

#[test]
fn grow_pattern_command_replaces_vertex_and_edge_picks() {
    let mut a = box_app();
    a.editor.scene.selection.mode = Mode::Vertex;
    a.editor.scene.selection.vertices = vec![0].into();
    a.execute("operandi.select.growPattern steps:1 offset:0 pattern:01");
    assert_eq!(a.editor.scene.selection.vertices.len(), 3, "{}", a.status);
    let seed = a.editor.scene.active().unwrap().mesh.edges()[0];
    a.editor.scene.selection.mode = Mode::Edge;
    a.editor.scene.selection.edges = vec![seed].into();
    a.execute("operandi.select.growPattern steps:1 offset:0 pattern:01");
    assert_eq!(a.editor.scene.selection.edges.len(), 4, "{}", a.status);
    assert!(!a.editor.scene.selection.edges.contains(&seed));
}
