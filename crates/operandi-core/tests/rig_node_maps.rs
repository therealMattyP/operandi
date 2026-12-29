//! Node graph 2.2a (#1394): item nodes' channel maps on the rig level
//! (NG-17..17d), through `operandi.graph.map`.
use operandi_core::rigging::rig_node_maps::map_of;
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("headless")
}

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = line(e, text) {
        panic!("{text}: {err}");
    }
}

fn refused(e: &mut Editor, text: &str) -> String {
    let before = e.scene.animation.rig.clone();
    let err = line(e, text).unwrap_err();
    assert_eq!(
        e.scene.animation.rig, before,
        "a refusal changes nothing: {err}"
    );
    err
}

fn item(e: &mut Editor) -> u64 {
    e.scene.new_mesh().unwrap();
    e.scene.items.last().unwrap().id
}

fn ports(e: &Editor, id: u64) -> (Vec<String>, Vec<String>) {
    let s = rig_schematic::build(&e.scene);
    s.nodes
        .iter()
        .find(|n| n.key == format!("item:{id}"))
        .map(|n| (n.inputs.clone(), n.outputs.clone()))
        .unwrap_or_default()
}

#[test]
fn ng17_a_mapped_channel_is_a_port_with_a_direction_on_every_page() {
    let mut e = Editor::default();
    let a = item(&mut e);
    assert_eq!(ports(&e, a), (vec![], vec![]), "no node before a map");
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{a} channel:pos as:input"),
    );
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{a} channel:rot.Y as:output"),
    );
    assert_eq!(ports(&e, a), (vec!["pos".into()], vec!["rot.Y".into()]));
    // Saved on the rig, not on a page (NG-17a); the query shows its type.
    assert_eq!(e.scene.animation.rig.node_maps.len(), 1);
    let q = command_exec::answer(&e, "operandi.rig.schematic", &Default::default())
        .unwrap()
        .unwrap();
    assert!(q.contains("\"pos\":\"vector3\""), "{q}");
    // The other side is added beside it (NG-17b).
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{a} channel:pos as:output"),
    );
    assert_eq!(
        ports(&e, a),
        (vec!["pos".into()], vec!["rot.Y".into(), "pos".into()])
    );
}

#[test]
fn ng34_mapping_refusals_say_why_and_change_nothing() {
    let mut e = Editor::default();
    let a = item(&mut e);
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{a} channel:pos as:input"),
    );
    let err = refused(
        &mut e,
        &format!("operandi.graph.map node:item:{a} channel:pos.X as:input"),
    );
    assert!(err.contains("already mapped"), "{err}");
    let err = refused(
        &mut e,
        &format!("operandi.graph.map node:item:{a} channel:bogus as:input"),
    );
    assert!(err.contains("has no channel bogus"), "{err}");
    let err = refused(
        &mut e,
        &format!("operandi.graph.map node:item:{a} channel:scl as:none"),
    );
    assert!(err.contains("isn't mapped"), "{err}");
    let err = refused(
        &mut e,
        &format!("operandi.graph.map node:item:{a}#2 channel:scl as:input"),
    );
    assert!(err.contains("One node per item"), "{err}");
    let err = refused(
        &mut e,
        "operandi.graph.map node:item:999 channel:pos as:input",
    );
    assert!(err.contains("No item 999"), "{err}");
    let err = refused(
        &mut e,
        &format!("operandi.graph.map level:material node:item:{a} channel:pos as:input"),
    );
    assert!(err.contains("Only the rig level"), "{err}");
    let err = refused(
        &mut e,
        &format!("operandi.graph.map node:item:{a} channel:pos as:output side:input"),
    );
    assert!(err.contains("only goes with as:none"), "{err}");
}

/// NG-17b: a channel is an input and an output at once, wired or not; each
/// side comes off alone, and only a real loop is refused.
#[test]
fn ng17b_a_channel_is_both_an_input_and_an_output() {
    let mut e = Editor::default();
    let (a, b, c) = (item(&mut e), item(&mut e), item(&mut e));
    // a's pos.X drives b's scl.Z, whose output drives c's pos.Y.
    ok(
        &mut e,
        &format!("operandi.rig.linkAdd driven:{b}:scl.Z driver:{a}:pos.X"),
    );
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{b} channel:scl.Z as:output"),
    );
    ok(
        &mut e,
        &format!("operandi.rig.linkAdd driven:{c}:pos.Y driver:{b}:scl.Z"),
    );
    let sides = |e: &Editor| {
        let (ins, outs) = ports(e, b);
        let has = |l: Vec<String>| l.iter().any(|p| p == "scl.Z");
        (has(ins), has(outs))
    };
    assert_eq!(sides(&e), (true, true));
    // Bringing it back into where it came from is a loop.
    let steps = e.history.undo.len();
    refused(
        &mut e,
        &format!("operandi.rig.linkAdd driven:{a}:pos.X driver:{b}:scl.Z"),
    );
    assert_eq!(e.history.undo.len(), steps);
    // Its output comes off with its wire; its input stays wired.
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{b} channel:scl.Z as:none side:output"),
    );
    assert_eq!(e.history.undo.len(), steps + 1);
    assert_eq!(sides(&e), (true, false));
    assert_eq!(e.scene.animation.rig.pieces.len(), 1);
    let err = refused(
        &mut e,
        &format!("operandi.graph.map node:item:{b} channel:scl.Z as:none side:output"),
    );
    assert!(err.contains("isn't an output"), "{err}");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(sides(&e), (true, true));
    // Without wires, mapping the other side adds it; none takes both off.
    for side in ["input", "output"] {
        ok(
            &mut e,
            &format!("operandi.graph.map node:item:{a} channel:rot.Y as:{side}"),
        );
    }
    let map = map_of(&e.scene, a).expect("a's map").clone();
    assert_eq!(
        (map.inputs, map.outputs),
        (vec!["rot.Y".into()], vec!["rot.Y".into()])
    );
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{a} channel:rot.Y as:none"),
    );
    assert!(map_of(&e.scene, a).is_none());
}

#[test]
fn ng17a_unmapping_a_wired_channel_removes_its_wires_in_one_step() {
    let mut e = Editor::default();
    let a = item(&mut e);
    let b = item(&mut e);
    let c = item(&mut e);
    ok(
        &mut e,
        &format!("operandi.rig.linkAdd driven:{b}:scl.Z driver:{a}:pos.X"),
    );
    ok(
        &mut e,
        &format!("operandi.rig.constrain kind:position items:{c} targets:{a},{b}"),
    );
    let p = e.scene.animation.rig.pieces[1].id;
    let steps = e.history.undo.len();
    // a's pos.X feeds the link and a's world feeds the constraint: unmap
    // world takes only the constraint's target wire.
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{a} channel:world as:none"),
    );
    assert_eq!(e.history.undo.len(), steps + 1);
    assert_eq!(e.scene.animation.rig.piece(p).unwrap().targets, [b]);
    assert_eq!(e.scene.animation.rig.pieces.len(), 2, "the link stays");
    // The constraint's own wire into c is locked (Q5): unmapping it refuses.
    let err = refused(
        &mut e,
        &format!("operandi.graph.map node:item:{c} channel:world as:none"),
    );
    assert!(err.contains("makes itself"), "{err}");
    // Unmapping pos.X removes the link (a link goes with its wire).
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{a} channel:pos.X as:none"),
    );
    assert_eq!(e.scene.animation.rig.pieces.len(), 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        e.scene.animation.rig.pieces.len(),
        2,
        "undo brings the link back"
    );
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.animation.rig.pieces.len(), 1);
}

#[test]
fn ng17a_maps_undo_redo_and_save_reopen_agree() {
    let mut e = Editor::default();
    let a = item(&mut e);
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{a} channel:pos as:input"),
    );
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{a} channel:pos as:none"),
    );
    assert!(
        e.scene.animation.rig.node_maps.is_empty(),
        "an empty map goes"
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.animation.rig.node_maps[0].inputs, ["pos"]);
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.animation.rig, e.scene.animation.rig);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.animation.rig.node_maps.is_empty());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(ports(&e, a).0, ["pos"]);
}
