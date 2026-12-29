//! Node graph 1.9b (#1391): the `graph.*` data and layout edits on the rig
//! level (page 06 sections 3.2 and 3.3). Each runs today's rig commands
//! as one undo step named after the edit (NG-354); a refusal changes
//! nothing (NG-355).
use operandi_core::rigging::schematic_pages::Workspace;
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("headless")
}

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = line(e, text) {
        panic!("{text}: {err}");
    }
}

/// The edit `text` adds exactly one undo step, named `label`.
fn step(e: &mut Editor, text: &str, label: &str) {
    let before = e.history.undo.len();
    ok(e, text);
    assert_eq!(e.history.undo.len(), before + 1, "{text}: one undo step");
    assert_eq!(e.history.undo.last().unwrap().label, label);
}

/// The edit `text` is refused and changes nothing; returns the reason.
fn refused(e: &mut Editor, text: &str) -> String {
    let (rig, undo, redo) = (
        e.scene.animation.rig.clone(),
        e.history.undo.len(),
        e.history.redo.len(),
    );
    let err = line(e, text).expect_err(text);
    assert_eq!(e.scene.animation.rig, rig, "{text} changes nothing");
    assert_eq!(e.history.undo.len(), undo, "{text} is no undo step");
    assert_eq!(e.history.redo.len(), redo, "{text} leaves redo as it was");
    err
}

/// Items a and b, a Math piece fed from a's pos.X driving b's rot.Y, and
/// a page Main with a and b on it. Returns [a, b, piece] keys.
fn rig(e: &mut Editor) -> [String; 3] {
    for _ in 0..2 {
        e.scene.new_mesh().unwrap();
    }
    let ids: Vec<u64> = e.scene.items.iter().map(|i| i.id).collect();
    let (a, b) = (ids[ids.len() - 2], ids[ids.len() - 1]);
    ok(e, &format!("operandi.rig.modifierAdd kind:math item:{b}"));
    let piece = e.scene.animation.rig.pieces.last().unwrap().id;
    ok(
        e,
        &format!("operandi.rig.modifierSet piece:{piece} inputs:A={a}:pos.X"),
    );
    ok(
        e,
        &format!("operandi.rig.modifierSet piece:{piece} output:{b}:rot.Y"),
    );
    ok(
        e,
        &format!("operandi.rig.workspaceAdd name:Main place:{{item:{a}@0/0,item:{b}@400/0}}"),
    );
    [
        format!("item:{a}"),
        format!("item:{b}"),
        format!("piece:{piece}"),
    ]
}

fn page<'a>(e: &'a Editor, name: &str) -> &'a Workspace {
    e.scene
        .animation
        .rig
        .workspaces
        .iter()
        .find(|w| w.name == name)
        .unwrap_or_else(|| panic!("page {name}"))
}

fn at(e: &Editor, name: &str, key: &str) -> Option<[f32; 2]> {
    page(e, name)
        .nodes
        .iter()
        .find(|p| p.key == key)
        .map(|p| [p.x, p.y])
}

/// The Math piece's input A source, as `item:channel`.
fn input_a(e: &Editor, piece: &str) -> Option<String> {
    let q = line_answer(e, &format!("operandi.graph.query nodes:{{{piece}}}"));
    q["wires"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["to"] == format!("{piece}.A"))
        .map(|w| w["from"].as_str().unwrap().to_owned())
}

fn line_answer(e: &Editor, text: &str) -> serde_json::Value {
    let mut copy = e.clone();
    let answer = line(&mut copy, text).unwrap().expect("an answer");
    serde_json::from_str(&answer).unwrap()
}

#[test]
fn ng170_add_makes_a_piece_on_the_page_as_one_step_and_undo_takes_it_away() {
    let mut e = Editor::default();
    rig(&mut e);
    let key = format!("piece:{}", e.scene.next_id);
    let pieces = e.scene.animation.rig.pieces.len();
    step(
        &mut e,
        "operandi.graph.add level:rig kind:clamp page:Main along:320 across:80",
        "Add Node",
    );
    assert_eq!(e.scene.animation.rig.pieces.len(), pieces + 1);
    assert_eq!(
        e.scene.animation.rig.pieces.last().unwrap().kind,
        "mod.clamp"
    );
    assert_eq!(at(&e, "Main", &key), Some([320., 80.]));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.animation.rig.pieces.len(), pieces);
    assert_eq!(at(&e, "Main", &key), None);
    // NG-355: refusals say why and change nothing.
    let err = refused(&mut e, "operandi.graph.add kind:spline page:Main");
    assert!(err.contains("isn't a rig node kind"), "{err}");
    let err = refused(&mut e, "operandi.graph.add kind:math page:Main along:3");
    assert!(err.contains("both along and across"), "{err}");
    let err = refused(&mut e, "operandi.graph.add level:material kind:math");
    assert!(err.contains("isn't on the node graph model"), "{err}");
}

#[test]
fn ng174_add_target_puts_an_items_reference_node_on_a_page() {
    let mut e = Editor::default();
    rig(&mut e);
    e.scene.new_mesh().unwrap();
    let c = format!("item:{}", e.scene.items.last().unwrap().id);
    let err = refused(&mut e, &format!("operandi.graph.add target:{c}"));
    assert!(err.contains("Give page"), "{err}");
    let err = refused(&mut e, "operandi.graph.add target:item:9999 page:Main");
    assert!(err.contains("No node or item"), "{err}");
    let pieces = e.scene.animation.rig.pieces.len();
    step(
        &mut e,
        &format!("operandi.graph.add target:{c} page:rig/Main along:0 across:200"),
        "Add Node",
    );
    assert_eq!(at(&e, "Main", &c), Some([0., 200.]));
    assert_eq!(
        e.scene.animation.rig.pieces.len(),
        pieces,
        "NG-12: no piece"
    );
}

#[test]
fn ng180_connect_wires_and_replaces_the_wire_already_in_the_input() {
    let mut e = Editor::default();
    let [a, _, p] = rig(&mut e);
    assert_eq!(input_a(&e, &p), Some(format!("{a}.pos.X")));
    step(
        &mut e,
        &format!("operandi.graph.connect level:rig from:{a}.pos.Z to:{p}.A"),
        "Connect",
    );
    assert_eq!(input_a(&e, &p), Some(format!("{a}.pos.Z")));
    let err = refused(
        &mut e,
        &format!("operandi.graph.connect from:{a}.pos.Z to:{p}.A"),
    );
    assert_eq!(err, "Those ports are already wired");
    // The same refusal as graph.canConnect and the canvas (NG-34).
    let err = refused(
        &mut e,
        &format!("operandi.graph.connect from:{p}.out to:{p}.A"),
    );
    assert!(!err.is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(input_a(&e, &p), Some(format!("{a}.pos.X")), "one step");
}

#[test]
fn ng184_disconnect_removes_the_wire_into_an_input() {
    let mut e = Editor::default();
    let [_, _, p] = rig(&mut e);
    step(
        &mut e,
        &format!("operandi.graph.disconnect to:{p}.A"),
        "Disconnect",
    );
    assert_eq!(input_a(&e, &p), None);
    let err = refused(&mut e, &format!("operandi.graph.disconnect to:{p}.A"));
    assert!(err.contains("Nothing is wired into"), "{err}");
    let err = refused(&mut e, "operandi.graph.disconnect to:piece7");
    assert!(err.contains("<node>.<port>"), "{err}");
}

#[test]
fn ng220_set_gives_an_item_channel_its_value_and_setting_changes_a_node() {
    let mut e = Editor::default();
    let [a, _, p] = rig(&mut e);
    let id: u64 = a[5..].parse().unwrap();
    step(
        &mut e,
        &format!("operandi.graph.set port:{a}.pos.Z value:0.5"),
        "Set Value",
    );
    let key = animation::ChannelKey::parse(&format!("{id}:pos.Z")).unwrap();
    assert_eq!(animation::read(&e.scene, &key), Some(0.5));
    let err = refused(&mut e, &format!("operandi.graph.set port:{p}.A value:1"));
    assert!(err.contains("no own values"), "{err}");
    step(
        &mut e,
        &format!("operandi.graph.setting node:{p} name:operation value:multiply"),
        "Node Setting",
    );
    let pid: u64 = p[6..].parse().unwrap();
    let piece = e.scene.animation.rig.piece(pid).unwrap();
    assert_eq!(operandi_core::rigging::rig::math_op(piece), "multiply");
    let err = refused(
        &mut e,
        &format!("operandi.graph.setting node:{p} name:expression value:{{a*2}}"),
    );
    assert!(err.contains("setting is operation"), "{err}");
    let err = refused(
        &mut e,
        &format!("operandi.graph.setting node:{a} name:operation value:add"),
    );
    assert!(err.contains("only rig pieces"), "{err}");
}

#[test]
fn ng210_place_remove_from_page_and_arrange_edit_the_page_only() {
    let mut e = Editor::default();
    let [a, b, p] = rig(&mut e);
    let pieces = e.scene.animation.rig.pieces.clone();
    step(
        &mut e,
        &format!(
            "operandi.graph.place page:Main nodes:{{{a},{p}}} along:{{10,200}} across:{{20,40}}"
        ),
        "Place Nodes",
    );
    assert_eq!(at(&e, "Main", &a), Some([10., 20.]));
    assert_eq!(at(&e, "Main", &p), Some([200., 40.]));
    let err = refused(
        &mut e,
        &format!("operandi.graph.place page:Main nodes:{{{a},{p}}} along:{{1}} across:{{1,2}}"),
    );
    assert!(err.contains("one along and one across per node"), "{err}");
    step(
        &mut e,
        &format!("operandi.graph.removeFromPage page:Main nodes:{{{b}}}"),
        "Remove From Page",
    );
    assert_eq!(at(&e, "Main", &b), None);
    step(
        &mut e,
        &format!("operandi.graph.arrange page:Main nodes:{{{a},{p}}}"),
        "Arrange",
    );
    assert_eq!(e.scene.animation.rig.pieces, pieces, "layout only");
    let err = refused(&mut e, "operandi.graph.arrange page:Nowhere");
    assert!(err.contains("No page Nowhere"), "{err}");
}

#[test]
fn ng154_pages_are_added_renamed_and_removed() {
    let mut e = Editor::default();
    rig(&mut e);
    step(&mut e, "operandi.graph.pageAdd name:Arms", "Add Page");
    page(&e, "Arms");
    step(
        &mut e,
        "operandi.graph.pageRename page:Arms name:Legs",
        "Rename Page",
    );
    page(&e, "Legs");
    step(
        &mut e,
        "operandi.graph.pageRemove page:rig/Legs",
        "Remove Page",
    );
    assert!(
        e.scene
            .animation
            .rig
            .workspaces
            .iter()
            .all(|w| w.name != "Legs")
    );
    let err = refused(&mut e, "operandi.graph.pageRemove page:Unplaced");
    assert!(err.contains("isn't a saved page"), "{err}");
}

#[test]
fn ng200_delete_takes_an_item_node_off_the_page_and_deletes_a_piece() {
    let mut e = Editor::default();
    let [a, _, p] = rig(&mut e);
    let items = e.scene.items.len();
    let err = refused(&mut e, &format!("operandi.graph.delete nodes:{{{a}}}"));
    assert!(err.contains("Give page"), "{err}");
    let err = refused(&mut e, "operandi.graph.delete nodes:{piece:9999}");
    assert!(err.contains("No node piece:9999"), "{err}");
    // NG-12: the item's node leaves the page with its wires; the item stays.
    step(
        &mut e,
        &format!("operandi.graph.delete page:Main nodes:{{{a}}}"),
        "Delete",
    );
    assert_eq!(at(&e, "Main", &a), None);
    assert_eq!(e.scene.items.len(), items);
    assert_eq!(input_a(&e, &p), None, "its wire went with it");
    // A piece is deleted for good, with no page needed.
    let pieces = e.scene.animation.rig.pieces.len();
    step(
        &mut e,
        &format!("operandi.graph.delete nodes:{{{p}}}"),
        "Delete",
    );
    assert_eq!(e.scene.animation.rig.pieces.len(), pieces - 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.animation.rig.pieces.len(), pieces);
}

#[test]
fn ng355_an_edit_refused_half_way_is_rolled_back() {
    use operandi_core::rigging::graph_edit::{Start, roll_back};
    let mut e = Editor::default();
    rig(&mut e);
    let (rig_before, undo) = (e.scene.animation.rig.clone(), e.history.undo.len());
    let serial = e.history.history_serial;
    let start = Start::of(&e);
    ok(&mut e, "operandi.rig.workspaceAdd name:A");
    ok(&mut e, "operandi.rig.workspaceAdd name:B");
    roll_back(&mut e, start);
    assert_eq!(e.scene.animation.rig, rig_before);
    assert_eq!(e.history.undo.len(), undo);
    assert!(e.history.redo.is_empty());
    assert_eq!(e.history.history_serial, serial);
}

#[test]
fn ng362a_an_edit_by_name_runs_on_the_key_and_is_recorded_with_it() {
    let mut e = Editor::default();
    let [a, _, p] = rig(&mut e);
    let id: u64 = a[5..].parse().unwrap();
    e.scene.items.iter_mut().find(|i| i.id == id).unwrap().name = "Upper Arm".into();
    step(
        &mut e,
        &format!("operandi.graph.connect from:{{name:Upper Arm.pos.Z}} to:{p}.A"),
        "Connect",
    );
    assert_eq!(input_a(&e, &p), Some(format!("{a}.pos.Z")));
    let recorded = e.history.recorded_as.clone().expect("a keyed line");
    assert!(recorded.contains(&format!("from:{a}.pos.Z")), "{recorded}");
    assert!(!recorded.contains("Upper Arm"), "{recorded}");
    // A line by key needs no other spelling.
    ok(&mut e, &format!("operandi.graph.disconnect to:{p}.A"));
    assert_eq!(e.history.recorded_as, None);
}

#[test]
fn ng180_connect_wires_an_item_no_rig_piece_uses_yet() {
    let mut e = Editor::default();
    let [_, _, p] = rig(&mut e);
    e.scene.new_mesh().unwrap();
    let c = format!("item:{}", e.scene.items.last().unwrap().id);
    let check = line(
        &mut e,
        &format!("operandi.graph.canConnect from:{c}.pos.Y to:{p}.A"),
    )
    .unwrap()
    .unwrap();
    assert!(check.contains("\"ok\":true"), "{check}");
    step(
        &mut e,
        &format!("operandi.graph.connect from:{c}.pos.Y to:{p}.A"),
        "Connect",
    );
    assert_eq!(input_a(&e, &p), Some(format!("{c}.pos.Y")));
}
