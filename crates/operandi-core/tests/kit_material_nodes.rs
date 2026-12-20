//! Kit nodes on the material board (#1412, NG-21b/c): a kit material kind
//! with an `output` is a node kind, added as a Shader Tree Folder that
//! doesn't shade; its output wires into kit fields that declare a `port`
//! of the same kit type. The wires are one undo step each, reach the
//! renderer through the snapshot, save from native version 151, and show
//! in the node graph reading commands.
use crate::kit_materials::{MANIFEST, kit_on};
use operandi_core::kit_manifest::KitManifest;
use operandi_core::material_graph;
use operandi_core::nodes::graph_model::{Direction, NodeKey, PortType};
use operandi_core::shader_tree::{NodeId, NodeKind};
use operandi_core::*;
use serde_json::{Value, json};

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a command line")
}

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = line(e, text) {
        panic!("{text}: {err}");
    }
}

/// The newest layer of kit kind `kind`.
fn newest(e: &Editor, kind: &str) -> NodeId {
    e.scene
        .shader_tree
        .nodes
        .iter()
        .filter(|n| n.extras.kit.as_ref().is_some_and(|k| k.kind == kind))
        .map(|n| n.id)
        .max()
        .expect("a kit layer")
}

/// A Material Group for tag Wood holding a Layered Paint and a Checker.
fn scene() -> (Editor, NodeId, NodeId, NodeId) {
    kit_on();
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let mut mesh = Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 0).unwrap();
    mesh.faces[1].material = "Wood".into();
    e.scene.items[0].mesh = mesh.into();
    ok(&mut e, "operandi.shader.addGroup tag:Wood");
    let group = e.scene.shader_tree.next_id - 1;
    ok(
        &mut e,
        &format!("operandi.shader.create matkit.layered layer:{group}"),
    );
    let paint = newest(&e, "matkit.layered");
    ok(
        &mut e,
        &format!("operandi.shader.create matkit.checker layer:{group}"),
    );
    let checker = newest(&e, "matkit.checker");
    (e, group, paint, checker)
}

fn connect(e: &mut Editor, group: NodeId, from: NodeId, to: NodeId, field: &str) -> Result<()> {
    line(
        e,
        &format!(
            "operandi.nodes.connect group:{group} from:layer:{from} to:layer:{to}.kit:{field}"
        ),
    )
    .map(|_| ())
}

fn snapshot(e: &Editor) -> Value {
    let text = scene_snapshot::answer(e, "operandi.scene.snapshot", &Default::default())
        .unwrap()
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn a_node_kind_is_a_folder_that_doesnt_shade() {
    let (e, group, paint, checker) = scene();
    let node = e.scene.shader_tree.get(checker).unwrap();
    assert!(matches!(node.kind, NodeKind::Folder));
    assert_eq!(node.parent, Some(group));
    assert!(e.scene.shader_tree.is_kit_node(checker));
    assert!(!e.scene.shader_tree.is_kit_node(paint));
    // The Checker sits on top, yet the polygons' kit material is the paint.
    let s = snapshot(&e);
    assert_eq!(s["materials"]["Wood"]["kit_layer"], json!(paint));
    assert_eq!(s["kit_layers"][checker.to_string()]["node"], json!(true));
    assert_eq!(s["kit_layers"][paint.to_string()]["node"], json!(false));
}

#[test]
fn the_board_shows_kit_ports_and_a_kit_nodes_output() {
    let (e, group, paint, checker) = scene();
    let board = e.scene.shader_tree.board(group).unwrap();
    let node = board.get(&format!("layer:{checker}")).unwrap();
    assert_eq!(node.output_type.as_deref(), Some("matkit.texture"));
    let rows: Vec<_> = node.inputs.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(rows, ["kit:mask"], "only fields with a port");
    assert!(
        board.get(&format!("mix:{checker}")).is_none(),
        "no mixing node"
    );
    let paint_box = board.get(&format!("layer:{paint}")).unwrap();
    let base = paint_box.input("kit:base").expect("the paint's port");
    assert_eq!(base.ty, "matkit.texture");
    assert!(
        board.get(&format!("mix:{paint}")).is_some(),
        "a material stacks"
    );
    assert_eq!(paint_box.output_type, None, "a material's output stacks");
}

#[test]
fn a_kit_node_wires_into_a_port_in_one_undo_step() {
    let (mut e, group, paint, checker) = scene();
    connect(&mut e, group, checker, paint, "base").unwrap();
    let links = |e: &Editor| snapshot(e)["kit_layers"][paint.to_string()]["links"].clone();
    assert_eq!(links(&e), json!({ "base": checker.to_string() }));
    let board = e.scene.shader_tree.board(group).unwrap();
    assert!(
        board
            .get(&format!("layer:{paint}"))
            .unwrap()
            .input("kit:base")
            .unwrap()
            .driven
    );
    // The field keeps its own value for when the wire goes.
    assert_eq!(
        snapshot(&e)["kit_layers"][paint.to_string()]["values"]["base"],
        json!([0.5, 0.5, 0.5])
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(links(&e), json!({}));
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(links(&e), json!({ "base": checker.to_string() }));
    ok(
        &mut e,
        &format!("operandi.nodes.disconnect group:{group} to:layer:{paint}.kit:base"),
    );
    assert_eq!(links(&e), json!({}));
}

#[test]
fn wires_that_dont_fit_are_refused() {
    let (mut e, group, paint, checker) = scene();
    ok(
        &mut e,
        &format!("operandi.shader.create matkit.falloff layer:{group}"),
    );
    let falloff = newest(&e, "matkit.falloff");
    let err = connect(&mut e, group, falloff, paint, "base").unwrap_err();
    assert!(err.contains("can't drive"), "{err}");
    // A material's output stacks; only kit nodes give wires.
    let err = connect(&mut e, group, paint, checker, "mask").unwrap_err();
    assert!(err.contains("only kit nodes"), "{err}");
    // A kit type into a Material channel, a free node into a kit port.
    let err = line(
        &mut e,
        &format!("operandi.nodes.connect group:{group} from:layer:{checker} to:layer:{paint}.diffuse_color"),
    )
    .unwrap_err();
    assert!(
        err.contains("can't drive") || err.contains("can't be driven"),
        "{err}"
    );
    ok(
        &mut e,
        &format!("operandi.nodes.add group:{group} node:noise3d type:color3 x:0 y:0"),
    );
    let err = line(
        &mut e,
        &format!("operandi.nodes.connect group:{group} from:free:Noise to:layer:{paint}.kit:base"),
    )
    .unwrap_err();
    assert!(err.contains("can't drive"), "{err}");
    // A field without a port, and a loop between two kit nodes.
    let err = connect(&mut e, group, checker, paint, "nope").unwrap_err();
    assert!(err.contains("no value nope"), "{err}");
    ok(
        &mut e,
        &format!("operandi.shader.create matkit.checker layer:{group}"),
    );
    let other = newest(&e, "matkit.checker");
    connect(&mut e, group, checker, other, "mask").unwrap();
    let err = connect(&mut e, group, other, checker, "mask").unwrap_err();
    assert!(err.contains("loop"), "{err}");
    let err = connect(&mut e, group, checker, checker, "mask").unwrap_err();
    assert!(err.contains("loop"), "{err}");
}

#[test]
fn wires_stay_inside_one_material() {
    let (mut e, group, paint, _) = scene();
    ok(&mut e, "operandi.shader.addGroup tag:Metal");
    let metal = e.scene.shader_tree.next_id - 1;
    ok(
        &mut e,
        &format!("operandi.shader.create matkit.checker layer:{metal}"),
    );
    let far = newest(&e, "matkit.checker");
    let err = connect(&mut e, group, far, paint, "base").unwrap_err();
    assert!(err.contains("inside one material"), "{err}");
}

#[test]
fn deleting_the_kit_node_drops_its_wire_and_undo_brings_both_back() {
    let (mut e, group, paint, checker) = scene();
    connect(&mut e, group, checker, paint, "base").unwrap();
    ok(
        &mut e,
        &format!("operandi.nodes.delete group:{group} node:layer:{checker}"),
    );
    assert!(e.scene.shader_tree.get(checker).is_none());
    let g = e.scene.shader_tree.group_nodes(group);
    assert!(g.is_none_or(|g| g.wires.is_empty()));
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.shader_tree.get(checker).is_some());
    assert_eq!(
        e.scene.shader_tree.group_nodes(group).unwrap().wires.len(),
        1
    );
}

#[test]
fn kit_nodes_in_a_folder_stay_on_the_board() {
    let (mut e, group, paint, _) = scene();
    e.dispatch(Command::ShaderTree(shader_tree::ShaderTreeEdit::Add {
        layer: shader_tree::NewLayer::Folder,
        selected: Some(group),
    }))
    .unwrap();
    let folder = e.scene.shader_tree.next_id - 1;
    assert_eq!(e.scene.shader_tree.get(folder).unwrap().parent, Some(group));
    ok(
        &mut e,
        &format!("operandi.shader.create matkit.checker layer:{folder}"),
    );
    let inner = newest(&e, "matkit.checker");
    assert_eq!(e.scene.shader_tree.get(inner).unwrap().parent, Some(folder));
    let board = e.scene.shader_tree.board(group).unwrap();
    assert!(board.get(&format!("layer:{inner}")).is_some());
    connect(&mut e, group, inner, paint, "base").unwrap();
}

#[test]
fn kit_wires_save_as_151_and_older_versions_refuse_them() {
    let (mut e, group, paint, checker) = scene();
    let version = |e: &Editor| -> Value {
        let saved: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
        saved["version"].clone()
    };
    let before = version(&e);
    assert_ne!(before, 151);
    connect(&mut e, group, checker, paint, "base").unwrap();
    assert_eq!(version(&e), 151);
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.shader_tree, e.scene.shader_tree);
    let mut old: Value = serde_json::from_slice(&bytes).unwrap();
    old["version"] = json!(150);
    let err = persistence::decode(&serde_json::to_vec(&old).unwrap()).unwrap_err();
    assert!(err.contains("151"), "{err}");
}

#[test]
fn the_node_graph_reads_kit_nodes_and_kinds() {
    let (mut e, group, paint, checker) = scene();
    let can = line(
        &mut e,
        &format!(
            "operandi.graph.canConnect level:material:{group} from:layer:{checker}.out to:layer:{paint}.kit:base"
        ),
    )
    .unwrap()
    .unwrap();
    let can: Value = serde_json::from_str(&can).unwrap();
    assert_eq!(can["ok"], json!(true), "{can}");
    connect(&mut e, group, checker, paint, "base").unwrap();
    let g = material_graph::build(&e.scene.shader_tree, group).unwrap();
    let node = g
        .node(&NodeKey::parse(&format!("layer:{checker}")).unwrap())
        .unwrap();
    assert_eq!(
        node.port(Direction::Output, "out").unwrap().ty,
        PortType::Kit("matkit.texture".into())
    );
    let paint_node = g
        .node(&NodeKey::parse(&format!("layer:{paint}")).unwrap())
        .unwrap();
    assert_eq!(
        paint_node.port(Direction::Input, "kit:base").unwrap().ty,
        PortType::Kit("matkit.texture".into())
    );
    let text = line(
        &mut e,
        &format!("operandi.graph.kinds level:material:{group}"),
    )
    .unwrap()
    .unwrap();
    let kinds: Value = serde_json::from_str(&text).unwrap();
    let checker_kind = kinds
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["create"] == "operandi.shader.create matkit.checker")
        .expect("the kit's node kind");
    assert_eq!(checker_kind["node"], json!(true));
    assert_eq!(checker_kind["outputs"][0]["type"], "matkit.texture");
}

#[test]
fn manifests_with_bad_ports_are_refused() {
    let bad = |from: &str, to: &str| {
        assert!(MANIFEST.contains(from), "{from}");
        KitManifest::parse(&MANIFEST.replace(from, to)).is_err()
    };
    assert!(KitManifest::parse(MANIFEST).is_ok());
    // Another kit's type, no name, an upper-case name.
    assert!(bad(
        "output = \"matkit.texture\"",
        "output = \"octane.texture\""
    ));
    assert!(bad("output = \"matkit.texture\"", "output = \"matkit.\""));
    assert!(bad(
        "port = \"matkit.texture\"",
        "port = \"matkit.Texture\""
    ));
}
