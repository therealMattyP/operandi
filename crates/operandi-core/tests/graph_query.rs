//! Node graph 1.9 (#1391): the reading commands on the rig level
//! (page 06 section 3.1 and section 4): `operandi.graph.levels`,
//! `query`, `kinds`, `types` and `canConnect`.
use operandi_core::rig_schematic;
use operandi_core::*;
use serde_json::Value;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("headless")
}

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = line(e, text) {
        panic!("{text}: {err}");
    }
}

/// A query's JSON; the scene and the undo history stay as they were.
fn read(e: &mut Editor, text: &str) -> Value {
    let (rig, undo) = (e.scene.animation.rig.clone(), e.history.undo.len());
    let answer = line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"));
    assert_eq!(e.scene.animation.rig, rig, "{text} changes nothing");
    assert_eq!(e.history.undo.len(), undo, "{text} is no undo step");
    serde_json::from_str(&answer.expect("an answer")).unwrap()
}

/// Items a and b, and a Math piece fed from a's pos.X driving b's
/// rot.Y. Returns [a, b, piece] keys.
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
    [
        format!("item:{a}"),
        format!("item:{b}"),
        format!("piece:{piece}"),
    ]
}

fn node<'a>(q: &'a Value, key: &str) -> &'a Value {
    q["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["key"] == key)
        .unwrap_or_else(|| panic!("{key} in {q}"))
}

fn has_wire(q: &Value, from: &str, to: &str) -> bool {
    q["wires"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w["from"] == from && w["to"] == to)
}

#[test]
fn ng371_the_query_lists_nodes_typed_ports_and_wires_as_the_schematic_builds_them() {
    let mut e = Editor::default();
    let [a, b, p] = rig(&mut e);
    let q = read(&mut e, "operandi.graph.query level:rig");
    assert_eq!(q["level"], "rig");
    assert_eq!(q["domain"], "rigging");
    // NG-402: the same nodes the Schematic's model has.
    let model = rig_schematic::build(&e.scene);
    let keys: Vec<&str> = q["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["key"].as_str().unwrap())
        .collect();
    let built: Vec<&str> = model.nodes.iter().map(|n| n.key.as_str()).collect();
    assert_eq!(keys, built);
    assert_eq!(node(&q, &a)["kind"], "item");
    let math = node(&q, &p);
    assert_eq!(math["kind"], "mod.math");
    assert_eq!(math["parent"], "top");
    let input = &math["inputs"][0];
    assert_eq!(input["type"], "number");
    assert_eq!(input["bind"], "channel");
    assert_eq!(
        input["channel"],
        format!("{p}.{}", input["name"].as_str().unwrap())
    );
    assert!(
        has_wire(&q, &format!("{a}.pos.X"), &format!("{p}.A")),
        "{q}"
    );
    assert!(
        has_wire(&q, &format!("{p}.out"), &format!("{b}.rot.Y")),
        "{q}"
    );
    assert!(q.get("page").is_none(), "no page, no layout");
    assert!(math.get("layout").is_none());
    // nodes: limits the reply (NG-372).
    let only = read(&mut e, &format!("operandi.graph.query nodes:{a}"));
    assert_eq!(only["nodes"].as_array().unwrap().len(), 1);
    assert!(has_wire(&only, &format!("{a}.pos.X"), &format!("{p}.A")));
    assert!(!has_wire(&only, &format!("{p}.out"), &format!("{b}.rot.Y")));
}

#[test]
fn ng361_a_page_is_named_by_id_name_or_address_and_gives_the_layout() {
    let mut e = Editor::default();
    let [a, _, _] = rig(&mut e);
    ok(
        &mut e,
        &format!("operandi.rig.workspaceAdd name:Arms place:{{{a}@40/-20}}"),
    );
    let ws = e.scene.animation.rig.workspaces.last().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.graph.pin workspace:{ws} nodes:{a}"),
    );
    for page in [format!("{ws}"), "Arms".into(), "rig/Arms".into()] {
        let q = read(&mut e, &format!("operandi.graph.query page:{page}"));
        assert_eq!(q["page"], "rig/Arms");
        let layout = &node(&q, &a)["layout"];
        assert_eq!(
            (layout["along"].as_f64(), layout["across"].as_f64()),
            (Some(40.), Some(-20.))
        );
        assert_eq!(layout["pinned"], true);
        assert!(q["stubs"].is_array());
    }
    let err = line(&mut e, "operandi.graph.query page:Legs").unwrap_err();
    assert!(err.contains("Legs") && err.contains("Arms"), "{err}");
}

#[test]
fn ng360_other_levels_are_refused_until_they_join_the_model() {
    let mut e = Editor::default();
    for cmd in ["query", "kinds", "types"] {
        let err = line(&mut e, &format!("operandi.graph.{cmd} level:mesh:4")).unwrap_err();
        assert!(err.contains("mesh:4"), "{err}");
    }
    // Material levels are on the model (#1398, tests/material_graph.rs);
    // one that names no Material Group is refused.
    let err = line(&mut e, "operandi.graph.query level:material:999").unwrap_err();
    assert!(err.contains("999"), "{err}");
}

#[test]
fn ng50_levels_list_the_rig_and_its_pages() {
    let mut e = Editor::default();
    let empty = read(&mut e, "operandi.graph.levels");
    assert_eq!(empty[0]["level"], "rig");
    assert_eq!(empty[0]["pages"][0], "rig/Workspace");
    let [a, _, _] = rig(&mut e);
    ok(
        &mut e,
        &format!("operandi.rig.workspaceAdd name:Arms place:{{{a}@0/0}}"),
    );
    let levels = read(&mut e, "operandi.graph.levels");
    let pages = levels[0]["pages"].as_array().unwrap();
    assert!(pages.contains(&Value::from("rig/Arms")), "{levels}");
}

#[test]
fn ng170_kinds_are_the_add_menus_with_their_ports() {
    let mut e = Editor::default();
    let kinds = read(&mut e, "operandi.graph.kinds level:rig");
    let list = kinds.as_array().unwrap();
    assert_eq!(list[0]["kind"], "item");
    let math = list.iter().find(|k| k["kind"] == "mod.math").expect("Math");
    assert_eq!(math["name"], "Math");
    assert!(!math["inputs"].as_array().unwrap().is_empty(), "{math}");
    assert_eq!(math["outputs"][0]["type"], "number");
    assert_eq!(list.len(), 1 + operandi_core::rig::MODIFIERS.len());
}

#[test]
fn ng21_types_list_components_and_what_connects() {
    let mut e = Editor::default();
    let types = read(&mut e, "operandi.graph.types");
    let ty = |name: &str| {
        types
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["type"] == name)
            .unwrap_or_else(|| panic!("{name}"))
            .clone()
    };
    let v3 = ty("vector3");
    let names: Vec<&str> = v3["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["x", "y", "z"]);
    assert!(
        ty("number")["connectsTo"]
            .as_array()
            .unwrap()
            .contains(&Value::from("number"))
    );
}

#[test]
fn ng403_can_connect_answers_with_the_schematics_line_or_reason() {
    let mut e = Editor::default();
    let [a, b, p] = rig(&mut e);
    let (ida, idb) = (&a[5..], &b[5..]);
    // A channel to a channel: a link.
    let yes = read(
        &mut e,
        &format!("operandi.graph.canConnect from:{a}.pos.Y to:{b}.pos.Z"),
    );
    assert_eq!(yes["ok"], true);
    assert_eq!(
        yes["line"],
        format!("operandi.rig.linkAdd driven:{idb}:pos.Z driver:{ida}:pos.Y")
    );
    assert!(yes["replaces"].is_null());
    // Into the Math input a's pos.X already feeds: it would replace it.
    let swap = read(
        &mut e,
        &format!("operandi.graph.canConnect from:{a}.pos.Z to:{p}.A"),
    );
    assert_eq!(swap["ok"], true);
    assert_eq!(swap["replaces"], format!("{a}.pos.X"));
    // The same wire again.
    let same = read(
        &mut e,
        &format!("operandi.graph.canConnect from:{a}.pos.X to:{p}.A"),
    );
    assert_eq!(same["ok"], false);
    assert_eq!(same["reason"], "Those ports are already wired");
    // The canvas's own refusal words.
    let no = read(
        &mut e,
        &format!("operandi.graph.canConnect from:{p}.out to:{p}.A"),
    );
    assert_eq!(no["ok"], false);
    assert_eq!(no["reason"], "Wire pieces through an item's channels");
    let err = line(
        &mut e,
        &format!("operandi.graph.canConnect from:{a} to:{p}.A"),
    )
    .unwrap_err();
    assert!(err.contains("<node>.<port>"), "{err}");
}

fn port<'a>(q: &'a Value, key: &str, side: &str, name: &str) -> &'a Value {
    node(q, key)[side]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("{key}.{name} in {q}"))
}

#[test]
fn ng371a_ports_give_their_own_value_and_live_only_when_asked() {
    let mut e = Editor::default();
    let [a, b, p] = rig(&mut e);
    ok(
        &mut e,
        &format!("operandi.graph.set port:{a}.pos.X value:2"),
    );
    let q = read(&mut e, "operandi.graph.query");
    assert_eq!(port(&q, &a, "outputs", "pos.X")["value"], 2.0);
    assert!(port(&q, &a, "outputs", "pos.X").get("live").is_none());
    // A rig piece's ports have no own value.
    assert!(port(&q, &p, "inputs", "A").get("value").is_none());
    let live = read(&mut e, "operandi.graph.query live:true");
    // The Math input carries what feeds it: a's pos.X.
    assert_eq!(port(&live, &p, "inputs", "A")["live"], 2.0);
    // b's rot.Y is driven: its live value comes from the rig (NG-18).
    assert!(port(&live, &b, "inputs", "rot.Y")["live"].is_number());
}

#[test]
fn ng362a_nodes_by_name_in_reading_commands() {
    let mut e = Editor::default();
    let [a, b, p] = rig(&mut e);
    let ids: Vec<u64> = [&a, &b].iter().map(|k| k[5..].parse().unwrap()).collect();
    for (id, name) in ids.iter().zip(["Arm", "Hand"]) {
        e.scene.items.iter_mut().find(|i| i.id == *id).unwrap().name = name.into();
    }
    let q = read(&mut e, "operandi.graph.query nodes:{name:Arm}");
    assert_eq!(q["nodes"].as_array().unwrap().len(), 1);
    assert_eq!(node(&q, &a)["name"], "Arm");
    let check = read(
        &mut e,
        &format!("operandi.graph.canConnect from:{{name:Arm.pos.Z}} to:{p}.A"),
    );
    assert_eq!(check["replaces"], format!("{a}.pos.X"), "{check}");
    let err = line(&mut e, "operandi.graph.query nodes:{name:Leg}").unwrap_err();
    assert!(err.contains("No node is named Leg"), "{err}");
    e.scene
        .items
        .iter_mut()
        .find(|i| i.id == ids[1])
        .unwrap()
        .name = "Arm".into();
    let err = line(&mut e, "operandi.graph.query nodes:{name:Arm}").unwrap_err();
    assert!(err.contains("Several nodes are named Arm"), "{err}");
    assert!(err.contains(&a) && err.contains(&b), "{err}");
}
