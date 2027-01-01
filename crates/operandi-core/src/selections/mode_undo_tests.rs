//! Switching the selection mode and Undo (UDM-01..06), and Convert
//! with a tool on (MST-02, 03, 06; #2472).
use crate::{Command, Editor, Mode, SelectionOperation, Tool};

fn boxed() -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    e.scene.item_mut(id).unwrap().mesh = crate::cube_geometry(glam::DVec3::ZERO, glam::DVec3::ONE)
        .unwrap()
        .into();
    e.scene.select_item(Some(id));
    e
}
fn mode(e: &Editor) -> Mode {
    e.scene.selection.mode
}
fn faces(e: &Editor) -> usize {
    e.scene.active().unwrap().mesh.faces.len()
}

/// The measured example: delete a polygon, switch to Edges, undo twice,
/// redo twice.
#[test]
fn undo_and_redo_walk_through_the_switch() {
    let mut e = boxed();
    e.scene.selection.faces = vec![0].into();
    crate::command_exec::run(&mut e, "delete", &Default::default()).unwrap();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    let mut seen = Vec::new();
    for c in [Command::Undo, Command::Undo, Command::Redo, Command::Redo] {
        e.dispatch(c).unwrap();
        seen.push((mode(&e), faces(&e)));
    }
    assert_eq!(
        seen,
        [
            (Mode::Polygon, 5),
            (Mode::Polygon, 6),
            (Mode::Polygon, 5),
            (Mode::Edge, 5)
        ]
    );
}

#[test]
fn each_switch_is_a_step_and_the_same_mode_is_none() {
    let mut e = boxed();
    for m in [Mode::Edge, Mode::Edge, Mode::Vertex] {
        e.dispatch(Command::Mode(m)).unwrap();
    }
    assert_eq!(e.history.undo.len(), 2);
    assert_eq!(e.history.undo[0].label, "Selection Mode: Edges");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mode(&e), Mode::Edge);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mode(&e), Mode::Polygon);
}

#[test]
fn a_switch_after_undo_clears_redo_but_the_same_mode_keeps_it() {
    let mut e = boxed();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    assert_eq!(e.history.redo.len(), 1);
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    assert!(e.history.redo.is_empty());
}

/// Materials mode is a mode too, and comes back with Undo and Redo.
#[test]
fn a_tag_mode_is_one_step() {
    let mut e = boxed();
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.dispatch(Command::EnterTagMode { convert: false })
        .unwrap();
    assert_eq!(e.history.undo.len(), 2);
    assert!(e.scene.tag_mode().is_some());
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.tag_mode().is_none());
    assert_eq!(mode(&e), Mode::Vertex);
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.tag_mode().is_some());
}

/// Switching drops an open tool, then switches. A tool that changed
/// nothing leaves only the switch to undo.
#[test]
fn an_idle_tool_adds_no_step() {
    let mut e = boxed();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    assert!(e.session.live.is_none());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!((mode(&e), faces(&e)), (Mode::Polygon, 6));
}

/// Move, drop, switch, undo it all, redo it all: Redo reaches the switch
/// and ends in Edges with the polygon moved.
#[test]
fn redo_after_a_dropped_tool_reaches_the_switch() {
    let mut e = boxed();
    e.scene.selection.faces = vec![0].into();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let still = e.scene.clone();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = glam::DVec3::Y * 2.0;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    let end = e.scene.clone();
    assert!(end.active().unwrap().mesh != still.active().unwrap().mesh);
    while !e.history.undo.is_empty() {
        e.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(mode(&e), Mode::Polygon);
    while !e.history.redo.is_empty() {
        e.dispatch(Command::Redo).unwrap();
    }
    assert_eq!(mode(&e), Mode::Edge);
    assert!(e.scene == end);
}

fn live(e: &Editor) -> Option<Tool> {
    e.session.live.as_ref().map(|l| l.tool)
}
fn convert(e: &mut Editor, to: Mode) {
    e.dispatch(Command::Selection(SelectionOperation::Convert(to)))
        .unwrap();
}

/// #2472: bevel an edge, convert to polygons. In one press the bevel is
/// kept, the tool is off and its strip is selected.
#[test]
fn convert_drops_edge_bevel_and_selects_the_strip() {
    let mut e = boxed();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    let edge = e.scene.active().unwrap().mesh.edges()[0];
    e.scene.selection.edges = vec![edge].into();
    e.dispatch(Command::Activate(Tool::EdgeBevel)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.chamfer.offset = 0.2;
    e.dispatch(Command::Preview(p)).unwrap();
    let steps = e.history.undo.len();
    convert(&mut e, Mode::Polygon);
    assert_eq!((live(&e), mode(&e), faces(&e)), (None, Mode::Polygon, 7));
    assert_eq!(e.scene.selection.faces, vec![6]);
    assert!(e.inferred_mode().is_none(), "the view draws the polygons");
    assert_eq!(e.history.undo.len(), steps + 2);
    let end = e.scene.clone();

    // The convert is a step of its own, and Redo runs to the end.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!((mode(&e), faces(&e)), (Mode::Edge, 7));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!((mode(&e), faces(&e)), (Mode::Edge, 6));
    e.dispatch(Command::Redo).unwrap();
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene == end);
}

/// The raised polygon's 4 edges or 4 corners, and no Bevel left on to
/// bevel the whole mesh with the next drag.
#[test]
fn convert_drops_polygon_bevel() {
    for to in [Mode::Edge, Mode::Vertex] {
        let mut e = boxed();
        e.scene.selection.faces = vec![0].into();
        e.dispatch(Command::Activate(Tool::Bevel)).unwrap();
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.inset = 0.1;
        e.dispatch(Command::Preview(p)).unwrap();
        convert(&mut e, to);
        assert_eq!((live(&e), mode(&e), faces(&e)), (None, to, 10));
        let c = &e.scene.selection;
        let picked = if to == Mode::Edge {
            c.edges.len()
        } else {
            c.vertices.len()
        };
        assert_eq!(picked, 4, "{to:?}");
    }
}

/// UIC-306: Convert still leaves a transform tool on.
#[test]
fn convert_keeps_move_on() {
    let mut e = boxed();
    e.scene.selection.faces = vec![0].into();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    convert(&mut e, Mode::Edge);
    assert_eq!((live(&e), mode(&e)), (Some(Tool::Move), Mode::Edge));
}

/// Bevel a closed ring of polygons out, then take its boundary, with
/// Bevel still on or dropped first. Either way the bevel stays, the tool is
/// off and the ring's two edge loops are selected and drawn.
#[test]
fn boundary_after_a_bevel_selects_both_loops_of_the_ring() {
    let ops = [
        SelectionOperation::Boundary,
        SelectionOperation::BoundaryAdd,
        SelectionOperation::BoundaryEdges,
    ];
    for op in ops {
        for dropped in [true, false] {
            let mut e = boxed();
            let mesh = &e.scene.active().unwrap().mesh;
            // The box's four sides: every polygon that isn't flat in Y.
            let ring: Vec<u32> = (0..6u32)
                .filter(|&f| {
                    let y = |v: &u32| mesh.vertices[*v as usize].y;
                    let corners = &mesh.faces[f as usize].vertices;
                    corners.iter().any(|v| y(v) != y(&corners[0]))
                })
                .collect();
            assert_eq!(ring.len(), 4);
            e.scene.selection.faces = ring.into();
            e.dispatch(Command::Activate(Tool::Bevel)).unwrap();
            let mut p = e.session.live.as_ref().unwrap().params.clone();
            p.shift = 0.2;
            p.group_polygons = true;
            e.dispatch(Command::Preview(p)).unwrap();
            if dropped {
                e.dispatch(Command::Drop).unwrap();
            }
            e.dispatch(Command::Selection(op)).unwrap();
            let case = format!("{op:?}, dropped first: {dropped}");
            assert_eq!((live(&e), mode(&e)), (None, Mode::Edge), "{case}");
            assert!(e.inferred_mode().is_none(), "{case}");
            assert!(faces(&e) > 6, "{case}: the bevel stays");
            assert_eq!(e.scene.selection.edges.len(), 8, "{case}");
        }
    }
}
