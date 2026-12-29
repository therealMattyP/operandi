//! GitHub #1844: how long a placed Automatic centre lasts (spec
//! ac-snap-memory-1844, AS-06..AS-08). A placed centre belongs to the
//! tool session only: another transform tool, the same tool picked again,
//! a new selection, a new selection mode, another Action Center or an
//! undo all put it back on the selection's box middle (AS-06, AS-07). A
//! transform done with the tool does not (AS-08).
use glam::{DVec3, dvec3};
use operandi_core::*;

fn quad(v: [u32; 4]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// Two 2 m quads side by side in z = 0: polygon 0 spans x 0..2 (box
/// middle (1, 1, 0)), polygon 1 spans x 2..4 (box middle (3, 1, 0)).
fn strip() -> Mesh {
    Mesh {
        vertices: vec![
            dvec3(0., 0., 0.),
            dvec3(2., 0., 0.),
            dvec3(4., 0., 0.),
            dvec3(0., 2., 0.),
            dvec3(2., 2., 0.),
            dvec3(4., 2., 0.),
        ],
        faces: vec![quad([0, 1, 4, 3]), quad([1, 2, 5, 4])].into(),
        ..Default::default()
    }
}
const FIRST_MIDDLE: DVec3 = dvec3(1., 1., 0.);
const SECOND_MIDDLE: DVec3 = dvec3(3., 1., 0.);
/// Where the tests place the centre: off the mesh, on the 5 mm step.
const PLACED: DVec3 = dvec3(-1.005, 1., -1.195);

const AUTOMATIC: ActionContext = ActionContext {
    center: CenterMode::Automatic,
    axis: AxisOrientation::World,
};
const SELECTION: ActionContext = ActionContext {
    center: CenterMode::Selection,
    axis: AxisOrientation::Selection,
};

/// Polygon 0 selected, Automatic in force, `tool` on.
fn editor(tool: Tool) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = strip().into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![0].into();
    e.dispatch(Command::ActionContext(AUTOMATIC)).unwrap();
    e.dispatch(Command::Activate(tool)).unwrap();
    e
}

fn centre(e: &Editor) -> DVec3 {
    e.handle_frame().expect("a live tool with a centre").center
}

fn close(got: DVec3, want: DVec3, what: &str) {
    assert!(got.distance(want) < 1e-9, "{what}: {got} != {want}");
}

/// `e` with the centre placed at `PLACED`.
fn place(e: &mut Editor) {
    e.dispatch(Command::SetActionCenter(PLACED)).unwrap();
    close(centre(e), PLACED, "placed");
}

/// AS-06: Move, Rotate and Scale do not keep a centre each; every tool
/// picked starts on the selection's box middle (the measured sequence).
#[test]
fn as06_no_tool_keeps_its_own_placed_centre() {
    let mut e = editor(Tool::Move);
    close(centre(&e), FIRST_MIDDLE, "Move starts on the selection");
    place(&mut e);
    e.dispatch(Command::Activate(Tool::Rotate)).unwrap();
    close(centre(&e), FIRST_MIDDLE, "Rotate starts on the selection");
    e.dispatch(Command::SetActionCenter(dvec3(1.195, 1., 1.305)))
        .unwrap();
    for tool in [Tool::Move, Tool::Rotate, Tool::Scale] {
        e.dispatch(Command::Activate(tool)).unwrap();
        close(
            centre(&e),
            FIRST_MIDDLE,
            &format!("{tool:?} picked again: not its earlier point"),
        );
    }
}

/// AS-07: the same tool dropped and picked again starts afresh.
#[test]
fn as07_dropping_and_picking_the_tool_again_resets() {
    let mut e = editor(Tool::Rotate);
    place(&mut e);
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Activate(Tool::Rotate)).unwrap();
    close(centre(&e), FIRST_MIDDLE, "picked again");
}

/// AS-07: a new selection resets to the new selection's centre.
#[test]
fn as07_a_new_selection_resets_to_its_centre() {
    let mut e = editor(Tool::Rotate);
    place(&mut e);
    let item = e.scene.active().unwrap().id;
    e.dispatch(Command::Select {
        item,
        hit: Component::Polygon(1),
        replace: true,
        remove: false,
    })
    .unwrap();
    assert_eq!(e.session.live.as_ref().map(|l| l.tool), Some(Tool::Rotate));
    close(centre(&e), SECOND_MIDDLE, "the new selection's middle");
}

/// AS-07: Polygons -> Vertices -> Polygons resets.
#[test]
fn as07_a_selection_mode_change_resets() {
    let mut e = editor(Tool::Rotate);
    place(&mut e);
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    if e.session.live.is_none() {
        e.dispatch(Command::Activate(Tool::Rotate)).unwrap();
    }
    close(centre(&e), FIRST_MIDDLE, "after the mode round trip");
}

/// AS-07: Automatic -> Selection -> Automatic resets.
#[test]
fn as07_an_action_center_change_resets() {
    let mut e = editor(Tool::Rotate);
    place(&mut e);
    e.dispatch(Command::ActionContext(SELECTION)).unwrap();
    e.dispatch(Command::ActionContext(AUTOMATIC)).unwrap();
    close(centre(&e), FIRST_MIDDLE, "back under Automatic");
}

/// AS-07: Cmd+Z right after a placement leaves the centre on the
/// selection's middle (what the undo itself undoes is open, AS-Q4).
#[test]
fn as07_undo_after_a_placement_resets() {
    let mut e = editor(Tool::Rotate);
    // Something to undo: a finished Rotate step.
    let turned = Parameters {
        delta: dvec3(0., 0., 10.),
        ..e.session.live.as_ref().unwrap().params.clone()
    };
    e.dispatch(Command::Preview(turned)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Activate(Tool::Rotate)).unwrap();
    place(&mut e);
    e.dispatch(Command::Undo).unwrap();
    if e.session.live.is_none() {
        e.dispatch(Command::Activate(Tool::Rotate)).unwrap();
    }
    let middle = e.selection_centre().unwrap();
    close(centre(&e), middle, "back on the selection's middle");
}

/// AS-08: a transform done with the tool keeps the placed centre; it does
/// not jump to the moved selection's middle.
#[test]
fn as08_a_transform_with_the_tool_keeps_the_placed_centre() {
    for tool in [Tool::Rotate, Tool::Scale] {
        let mut e = editor(tool);
        place(&mut e);
        let live = e.session.live.as_ref().unwrap();
        let params = match tool {
            Tool::Rotate => Parameters {
                delta: dvec3(0., 0., 30.),
                ..live.params.clone()
            },
            _ => Parameters {
                delta: DVec3::splat(1.5),
                ..live.params.clone()
            },
        };
        e.dispatch(Command::Preview(params)).unwrap();
        e.dispatch(Command::CommitViewportTransformStep).unwrap();
        assert_eq!(e.session.live.as_ref().map(|l| l.tool), Some(tool));
        close(centre(&e), PLACED, &format!("{tool:?} after its drag"));
    }
    // Move: the handle travels with what it moved (its own rule), but it
    // never goes back to the selection's middle.
    let mut e = editor(Tool::Move);
    place(&mut e);
    let moved = dvec3(0.5, 0., 0.);
    let params = Parameters {
        delta: moved,
        ..e.session.live.as_ref().unwrap().params.clone()
    };
    e.dispatch(Command::Preview(params)).unwrap();
    e.dispatch(Command::CommitViewportTransformStep).unwrap();
    close(centre(&e), PLACED + moved, "Move after its drag");
}
