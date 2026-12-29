//! Whole wires, open rows and blocked parts (NG-27..29b, NG-120, NG-121).
use super::*;
use crate::Command;

/// Two meshes, both on one saved page: the editor, their ids, the page.
fn two() -> (Editor, u64, u64, u64) {
    let mut e = Editor::default();
    let mut ids = vec![];
    for _ in 0..2 {
        e.dispatch(Command::NewMesh).unwrap();
        ids.push(e.scene.items.last().unwrap().id);
    }
    let (a, b) = (ids[0], ids[1]);
    run(&mut e, "operandi.rig.workspaceAdd name:{Page}").unwrap();
    let ws = e.scene.animation.rig.workspaces[0].id;
    let place =
        format!("operandi.rig.schematicPlace workspace:{ws} place:{{item:{a}@0/0,item:{b}@300/0}}");
    run(&mut e, &place).unwrap();
    (e, a, b, ws)
}

fn run(e: &mut Editor, line: &str) -> Result<(), String> {
    let out = crate::command_line::run_line(e, line).expect("headless");
    out.map(|_| ())
}

fn connect(e: &mut Editor, a: u64, b: u64, port: &str) -> Result<(), String> {
    run(
        e,
        &format!("operandi.graph.connect from:item:{a}.{port} to:item:{b}.{port}"),
    )
}

fn wires(e: &Editor) -> Vec<(String, String)> {
    let model = crate::rig_schematic::build(&e.scene);
    let ends = |w: &Wire| (w.from_port.clone(), w.to_port.clone());
    model.wires.iter().map(ends).collect()
}

fn node(e: &Editor, ws: u64, id: u64) -> Node {
    let view = schematic_pages::page(&e.scene, PageId::Saved(ws), &Metrics::default());
    let key = format!("item:{id}");
    view.schematic
        .nodes
        .into_iter()
        .find(|n| n.key == key)
        .unwrap()
}

fn whole() -> Vec<(String, String)> {
    vec![("pos".into(), "pos".into())]
}

#[test]
fn ng29a_three_matching_links_are_one_whole_wire() {
    let (mut e, a, b, ws) = two();
    for axis in ["X", "Y"] {
        connect(&mut e, a, b, &format!("pos.{axis}")).unwrap();
    }
    assert_eq!(wires(&e).len(), 2);
    connect(&mut e, a, b, "pos.Z").unwrap();
    assert_eq!(wires(&e), whole());
    assert_eq!(e.scene.animation.rig.pieces.len(), 3, "the links stay");
    assert_eq!(node(&e, ws, a).outputs, ["pos"]);
    assert_eq!(node(&e, ws, b).inputs, ["pos"]);
    // Cutting it takes all three, one undo step.
    run(
        &mut e,
        &format!("operandi.graph.disconnect to:item:{b}.pos"),
    )
    .unwrap();
    assert!(e.scene.animation.rig.pieces.is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(wires(&e), whole());
}

#[test]
fn ng29a_crossed_parts_are_not_a_whole_wire() {
    let (mut e, a, b, _) = two();
    for (from, to) in [("X", "Y"), ("Y", "X"), ("Z", "Z")] {
        let line = format!("operandi.graph.connect from:item:{a}.pos.{from} to:item:{b}.pos.{to}");
        run(&mut e, &line).unwrap();
    }
    assert_eq!(wires(&e).len(), 3);
}

#[test]
fn ng29a_a_whole_wire_blocks_its_parts_and_replaces_theirs() {
    let (mut e, a, b, _) = two();
    let part = format!("operandi.graph.connect from:item:{a}.rot.X to:item:{b}.pos.X");
    run(&mut e, &part).unwrap();
    connect(&mut e, a, b, "pos").unwrap();
    assert_eq!(wires(&e), whole(), "the part's wire went");
    let before = e.scene.clone();
    let why = run(&mut e, &part).unwrap_err();
    assert!(why.contains("pos.X is part of pos"), "{why}");
    assert_eq!(e.scene, before);
}

#[test]
fn ng120_a_composed_port_opens_and_closes_with_the_page() {
    let (mut e, a, b, ws) = two();
    connect(&mut e, a, b, "pos").unwrap();
    let split = format!("operandi.graph.split workspace:{ws} nodes:item:{b} port:pos");
    run(&mut e, &split).unwrap();
    assert_eq!(node(&e, ws, b).inputs, ["pos", "pos.X", "pos.Y", "pos.Z"]);
    assert!(node(&e, ws, b).value_w > 0., "the parts show values");
    let bytes = crate::persistence::encode(&e.scene).unwrap();
    let back = crate::persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.animation.rig.workspaces,
        e.scene.animation.rig.workspaces
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(node(&e, ws, b).inputs, ["pos"]);
    assert_eq!(wires(&e), whole(), "layout only");
    let wrong = format!("operandi.graph.split workspace:{ws} nodes:item:{b} port:scl");
    assert!(run(&mut e, &wrong).is_err());
}

#[test]
fn ng29c_a_port_with_a_wired_part_starts_open() {
    let (mut e, a, b, ws) = two();
    run(
        &mut e,
        &format!("operandi.graph.map node:item:{b} channel:{{pos}} as:input"),
    )
    .unwrap();
    assert_eq!(node(&e, ws, b).inputs, ["pos"]);
    connect(&mut e, a, b, "pos.Y").unwrap();
    assert_eq!(node(&e, ws, b).inputs, ["pos", "pos.X", "pos.Y", "pos.Z"]);
    run(
        &mut e,
        &format!("operandi.graph.split workspace:{ws} nodes:item:{b} on:false"),
    )
    .unwrap();
    assert_eq!(node(&e, ws, b).inputs, ["pos"]);
}
