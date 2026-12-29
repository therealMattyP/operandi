//! Plan 3.3 on a Material Group's board (NG-27..29c, NG-270): part wires
//! in both directions, an input driven whole or by parts, ports shown
//! split, the extract and combine nodes the render and the .mtlx get,
//! the command lines and save and reopen.
use crate::node_view::tests::{MATERIAL, add, diffuse, editor, nodes};
use crate::node_view::{NodeEdit, Target};
use crate::shader_eval::Expr;
use crate::shader_tree::NodeId;
use crate::{Command, Editor};

fn connect(
    e: &mut Editor,
    group: NodeId,
    from: &str,
    output: &str,
    to: Target,
) -> crate::Result<()> {
    nodes(
        e,
        group,
        NodeEdit::Connect {
            from: from.into(),
            output: output.into(),
            to,
        },
    )
}
fn input(node: &str, name: &str) -> Target {
    Target::Free {
        node: node.into(),
        input: name.into(),
    }
}
fn channel(name: &str) -> Target {
    Target::Layer {
        layer: MATERIAL,
        channel: name.into(),
    }
}
fn set(e: &mut Editor, group: NodeId, node: &str, name: &str, value: &str) {
    nodes(
        e,
        group,
        NodeEdit::SetValue {
            node: node.into(),
            input: name.into(),
            value: value.into(),
            continuing: false,
        },
    )
    .unwrap();
}
fn constant(e: &mut Editor, group: NodeId, ty: &str, value: &str) -> String {
    let k = add(e, group, "constant", ty);
    set(e, group, &k, "value", value);
    k
}
/// The base colour, when it folds to one constant.
fn base(e: &Editor, group: NodeId) -> [f64; 3] {
    let p = crate::materialx::tree_standard::group_surface(&e.scene, group).unwrap();
    match &p
        .inputs
        .iter()
        .find(|(i, _)| *i == crate::shader_eval::Input::BaseColor)
        .unwrap()
        .1
    {
        Expr::Const(c) => *c,
        other => panic!("not a constant: {other:?}"),
    }
}
fn wires(e: &Editor, group: NodeId) -> Vec<(String, String, String)> {
    e.scene
        .shader_tree
        .group_nodes(group)
        .unwrap()
        .wires
        .iter()
        .map(|w| {
            (
                w.from.clone(),
                w.output.clone(),
                crate::node_view_commands::target_text(&w.to),
            )
        })
        .collect()
}

#[test]
fn ng270_a_part_wire_drives_one_part_of_a_channel_and_the_rest_keep_their_value() {
    let (mut e, group) = editor();
    let k = constant(&mut e, group, "float", "0.25");
    let own = base(&e, group);
    connect(&mut e, group, &k, "out", channel("diffuse_color.g")).unwrap();
    assert_eq!(base(&e, group), [own[0], 0.25, own[2]]);
    assert_eq!(
        e.history.undo.last().unwrap().label,
        "Connect Constant > Diffuse Color g"
    );
    // The board splits the channel and lands the wire on its g row.
    let board = e.scene.shader_tree.board(group).unwrap();
    let m = board.get(&crate::node_view::layer_name(MATERIAL)).unwrap();
    let rows: Vec<&str> = m.inputs.iter().map(|s| s.name.as_str()).collect();
    let at = rows.iter().position(|r| *r == "diffuse_color").unwrap();
    assert_eq!(
        rows[at..at + 4],
        [
            "diffuse_color",
            "diffuse_color.r",
            "diffuse_color.g",
            "diffuse_color.b"
        ]
    );
    assert!(m.input("diffuse_color.g").unwrap().driven);
    assert!(!m.input("diffuse_color.r").unwrap().driven);
    assert!(
        board
            .links
            .iter()
            .any(|l| l.from == k && l.input == "diffuse_color.g")
    );
    // One undo step.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(base(&e, group), own);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(base(&e, group), [own[0], 0.25, own[2]]);
}

#[test]
fn ng270_an_output_part_feeds_a_number_input() {
    let (mut e, group) = editor();
    let colour = constant(&mut e, group, "color3", "0.1, 0.2, 0.3");
    let blend = add(&mut e, group, "mix", "color3");
    set(&mut e, group, &blend, "fg", "1, 1, 1");
    connect(&mut e, group, &colour, "out.b", input(&blend, "mix")).unwrap();
    connect(&mut e, group, &blend, "out", diffuse(MATERIAL)).unwrap();
    // bg 0, fg 1, mix = the colour's b.
    let c = base(&e, group);
    assert!((c[0] - 0.3).abs() < 1e-9, "{c:?}");
    // The output shows split while a part of it is wired.
    let board = e.scene.shader_tree.board(group).unwrap();
    assert_eq!(
        board.get(&colour).unwrap().outputs,
        ["out", "out.r", "out.g", "out.b"]
    );
    assert!(
        board
            .links
            .iter()
            .any(|l| l.from == colour && l.output == "out.b")
    );
    // A whole colour can't drive a number; a part of a number doesn't exist.
    assert!(connect(&mut e, group, &colour, "out", input(&blend, "mix")).is_err());
    let k = constant(&mut e, group, "float", "1");
    assert!(connect(&mut e, group, &k, "out.x", input(&blend, "mix")).is_err());
    assert!(connect(&mut e, group, &colour, "out.x", input(&blend, "mix")).is_err());
}

#[test]
fn ng29a_an_input_is_driven_whole_or_by_parts() {
    let (mut e, group) = editor();
    let k = constant(&mut e, group, "float", "0.5");
    let j = constant(&mut e, group, "float", "0.75");
    let colour = constant(&mut e, group, "color3", "1, 1, 1");
    let to = channel("diffuse_color");
    connect(&mut e, group, &k, "out", channel("diffuse_color.r")).unwrap();
    connect(&mut e, group, &j, "out", channel("diffuse_color.b")).unwrap();
    assert_eq!(wires(&e, group).len(), 2);
    // A new wire on the same part replaces it.
    connect(&mut e, group, &j, "out", channel("diffuse_color.r")).unwrap();
    let w = wires(&e, group);
    assert_eq!(w.len(), 2);
    assert!(w.iter().all(|(from, _, _)| *from == j));
    // A whole wire replaces the part wires...
    connect(&mut e, group, &colour, "out", to.clone()).unwrap();
    assert_eq!(
        wires(&e, group),
        [(
            colour.clone(),
            "out".into(),
            format!("layer:{MATERIAL}.diffuse_color")
        )]
    );
    // ...in one undo step whose name says which.
    let label = e.history.undo.last().unwrap().label.clone();
    assert!(label.contains("replaces"), "{label}");
    assert!(label.contains("Diffuse Color r"), "{label}");
    assert!(label.contains("Diffuse Color b"), "{label}");
    // Under the whole wire a part takes none, with the reason.
    let steps = e.history.undo.len();
    let why = connect(&mut e, group, &k, "out", channel("diffuse_color.g"))
        .unwrap_err()
        .to_string();
    assert!(
        why.contains("Diffuse Color g is part of Diffuse Color"),
        "{why}"
    );
    assert_eq!(wires(&e, group).len(), 1);
    assert_eq!(wires(&e, group)[0].0, colour);
    assert_eq!(e.history.undo.len(), steps);
    // Undo brings the part wires back; with the whole wire cut, parts wire.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(wires(&e, group).len(), 2);
    e.dispatch(Command::Redo).unwrap();
    nodes(&mut e, group, NodeEdit::Disconnect(to)).unwrap();
    connect(&mut e, group, &k, "out", channel("diffuse_color.g")).unwrap();
}

#[test]
fn ng29a_an_output_feeds_whole_or_by_parts() {
    let (mut e, group) = editor();
    let colour = constant(&mut e, group, "color3", "0.1, 0.2, 0.3");
    let blend = add(&mut e, group, "mix", "color3");
    connect(&mut e, group, &colour, "out.b", input(&blend, "mix")).unwrap();
    // A whole wire from the output replaces its part wires and says so.
    connect(&mut e, group, &colour, "out", input(&blend, "fg")).unwrap();
    let w = wires(&e, group);
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].1, "out");
    let label = e.history.undo.last().unwrap().label.clone();
    assert!(label.contains("replaces"), "{label}");
    assert!(label.contains("out.b"), "{label}");
    // Then its parts feed nothing.
    let why = connect(&mut e, group, &colour, "out.b", input(&blend, "mix"))
        .unwrap_err()
        .to_string();
    assert!(why.contains("out.b is part of"), "{why}");
    assert_eq!(wires(&e, group), w);
    // A second whole wire from it is fine.
    connect(&mut e, group, &colour, "out", input(&blend, "bg")).unwrap();
    assert_eq!(wires(&e, group).len(), 2);
    let board = e.scene.shader_tree.board(group).unwrap();
    assert!(board.output_part_refusal(&colour, "out.b").is_some());
    assert!(board.output_part_refusal(&colour, "out").is_none());
    assert!(board.input_part_refusal(&blend, "fg.r").is_some());
    assert!(board.input_part_refusal(&blend, "fg").is_none());
}

#[test]
fn ng270_free_node_inputs_split_through_a_combine_and_the_mtlx_stays_standard() {
    let (mut e, group) = editor();
    let noise = add(&mut e, group, "noise3d", "float");
    let blend = add(&mut e, group, "mix", "color3");
    set(&mut e, group, &blend, "fg", "0.2, 0.4, 0.6");
    set(&mut e, group, &blend, "mix", "1");
    connect(&mut e, group, &noise, "out", input(&blend, "fg.g")).unwrap();
    connect(&mut e, group, &blend, "out", diffuse(MATERIAL)).unwrap();
    let g = e.scene.shader_tree.group_nodes(group).unwrap();
    let els = g.elements();
    let c = els
        .iter()
        .find(|e| e.category == "combine3")
        .expect("a combine");
    assert_eq!(c.input("in1").unwrap().value.as_deref(), Some("0.2"));
    assert_eq!(
        c.input("in2").unwrap().nodename.as_deref(),
        Some(noise.as_str())
    );
    assert_eq!(c.input("in3").unwrap().value.as_deref(), Some("0.6"));
    let m = els.iter().find(|e| e.name == blend).unwrap();
    assert_eq!(
        m.input("fg").unwrap().nodename.as_deref(),
        Some(c.name.as_str())
    );
    // Written as plain MaterialX nodes, and read back the same.
    let p = crate::materialx::tree_standard::group_surface(&e.scene, group).unwrap();
    let text = crate::materialx::tree::write(&p, &e.scene, "Mat");
    assert!(text.contains("<combine3"), "{text}");
    assert_eq!(crate::materialx::tree::read(&text).unwrap(), p);
}

#[test]
fn ng270_an_output_part_goes_through_an_extract() {
    let (mut e, group) = editor();
    let noise = add(&mut e, group, "noise3d", "color3");
    connect(&mut e, group, &noise, "out.g", channel("diffuse_color.r")).unwrap();
    let g = e.scene.shader_tree.group_nodes(group).unwrap();
    let x = g
        .elements()
        .into_iter()
        .find(|e| e.category == "extract")
        .expect("an extract");
    assert_eq!(
        x.input("in").unwrap().nodename.as_deref(),
        Some(noise.as_str())
    );
    assert_eq!(x.input("index").unwrap().value.as_deref(), Some("1"));
    // It renders: the channel is a node graph, not the own value.
    let driven = e
        .scene
        .shader_tree
        .driven_value(MATERIAL, crate::shader_eval::Ch::DiffuseColor);
    assert!(matches!(driven, Some(Expr::Nodes(_))), "{driven:?}");
}

#[test]
fn ng28_a_port_shows_split_or_whole_and_its_wires_stay() {
    let (mut e, group) = editor();
    let blend = add(&mut e, group, "mix", "color3");
    let split = |e: &mut Editor, port: &str, on: bool| {
        nodes(
            e,
            group,
            NodeEdit::SetSplit {
                port: port.into(),
                split: on,
            },
        )
    };
    let rows = |e: &Editor| -> Vec<String> {
        let board = e.scene.shader_tree.board(group).unwrap();
        board
            .get(&blend)
            .unwrap()
            .inputs
            .iter()
            .map(|s| s.name.clone())
            .collect()
    };
    assert!(!rows(&e).contains(&"fg.r".to_string()));
    split(&mut e, &format!("{blend}.fg"), true).unwrap();
    assert_eq!(
        e.history.undo.last().unwrap().label,
        format!("Split {blend} fg")
    );
    assert!(rows(&e).contains(&"fg.b".to_string()));
    // A number doesn't split; the same choice twice is refused.
    let before = e.scene.clone();
    assert!(split(&mut e, &format!("{blend}.mix"), true).is_err());
    assert!(split(&mut e, &format!("{blend}.fg"), true).is_err());
    assert!(split(&mut e, "Nothing.fg", true).is_err());
    assert_eq!(e.scene, before);
    // Whole again while a part is wired: the wire stays, on the port's row.
    let k = constant(&mut e, group, "float", "1");
    connect(&mut e, group, &k, "out", input(&blend, "fg.r")).unwrap();
    split(&mut e, &format!("{blend}.fg"), false).unwrap();
    assert!(!rows(&e).contains(&"fg.r".to_string()));
    let board = e.scene.shader_tree.board(group).unwrap();
    assert!(
        board
            .links
            .iter()
            .any(|l| l.from == k && l.to == blend && l.input == "fg")
    );
    assert_eq!(wires(&e, group).len(), 1);
    // A layer's channel splits too.
    split(&mut e, &format!("layer:{MATERIAL}.diffuse_color"), true).unwrap();
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert!(rows(&e).contains(&"fg.r".to_string()));
}

#[test]
fn ng270_part_wires_have_command_lines() {
    let (mut e, group) = editor();
    let k = constant(&mut e, group, "float", "0.5");
    let blend = add(&mut e, group, "mix", "color3");
    for line in [
        format!("operandi.nodes.connect group:{group} from:{k} to:{blend}.fg.r"),
        format!(
            "operandi.nodes.connect group:{group} from:{k} to:layer:{MATERIAL}.diffuse_color.b"
        ),
        format!("operandi.nodes.setSplit group:{group} port:{blend}.bg split:true"),
    ] {
        crate::command_line::run_line(&mut e, &line)
            .unwrap()
            .unwrap_or_else(|why| panic!("{line}: {why}"));
    }
    let w = wires(&e, group);
    assert!(w.contains(&(k.clone(), "out".into(), format!("{blend}.fg.r"))));
    assert!(w.contains(&(
        k.clone(),
        "out".into(),
        format!("layer:{MATERIAL}.diffuse_color.b")
    )));
    let g = e.scene.shader_tree.group_nodes(group).unwrap();
    assert!(g.is_split(&format!("{blend}.bg")));
    let line = format!("operandi.nodes.disconnect group:{group} to:{blend}.fg.r");
    crate::command_line::run_line(&mut e, &line)
        .unwrap()
        .unwrap();
    assert_eq!(wires(&e, group).len(), 1);
}

#[test]
fn ng270_part_wires_and_split_ports_save_and_reopen() {
    let (mut e, group) = editor();
    let k = constant(&mut e, group, "float", "0.5");
    let blend = add(&mut e, group, "mix", "color3");
    assert!(!super::has_component_wires(&e.scene));
    connect(&mut e, group, &k, "out", input(&blend, "fg.r")).unwrap();
    nodes(
        &mut e,
        group,
        NodeEdit::SetSplit {
            port: format!("{blend}.out"),
            split: true,
        },
    )
    .unwrap();
    assert!(super::has_component_wires(&e.scene));
    let bytes = crate::persistence::encode(&e.scene).unwrap();
    let back = crate::persistence::decode(&bytes).unwrap();
    assert_eq!(back.shader_tree, e.scene.shader_tree);
}

#[test]
fn ng122_a_port_lists_its_wired_parts_and_their_drivers() {
    let (mut e, group) = editor();
    let k = constant(&mut e, group, "float", "0.5");
    let colour = constant(&mut e, group, "color3", "1, 0, 0");
    let blend = add(&mut e, group, "mix", "color3");
    connect(&mut e, group, &k, "out", input(&blend, "fg.b")).unwrap();
    connect(&mut e, group, &colour, "out.r", input(&blend, "fg.r")).unwrap();
    let g = e.scene.shader_tree.group_nodes(group).unwrap();
    assert_eq!(
        g.part_drivers(&input(&blend, "fg"), "color3"),
        [
            ("r".to_string(), format!("{colour} out.r")),
            ("b".to_string(), k.clone()),
        ]
    );
    assert!(g.part_drivers(&input(&blend, "bg"), "color3").is_empty());
}

/// NG-184a: a cut line takes several wires in one undo step, or none.
#[test]
fn ng184a_several_wires_are_cut_in_one_step() {
    let (mut e, group) = editor();
    let k = constant(&mut e, group, "float", "0.5");
    for part in ["diffuse_color.r", "diffuse_color.g"] {
        connect(&mut e, group, &k, "out", channel(part)).unwrap();
    }
    let both = vec![channel("diffuse_color.r"), channel("diffuse_color.g")];
    // One that isn't wired: nothing is cut.
    let wrong = vec![channel("diffuse_color.r"), channel("diffuse_color.b")];
    assert!(nodes(&mut e, group, NodeEdit::Cut(wrong)).is_err());
    assert_eq!(wires(&e, group).len(), 2);
    nodes(&mut e, group, NodeEdit::Cut(both)).unwrap();
    assert!(wires(&e, group).is_empty());
    assert_eq!(e.history.undo.last().unwrap().label, "Cut 2 Wires");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(wires(&e, group).len(), 2);
}
