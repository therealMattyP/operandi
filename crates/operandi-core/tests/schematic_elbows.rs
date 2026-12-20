//! Node graph 1.8 (#1390): wire elbows on Schematic pages (NG-135c,
//! NG-184b).
use operandi_core::rigging::schematic_elbows::{self, Placed, route, wire_key};
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn refused(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err(text)
}

/// One item on one workspace; returns the workspace.
fn page(e: &mut Editor) -> u64 {
    e.scene.new_mesh().unwrap();
    let a = e.scene.items.last().unwrap().id;
    ok(
        e,
        &format!("operandi.rig.workspaceAdd name:Main place:{{item:{a}@0/0}}"),
    );
    e.scene.animation.rig.workspaces.last().unwrap().id
}

fn version(e: &Editor) -> serde_json::Value {
    let saved: serde_json::Value =
        serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    saved["version"].clone()
}

const KEY: &str = "item:1|world>piece:2|target";

#[test]
fn ng184b_elbows_are_set_moved_and_cleared_one_undo_step_each() {
    let mut e = Editor::default();
    let ws = page(&mut e);
    let rig = e.scene.animation.rig.pieces.clone();
    let undo = e.history.undo.len();
    ok(
        &mut e,
        &format!("operandi.graph.wireElbows workspace:{ws} wire:{{{KEY}}} points:{{10/20,30/-40}}"),
    );
    assert_eq!(
        schematic_elbows::elbows(&e.scene, ws, KEY),
        &[[10., 20.], [30., -40.]]
    );
    assert_eq!(e.history.undo.len(), undo + 1);
    ok(
        &mut e,
        &format!("operandi.graph.wireElbows workspace:{ws} wire:{{{KEY}}} points:{{15/20}}"),
    );
    assert_eq!(schematic_elbows::elbows(&e.scene, ws, KEY), &[[15., 20.]]);
    ok(
        &mut e,
        &format!("operandi.graph.wireElbows workspace:{ws} wire:{{{KEY}}}"),
    );
    assert!(schematic_elbows::elbows(&e.scene, ws, KEY).is_empty());
    assert_eq!(e.history.undo.len(), undo + 3);
    // Layout only: the rig is untouched.
    assert_eq!(e.scene.animation.rig.pieces, rig);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(schematic_elbows::elbows(&e.scene, ws, KEY), &[[15., 20.]]);
}

#[test]
fn ng135c_elbows_save_as_149_and_reopen() {
    let mut e = Editor::default();
    let ws = page(&mut e);
    let before = version(&e);
    assert_ne!(before, 149);
    ok(
        &mut e,
        &format!("operandi.graph.wireElbows workspace:{ws} wire:{{{KEY}}} points:{{1/2}}"),
    );
    assert_eq!(version(&e), 149);
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.animation.rig, e.scene.animation.rig);
    ok(
        &mut e,
        &format!("operandi.graph.wireElbows workspace:{ws} wire:{{{KEY}}} points:{{}}"),
    );
    assert_eq!(version(&e), before, "no elbows, the older number");
}

#[test]
fn ng184b_bad_elbow_commands_are_refused_and_change_nothing() {
    let mut e = Editor::default();
    let ws = page(&mut e);
    let undo = e.history.undo.len();
    assert!(
        refused(
            &mut e,
            &format!("operandi.graph.wireElbows workspace:999 wire:{{{KEY}}} points:{{1/2}}")
        )
        .contains("999")
    );
    assert!(
        refused(
            &mut e,
            &format!("operandi.graph.wireElbows workspace:{ws} wire:nope points:{{1/2}}")
        )
        .contains("nope")
    );
    assert!(
        refused(
            &mut e,
            &format!("operandi.graph.wireElbows workspace:{ws} wire:{{{KEY}}} points:{{1-2}}")
        )
        .contains("1-2")
    );
    assert_eq!(e.history.undo.len(), undo);
}

#[test]
fn ng135c_a_wire_key_names_both_ends() {
    let k = wire_key("item:1", "world", "piece:2", "target");
    assert_eq!(k, KEY);
    assert_eq!(
        schematic_elbows::parse_wire_key(&k),
        Some(("item:1", "world", "piece:2", "target"))
    );
}

fn placed(key: &str, x: f32, y: f32) -> Placed<'_> {
    Placed {
        key,
        rect: [x, y, 100., 40.],
    }
}

#[test]
fn ng135c_arrange_routes_round_a_node_in_the_way_and_not_a_clear_wire() {
    let (a, b, c) = (
        placed("a", 0., 0.),
        placed("b", 400., 0.),
        placed("c", 200., 0.),
    );
    assert!(route(&a, &b, &[placed("a", 0., 0.), placed("b", 400., 0.)], false).is_empty());
    let nodes = [
        placed("a", 0., 0.),
        placed("b", 400., 0.),
        placed("c", 200., 0.),
    ];
    let points = route(&a, &b, &nodes, false);
    assert_eq!(points.len(), 2, "{points:?}");
    let lane = points[0][1];
    assert_eq!(points[1][1], lane, "one lane");
    assert!(
        lane < c.rect[1] || lane > c.rect[1] + c.rect[3],
        "passes the node: {lane}"
    );
    // The same, flowing down: the lane is a column.
    let down = |k, y| Placed {
        key: k,
        rect: [0., y, 40., 100.],
    };
    let (a, b) = (down("a", 0.), down("b", 400.));
    let nodes = [down("a", 0.), down("b", 400.), down("c", 200.)];
    let points = route(&a, &b, &nodes, true);
    assert_eq!(points.len(), 2, "{points:?}");
    assert_eq!(points[0][0], points[1][0]);
    assert!(points[0][0] < 0. || points[0][0] > 40.);
}
