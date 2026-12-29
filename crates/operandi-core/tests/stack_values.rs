//! Node graph plan 4.10 and 6.1 (#1858, #1411): a step's values as ports
//! on its Mesh Stack graph, and a rig channel driving one through a rig
//! link drawn on the graph (spec page 05, NG-288b..288d).
use operandi_core::meshop_channels::{self, OpUnit};
use operandi_core::rigging::rig_node_maps;
use operandi_core::*;
use serde_json::Value;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("headless")
}

fn ok(e: &mut Editor, text: &str) -> Option<String> {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"))
}

fn refused(e: &mut Editor, text: &str) -> String {
    match line(e, text) {
        Err(err) => err.to_string(),
        Ok(_) => panic!("{text} should be refused"),
    }
}

fn query(e: &mut Editor, mesh: u64) -> Value {
    serde_json::from_str(&ok(e, &format!("operandi.graph.query level:stack:{mesh}")).unwrap())
        .unwrap()
}

const CUBE: &str = "prim.cube.item";

/// A mesh with one Cube step, a locator, and the step's first count and
/// first plain number value (their keys, without `op<id>.`).
struct Setup {
    e: Editor,
    mesh: u64,
    op: u64,
    locator: u64,
    count: String,
    number: String,
}

fn setup() -> Setup {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let mesh = e.scene.items[0].id;
    e.dispatch(Command::MeshOpCreate(CUBE.into())).unwrap();
    let op = e.scene.item(mesh).unwrap().mesh_stack.as_ref().unwrap().ops[0].id;
    let names = meshop_channels::names(&e.scene, mesh);
    let key = |unit: OpUnit| {
        names
            .iter()
            .find(|c| meshop_channels::unit(&e.scene, mesh, c) == Some(unit))
            .unwrap_or_else(|| panic!("a {unit:?} value in {names:?}"))
            .strip_prefix(&format!("op{op}."))
            .unwrap()
            .to_owned()
    };
    let count = key(OpUnit::Whole);
    let number = names
        .iter()
        .find(|c| {
            matches!(
                meshop_channels::unit(&e.scene, mesh, c),
                Some(OpUnit::Distance | OpUnit::Plain)
            )
        })
        .map(|c| c.strip_prefix(&format!("op{op}.")).unwrap().to_owned())
        .expect("a number value");
    let locator = e.scene.add_locator().unwrap();
    Setup {
        e,
        mesh,
        op,
        locator,
        count,
        number,
    }
}

fn node<'a>(q: &'a Value, key: &str) -> &'a Value {
    q["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["key"] == key)
        .unwrap_or_else(|| panic!("no node {key} in {q}"))
}

fn names(n: &Value, side: &str) -> Vec<String> {
    n[side]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .collect()
}

fn port_type(n: &Value, side: &str, name: &str) -> String {
    n[side]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no port {name} in {n}"))["type"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn has_wire(q: &Value, from: &str, to: &str) -> bool {
    q["wires"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w["from"] == from && w["to"] == to)
}

fn stored(e: &Editor, mesh: u64, op: u64, key: &str) -> f64 {
    meshop_channels::read(&e.scene, mesh, &format!("op{op}.{key}"))
        .flatten()
        .unwrap()
}

#[test]
fn ng288c_a_steps_value_maps_as_a_typed_port_saved_on_the_meshs_node() {
    let Setup {
        mut e,
        mesh,
        op,
        count,
        ..
    } = setup();
    let step = format!("op:{op}");
    let plain = names(node(&query(&mut e, mesh), &step), "inputs");
    assert!(!plain.contains(&count), "{plain:?}");
    ok(
        &mut e,
        &format!("operandi.graph.map level:stack:{mesh} node:{step} channel:{count} as:input"),
    );
    let q = query(&mut e, mesh);
    let mut with = plain.clone();
    with.push(count.clone());
    assert_eq!(names(node(&q, &step), "inputs"), with);
    assert_eq!(port_type(node(&q, &step), "inputs", &count), "integer");
    // The same port on the mesh's rig node (NG-288c).
    let map = rig_node_maps::map_of(&e.scene, mesh).expect("a node map");
    assert_eq!(map.inputs, [format!("op{op}.{count}")]);
    // One side per value.
    let why = refused(
        &mut e,
        &format!("operandi.graph.map level:stack:{mesh} node:{step} channel:{count} as:input"),
    );
    assert!(why.contains("already mapped"), "{why}");
    // One undo step, and redo.
    e.dispatch(Command::Undo).unwrap();
    assert!(rig_node_maps::map_of(&e.scene, mesh).is_none());
    e.dispatch(Command::Redo).unwrap();
    assert!(rig_node_maps::map_of(&e.scene, mesh).is_some());
    // Unmapped with as:none.
    ok(
        &mut e,
        &format!("operandi.graph.map level:stack:{mesh} node:{step} channel:{count} as:none"),
    );
    assert_eq!(names(node(&query(&mut e, mesh), &step), "inputs"), plain);
}

#[test]
fn ng288b_a_locator_channel_drives_a_step_value_through_a_rig_link() {
    let Setup {
        mut e,
        mesh,
        op,
        locator,
        number,
        ..
    } = setup();
    let step = format!("op:{op}");
    let item = format!("item:{locator}");
    let before = stored(&e, mesh, op, &number);
    ok(
        &mut e,
        &format!("operandi.graph.connect level:stack:{mesh} from:{item}.pos.X to:{step}.{number}"),
    );
    // A rig link, drawn on the stack level with the locator's node.
    let link = e
        .scene
        .animation
        .rig
        .pieces
        .iter()
        .find(|p| p.kind == "link")
        .expect("a rig link");
    assert_eq!(link.item, mesh);
    assert_eq!(link.names["driven"], format!("op{op}.{number}"));
    let q = query(&mut e, mesh);
    assert!(
        has_wire(&q, &format!("{item}.pos.X"), &format!("{step}.{number}")),
        "{q}"
    );
    assert!(names(node(&q, &item), "outputs").contains(&"pos.X".to_owned()));
    assert!(names(node(&q, &step), "inputs").contains(&number));
    // The rig evaluates first: moving the locator changes the step's
    // evaluated value, and the stored one stays.
    e.scene.item_mut(locator).unwrap().transform.translation.x = 0.75;
    let posed = e.posed();
    assert!((stored_in(&posed, mesh, op, &number) - 0.75).abs() < 1e-9);
    assert_eq!(stored(&e, mesh, op, &number), before);
    // Disconnect removes the link, one undo step.
    ok(
        &mut e,
        &format!("operandi.graph.disconnect level:stack:{mesh} to:{step}.{number}"),
    );
    assert!(
        !e.scene
            .animation
            .rig
            .pieces
            .iter()
            .any(|p| p.kind == "link")
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(
        e.scene
            .animation
            .rig
            .pieces
            .iter()
            .any(|p| p.kind == "link")
    );
}

fn stored_in(scene: &Scene, mesh: u64, op: u64, key: &str) -> f64 {
    meshop_channels::read(scene, mesh, &format!("op{op}.{key}"))
        .flatten()
        .unwrap()
}

#[test]
fn ng288d_an_item_on_a_stack_level_only_gives_values() {
    let Setup {
        mut e,
        mesh,
        locator,
        ..
    } = setup();
    let why = refused(
        &mut e,
        &format!(
            "operandi.graph.map level:stack:{mesh} node:item:{locator} channel:pos.X as:input"
        ),
    );
    assert!(why.contains("only gives values"), "{why}");
    // Brought in from the Add menu's Item entry (graph.place), it shows
    // its mapped outputs.
    ok(
        &mut e,
        &format!(
            "operandi.graph.place level:stack:{mesh} nodes:{{item:{locator}}} along:{{40}} across:{{0}}"
        ),
    );
    ok(
        &mut e,
        &format!(
            "operandi.graph.map level:stack:{mesh} node:item:{locator} channel:pos.Y as:output"
        ),
    );
    let q = query(&mut e, mesh);
    let n = node(&q, &format!("item:{locator}"));
    assert_eq!(names(n, "outputs"), ["mesh", "curve", "pos.Y"]);
    assert_eq!(port_type(n, "outputs", "pos.Y"), "number");
}

#[test]
fn ng288c_one_steps_value_drives_another_and_loops_are_refused() {
    let Setup {
        mut e,
        mesh,
        op,
        count,
        ..
    } = setup();
    e.dispatch(Command::MeshOpCreate(CUBE.into())).unwrap();
    let second = e.scene.item(mesh).unwrap().mesh_stack.as_ref().unwrap().ops[1].id;
    ok(
        &mut e,
        &format!(
            "operandi.graph.connect level:stack:{mesh} from:op:{op}.{count} to:op:{second}.{count}"
        ),
    );
    let q = query(&mut e, mesh);
    assert!(
        has_wire(
            &q,
            &format!("op:{op}.{count}"),
            &format!("op:{second}.{count}")
        ),
        "{q}"
    );
    assert!(names(node(&q, &format!("op:{op}")), "outputs").contains(&count));
    // Back the other way would make the value depend on itself.
    let why = refused(
        &mut e,
        &format!(
            "operandi.graph.connect level:stack:{mesh} from:op:{second}.{count} to:op:{op}.{count}"
        ),
    );
    assert!(
        why.contains("depend on itself") || why.contains("loop"),
        "{why}"
    );
}

#[test]
fn ng288c_values_and_meshes_dont_connect() {
    let Setup {
        mut e,
        mesh,
        op,
        locator,
        number,
        ..
    } = setup();
    let why = refused(
        &mut e,
        &format!(
            "operandi.graph.connect level:stack:{mesh} from:item:{locator}.mesh to:op:{op}.{number}"
        ),
    );
    assert!(why.contains("don't connect"), "{why}");
}

#[test]
fn ng288d_deleting_a_step_or_the_item_takes_its_value_wires_away() {
    let Setup {
        mut e,
        mesh,
        op,
        locator,
        number,
        count,
    } = setup();
    let step = format!("op:{op}");
    ok(
        &mut e,
        &format!(
            "operandi.graph.connect level:stack:{mesh} from:item:{locator}.pos.X to:{step}.{number}"
        ),
    );
    ok(
        &mut e,
        &format!("operandi.graph.map level:stack:{mesh} node:{step} channel:{count} as:output"),
    );
    // Deleting the item's node unlinks it; the locator stays (NG-12).
    ok(
        &mut e,
        &format!("operandi.graph.delete level:stack:{mesh} nodes:{{item:{locator}}}"),
    );
    assert!(
        !e.scene
            .animation
            .rig
            .pieces
            .iter()
            .any(|p| p.kind == "link")
    );
    assert!(e.scene.item(locator).is_some());
    e.dispatch(Command::Undo).unwrap();
    // Deleting the step takes its links and mapped values with it.
    ok(
        &mut e,
        &format!("operandi.graph.delete level:stack:{mesh} nodes:{{{step}}}"),
    );
    assert!(
        !e.scene
            .animation
            .rig
            .pieces
            .iter()
            .any(|p| p.kind == "link")
    );
    assert!(rig_node_maps::map_of(&e.scene, mesh).is_none());
    e.dispatch(Command::Undo).unwrap();
    assert!(rig_node_maps::map_of(&e.scene, mesh).is_some());
}

#[test]
fn ng288c_mapped_values_and_value_wires_survive_save_and_reopen() {
    let Setup {
        mut e,
        mesh,
        op,
        locator,
        number,
        count,
    } = setup();
    let step = format!("op:{op}");
    ok(
        &mut e,
        &format!(
            "operandi.graph.connect level:stack:{mesh} from:item:{locator}.pos.X to:{step}.{number}"
        ),
    );
    ok(
        &mut e,
        &format!("operandi.graph.map level:stack:{mesh} node:{step} channel:{count} as:input"),
    );
    let before = query(&mut e, mesh);
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut back = Editor {
        scene: persistence::decode(&bytes).unwrap(),
        ..Default::default()
    };
    assert_eq!(query(&mut back, mesh)["wires"], before["wires"]);
    assert_eq!(query(&mut back, mesh)["nodes"], before["nodes"]);
}

fn rig_ports(e: &Editor, item: u64) -> (Vec<String>, Vec<String>) {
    let model = rig_schematic::build(&e.scene);
    model
        .nodes
        .iter()
        .find(|n| n.key == format!("item:{item}"))
        .map(|n| (n.inputs.clone(), n.outputs.clone()))
        .unwrap_or_default()
}

#[test]
fn a_deleted_user_channel_leaves_no_port_on_any_node() {
    let Setup {
        mut e,
        mesh,
        op,
        locator,
        count,
        ..
    } = setup();
    ok(
        &mut e,
        &format!("operandi.rig.userChannelAdd item:{locator} name:lod type:integer default:2"),
    );
    // Mapped on the rig, shown on the stack level, and wired into a step.
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{locator} channel:lod as:output"),
    );
    ok(
        &mut e,
        &format!(
            "operandi.graph.connect level:stack:{mesh} from:item:{locator}.lod to:op:{op}.{count}"
        ),
    );
    assert!(rig_ports(&e, locator).1.contains(&"lod".to_owned()));
    let q = query(&mut e, mesh);
    assert!(names(node(&q, &format!("item:{locator}")), "outputs").contains(&"lod".to_owned()));
    // Renamed: the ports follow.
    ok(
        &mut e,
        &format!("operandi.rig.userChannelEdit item:{locator} name:lod rename:detail"),
    );
    assert!(rig_ports(&e, locator).1.contains(&"detail".to_owned()));
    assert!(!rig_ports(&e, locator).1.contains(&"lod".to_owned()));
    // Deleted: gone from every node, with its link (one undo step).
    ok(
        &mut e,
        &format!("operandi.rig.userChannelRemove item:{locator} name:detail"),
    );
    assert!(!rig_ports(&e, locator).1.contains(&"detail".to_owned()));
    assert!(rig_node_maps::map_of(&e.scene, locator).is_none());
    let q = query(&mut e, mesh);
    assert!(
        q["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|n| !names(n, "outputs").contains(&"detail".to_owned())),
        "{q}"
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(rig_ports(&e, locator).1.contains(&"detail".to_owned()));
}

#[test]
fn a_step_deleted_from_the_list_leaves_no_value_port() {
    let Setup {
        mut e,
        mesh,
        op,
        count,
        ..
    } = setup();
    ok(
        &mut e,
        &format!("operandi.graph.map level:stack:{mesh} node:op:{op} channel:{count} as:input"),
    );
    let channel = format!("op{op}.{count}");
    assert!(rig_ports(&e, mesh).0.contains(&channel));
    e.dispatch(Command::MeshOpCreate(CUBE.into())).unwrap();
    ok(&mut e, &format!("item.delete item:op:{mesh}:{op}"));
    assert!(!rig_ports(&e, mesh).0.contains(&channel));
}

#[test]
fn a_mapping_left_by_a_channel_deleted_earlier_can_be_taken_off() {
    let Setup { mut e, locator, .. } = setup();
    // A file saved before deleting a user channel cleaned its ports up.
    e.scene
        .animation
        .rig
        .node_maps
        .push(rig_node_maps::NodeMap {
            item: locator,
            inputs: Vec::new(),
            outputs: vec!["count".to_owned()],
        });
    assert!(!rig_ports(&e, locator).1.contains(&"count".to_owned()));
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{locator} channel:count as:none"),
    );
    assert!(rig_node_maps::map_of(&e.scene, locator).is_none());
    // A real channel is still refused when it isn't mapped.
    refused(
        &mut e,
        &format!("operandi.graph.map node:item:{locator} channel:nothing as:none"),
    );
}

#[test]
fn any_change_to_an_items_ports_drops_its_stale_mappings() {
    let Setup { mut e, locator, .. } = setup();
    e.scene
        .animation
        .rig
        .node_maps
        .push(rig_node_maps::NodeMap {
            item: locator,
            inputs: vec!["gone".to_owned()],
            outputs: Vec::new(),
        });
    ok(
        &mut e,
        &format!("operandi.graph.map node:item:{locator} channel:pos.X as:output"),
    );
    let m = rig_node_maps::map_of(&e.scene, locator).unwrap();
    assert!(m.inputs.is_empty());
    assert_eq!(m.outputs, vec!["pos.X".to_owned()]);
}

fn links(e: &Editor) -> usize {
    let pieces = &e.scene.animation.rig.pieces;
    pieces.iter().filter(|p| p.kind == "link").count()
}

/// Jason's review of #2456: the wire both steps share went with the first
/// one, and the second was refused.
#[test]
fn two_steps_joined_by_a_value_wire_delete_together() {
    let Setup {
        mut e,
        mesh,
        op,
        count,
        ..
    } = setup();
    e.dispatch(Command::MeshOpCreate(CUBE.into())).unwrap();
    let second = e.scene.item(mesh).unwrap().mesh_stack.as_ref().unwrap().ops[1].id;
    ok(
        &mut e,
        &format!(
            "operandi.graph.connect level:stack:{mesh} from:op:{op}.{count} to:op:{second}.{count}"
        ),
    );
    assert_eq!(links(&e), 1);
    ok(
        &mut e,
        &format!("operandi.graph.delete level:stack:{mesh} nodes:{{op:{op},op:{second}}}"),
    );
    assert_eq!(links(&e), 0);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(links(&e), 1);
    let stack = e.scene.item(mesh).unwrap().mesh_stack.as_ref().unwrap();
    assert_eq!(stack.ops.len(), 2);
}
