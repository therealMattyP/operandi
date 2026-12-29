//! Node graph 3.1 (#1398): the material board on the node graph model.
//! Free nodes are keyed `free:<name>` (Q2, NG-13), every board command
//! takes graph keys too, Remove from Page and Hide are two actions
//! (NG-201, NG-202, Q4), and the reading commands answer on a material
//! level (NG-370..373).
use operandi_core::material_graph::{self, OUTPUT_KEY};
use operandi_core::nodes::graph_model::{Direction, NodeKey, NodeRole, PortType};
use operandi_core::shader_tree::{Drop, NewLayer, NodeId, ShaderTreeEdit};
use operandi_core::*;
use serde_json::Value;

/// The default tree's Base Material.
const MATERIAL: NodeId = 4;

/// A plane whose Base Material sits in a new Material Group; the group.
fn editor() -> (Editor, NodeId) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::Group,
        selected: None,
    }))
    .unwrap();
    let group = e.scene.shader_tree.next_id - 1;
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Move {
        ids: vec![MATERIAL],
        drop: Drop {
            parent: Some(group),
            index: 0,
        },
    }))
    .unwrap();
    (e, group)
}

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("headless")
}

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = line(e, text) {
        panic!("{text}: {err}");
    }
}

fn read(e: &mut Editor, text: &str) -> Value {
    let undo = e.history.undo.len();
    let answer = line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"));
    assert_eq!(e.history.undo.len(), undo, "{text} is no undo step");
    serde_json::from_str(&answer.expect("an answer")).unwrap()
}

/// A Noise wired into the Base Material's Diffuse Color, named by its key.
fn noise_on_diffuse(e: &mut Editor, group: NodeId) {
    ok(
        e,
        &format!("operandi.nodes.add group:{group} node:noise3d type:color3 x:-200 y:0"),
    );
    ok(
        e,
        &format!(
            "operandi.nodes.connect group:{group} from:free:Noise to:layer:{MATERIAL}.diffuse_color"
        ),
    );
}

#[test]
fn q2_board_nodes_get_graph_keys_roles_and_typed_ports() {
    let (mut e, group) = editor();
    noise_on_diffuse(&mut e, group);
    let g = material_graph::build(&e.scene.shader_tree, group).unwrap();
    assert_eq!(g.domain, "material");
    assert_eq!(g.level, format!("material:{group}"));
    let node = |k: &str| g.node(&NodeKey::parse(k).unwrap()).unwrap();
    let noise = node("free:Noise");
    assert_eq!(noise.role, NodeRole::Stored);
    assert_eq!(
        noise.port(Direction::Output, "out").unwrap().ty,
        PortType::Color3
    );
    let layer = node(&format!("layer:{MATERIAL}"));
    assert_eq!(layer.role, NodeRole::Reference);
    let diffuse = layer.port(Direction::Input, "diffuse_color").unwrap();
    assert_eq!(diffuse.ty, PortType::Color3);
    assert_eq!(diffuse.channel(), Some("diffuse_color"));
    assert_eq!(node(&format!("mix:{MATERIAL}")).role, NodeRole::Locked);
    assert_eq!(node(OUTPUT_KEY).role, NodeRole::Locked);
    let wired = g.wires.iter().any(|w| {
        w.from.to_string() == "free:Noise.out"
            && w.to.to_string() == format!("layer:{MATERIAL}.diffuse_color")
    });
    assert!(wired, "{:?}", g.wires);
    // Keys and board names map both ways.
    assert_eq!(material_graph::view_name("free:Noise"), "Noise");
    assert_eq!(material_graph::key_of("Noise"), "free:Noise");
    assert_eq!(material_graph::view_name(OUTPUT_KEY), "output");
}

#[test]
fn ng13_board_commands_take_free_keys_and_bare_names() {
    let (mut e, group) = editor();
    noise_on_diffuse(&mut e, group);
    ok(
        &mut e,
        &format!("operandi.nodes.setValue group:{group} node:free:Noise input:amplitude value:0.5"),
    );
    ok(
        &mut e,
        &format!("operandi.nodes.move group:{group} node:free:Noise x:1 y:2"),
    );
    ok(
        &mut e,
        &format!("operandi.nodes.hide group:{group} node:free:Noise"),
    );
    let g = e.scene.shader_tree.group_nodes(group).unwrap();
    assert_eq!(g.places["Noise"], [1., 2.]);
    assert!(g.hidden.contains("Noise"));
    ok(
        &mut e,
        &format!("operandi.nodes.show group:{group} node:Noise"),
    );
    ok(
        &mut e,
        &format!("operandi.nodes.delete group:{group} node:free:Noise"),
    );
    assert!(
        e.scene
            .shader_tree
            .group_nodes(group)
            .is_none_or(|g| g.free.is_empty())
    );
}

#[test]
fn ng201_remove_from_page_keeps_the_node_and_its_wires() {
    let (mut e, group) = editor();
    noise_on_diffuse(&mut e, group);
    let before = e.scene.shader_tree.clone();
    ok(
        &mut e,
        &format!("operandi.nodes.removeFromPage group:{group} node:free:Noise"),
    );
    assert_eq!(e.history.undo.last().unwrap().label, "Remove from Page");
    let tree = &e.scene.shader_tree;
    let page = tree.page_board(group).unwrap();
    assert!(page.get("Noise").is_none(), "off the page");
    assert!(
        page.links.iter().any(|l| l.from == "Noise"),
        "the wire stays"
    );
    // The node and its wire are still in the data, and still drive.
    let g = tree.group_nodes(group).unwrap();
    assert_eq!(g.free.len(), 1);
    assert_eq!(g.wires.len(), 1);
    assert_eq!(tree.removed_boxes(group)[0].0, "Noise");
    // Hide is another action: it keeps the box on the page.
    ok(
        &mut e,
        &format!("operandi.nodes.addToPage group:{group} node:Noise"),
    );
    ok(
        &mut e,
        &format!("operandi.nodes.hide group:{group} node:Noise"),
    );
    let page = e.scene.shader_tree.page_board(group).unwrap();
    assert!(page.get("Noise").is_some_and(|b| b.hidden));
    // Undo walks back to the start.
    for _ in 0..3 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(e.scene.shader_tree, before);
}

#[test]
fn ng203_the_material_s_own_nodes_stay_on_the_page() {
    let (mut e, group) = editor();
    for node in [format!("mix:{MATERIAL}"), OUTPUT_KEY.to_owned()] {
        let err = line(
            &mut e,
            &format!("operandi.nodes.removeFromPage group:{group} node:{node}"),
        )
        .unwrap_err();
        assert!(err.contains("stays on the page"), "{err}");
    }
    let err = line(
        &mut e,
        &format!("operandi.nodes.addToPage group:{group} node:Noise"),
    )
    .unwrap_err();
    assert!(err.contains("on the page already"), "{err}");
    // A layer can leave the page; the layer stays in the Shader Tree.
    ok(
        &mut e,
        &format!("operandi.nodes.removeFromPage group:{group} node:layer:{MATERIAL}"),
    );
    assert!(e.scene.shader_tree.get(MATERIAL).is_some());
}

#[test]
fn ng201_removed_boxes_save_as_150_and_reopen() {
    let (mut e, group) = editor();
    noise_on_diffuse(&mut e, group);
    let version = |e: &Editor| -> Value {
        let saved: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
        saved["version"].clone()
    };
    let before = version(&e);
    assert_ne!(before, 150);
    ok(
        &mut e,
        &format!("operandi.nodes.removeFromPage group:{group} node:Noise"),
    );
    assert_eq!(version(&e), 150);
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.shader_tree, e.scene.shader_tree);
    ok(
        &mut e,
        &format!("operandi.nodes.addToPage group:{group} node:Noise"),
    );
    assert_eq!(version(&e), before, "nothing removed, the older number");
}

#[test]
fn ng370_the_reading_commands_answer_on_a_material_level() {
    let (mut e, group) = editor();
    noise_on_diffuse(&mut e, group);
    let level = format!("material:{group}");
    let levels = read(&mut e, "operandi.graph.levels");
    assert!(
        levels
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["level"] == level.as_str()),
        "{levels}"
    );
    let q = read(&mut e, &format!("operandi.graph.query level:{level}"));
    assert_eq!(q["domain"], "materials");
    let noise = q["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["key"] == "free:Noise")
        .expect("Noise");
    assert_eq!(noise["role"], "stored");
    assert_eq!(noise["outputs"][0]["type"], "color3");
    assert_eq!(noise["onPage"], true);
    let wire = q["wires"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["from"] == "free:Noise.out")
        .expect("the wire");
    assert_eq!(wire["locked"], false);
    let only = read(
        &mut e,
        &format!("operandi.graph.query level:{level} nodes:free:Noise"),
    );
    assert_eq!(only["nodes"].as_array().unwrap().len(), 1);
    let kinds = read(&mut e, &format!("operandi.graph.kinds level:{level}"));
    assert_eq!(kinds[0]["kind"], "layer");
    assert!(
        kinds
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["name"] == "Noise")
    );
    let types = read(&mut e, &format!("operandi.graph.types level:{level}"));
    assert!(
        types
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["type"] == "shader")
    );
}

#[test]
fn ng403_can_connect_on_a_material_level_uses_the_board_s_rules() {
    let (mut e, group) = editor();
    noise_on_diffuse(&mut e, group);
    let level = format!("material:{group}");
    let same = read(
        &mut e,
        &format!(
            "operandi.graph.canConnect level:{level} from:free:Noise.out to:layer:{MATERIAL}.diffuse_color"
        ),
    );
    assert_eq!(same["ok"], false);
    ok(
        &mut e,
        &format!("operandi.nodes.add group:{group} node:checkerboard type:color3 x:0 y:0"),
    );
    let yes = read(
        &mut e,
        &format!(
            "operandi.graph.canConnect level:{level} from:free:Checkerboard.out to:layer:{MATERIAL}.diffuse_color"
        ),
    );
    assert_eq!(yes["ok"], true, "{yes}");
    assert_eq!(yes["replaces"], "free:Noise.out");
    let loop_ = read(
        &mut e,
        &format!(
            "operandi.graph.canConnect level:{level} from:free:Noise.out to:free:Noise.position"
        ),
    );
    assert_eq!(loop_["ok"], false, "{loop_}");
    assert!(
        loop_["reason"].as_str().unwrap().contains("loop"),
        "{loop_}"
    );
}

/// NG-270a: a part of an output is a wire end of its own; the node's name
/// ends at the first dot.
#[test]
fn ng270a_can_connect_takes_a_part_of_an_output() {
    let (mut e, group) = editor();
    ok(
        &mut e,
        &format!("operandi.nodes.add group:{group} node:noise3d type:color3 x:0 y:0"),
    );
    ok(
        &mut e,
        &format!("operandi.nodes.add group:{group} node:mix type:color3 x:200 y:0"),
    );
    let answer = read(
        &mut e,
        &format!(
            "operandi.graph.canConnect level:material:{group} from:free:Noise.out.g to:free:Mix.fg.r"
        ),
    );
    assert_eq!(answer["ok"], true, "{answer}");
}
