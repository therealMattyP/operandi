//! NG-271 on a Material Group's board: the shared value nodes are offered,
//! saved as MaterialX float nodes, show the rig's ports, change operation
//! in one undo step and render as MaterialX calculates them.
use crate::node_view::tests::{MATERIAL, add, diffuse, editor, nodes};
use crate::node_view::{CATALOG, NodeEdit, Target};
use crate::shader_eval::Expr;
use crate::shader_tree::NodeId;
use crate::{Command, Editor};

fn wire(e: &mut Editor, group: NodeId, from: &str, to: Target) {
    nodes(
        e,
        group,
        NodeEdit::Connect {
            from: from.into(),
            output: "out".into(),
            to,
        },
    )
    .unwrap();
}
fn input(node: &str, name: &str) -> Target {
    Target::Free {
        node: node.into(),
        input: name.into(),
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
fn operation(e: &mut Editor, group: NodeId, node: &str, op: &str) -> crate::Result<()> {
    nodes(
        e,
        group,
        NodeEdit::SetOperation {
            node: node.into(),
            op: op.into(),
        },
    )
}
/// What the material's base colour renders as, when it is one constant.
fn base(e: &Editor, group: NodeId) -> Expr {
    let p = crate::materialx::tree_standard::group_surface(&e.scene, group).unwrap();
    p.inputs
        .iter()
        .find(|(i, _)| *i == crate::shader_eval::Input::BaseColor)
        .unwrap()
        .1
        .clone()
}
fn grey(e: &Editor, group: NodeId) -> f64 {
    match base(e, group) {
        Expr::Const(c) => c[0],
        other => panic!("not a constant: {other:?}"),
    }
}

#[test]
fn ng271_the_add_menu_offers_the_shared_set_and_not_its_raw_doubles() {
    let value: Vec<&str> = CATALOG
        .iter()
        .filter(|k| k.menu == "Value")
        .map(|k| k.label)
        .collect();
    assert_eq!(value, ["Math", "Clamp", "Linear Blend", "Switch", "Invert"]);
    assert!(CATALOG.iter().all(|k| k.ty == "float" || k.menu != "Value"));
    for gone in ["Multiply (Float)", "Mix (Float)", "Power", "Expression"] {
        assert!(CATALOG.iter().all(|k| k.label != gone), "{gone}");
    }
    // One entry per kind: Clamp is only the shared one.
    assert_eq!(CATALOG.iter().filter(|k| k.label == "Clamp").count(), 1);
    // The colour entries stay, under Color: Value's Math is the only
    // "Math" in the menu (Sylvain, 2026-12-26).
    for kept in ["Add", "Subtract", "Multiply", "Mix"] {
        assert!(
            CATALOG
                .iter()
                .any(|k| k.label == kept && k.ty == "color3" && k.menu == "Color")
        );
    }
    assert!(CATALOG.iter().all(|k| k.menu != "Math"));
}

#[test]
fn ng271_a_math_node_is_saved_as_add_and_shows_a_and_b() {
    let (mut e, group) = editor();
    let math = add(&mut e, group, "add", "float");
    assert_eq!(math, "Math");
    let n = e
        .scene
        .shader_tree
        .group_nodes(group)
        .unwrap()
        .node(&math)
        .unwrap()
        .clone();
    assert_eq!((n.category.as_str(), n.ty.as_str()), ("add", "float"));
    let board = e.scene.shader_tree.board(group).unwrap();
    let b = board.get(&math).unwrap();
    assert_eq!(b.title, "Math (add)");
    let ports: Vec<(&str, &str)> = b
        .inputs
        .iter()
        .map(|s| (s.label.as_str(), s.name.as_str()))
        .collect();
    assert_eq!(ports, [("A", "in1"), ("B", "in2")]);
    let blend = add(&mut e, group, "mix", "float");
    assert_eq!(blend, "LinearBlend");
    let board = e.scene.shader_tree.board(group).unwrap();
    let labels: Vec<&str> = board
        .get(&blend)
        .unwrap()
        .inputs
        .iter()
        .map(|s| s.label.as_str())
        .collect();
    assert_eq!(labels, ["A", "B", "Blend"]);
}

#[test]
fn ng271_the_operation_changes_the_saved_node_and_keeps_values_and_wires() {
    let (mut e, group) = editor();
    let math = add(&mut e, group, "add", "float");
    let k = add(&mut e, group, "constant", "float");
    set(&mut e, group, &k, "value", "5");
    wire(&mut e, group, &k, input(&math, "in1"));
    set(&mut e, group, &math, "in2", "2");
    wire(&mut e, group, &math, diffuse(MATERIAL));
    assert_eq!(grey(&e, group), 7.);
    operation(&mut e, group, &math, "subtract").unwrap();
    assert_eq!(e.history.undo.last().unwrap().label, "Edit Math Operation");
    let g = e.scene.shader_tree.group_nodes(group).unwrap();
    assert_eq!(g.node(&math).unwrap().category, "subtract");
    assert_eq!(g.node(&math).unwrap().input("in2").unwrap().value, "2");
    assert!(g.wire_into(&input(&math, "in1")).is_some());
    assert_eq!(grey(&e, group), 3.);
    assert_eq!(
        e.scene
            .shader_tree
            .board(group)
            .unwrap()
            .get(&math)
            .unwrap()
            .title,
        "Math (subtract)"
    );
    assert_eq!(
        e.scene.shader_tree.free_math_op(group, &math).unwrap().name,
        "subtract"
    );
    // One undo step back to add; redo again.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(grey(&e, group), 7.);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(grey(&e, group), 3.);
    // Refusals change nothing.
    let before = e.scene.clone();
    assert!(operation(&mut e, group, &math, "modulo").is_err());
    assert!(operation(&mut e, group, &math, "subtract").is_err());
    let clamp = add(&mut e, group, "clamp", "float");
    let before_clamp = e.scene.clone();
    assert!(operation(&mut e, group, &clamp, "max").is_err());
    assert!(operation(&mut e, group, "Nothing", "max").is_err());
    assert_eq!(e.scene, before_clamp);
    assert_ne!(e.scene, before, "the clamp was added");
    assert!(e.scene.shader_tree.free_math_op(group, &clamp).is_none());
}

#[test]
fn ng271_the_operation_has_a_command_line() {
    let (mut e, group) = editor();
    let math = add(&mut e, group, "add", "float");
    let line = format!("operandi.nodes.setOperation group:{group} node:{math} op:power");
    crate::command_line::run_line(&mut e, &line)
        .unwrap()
        .unwrap();
    let g = e.scene.shader_tree.group_nodes(group).unwrap();
    assert_eq!(g.node(&math).unwrap().category, "power");
    let bad = format!("operandi.nodes.setOperation group:{group} node:{math} op:root");
    assert!(
        crate::command_line::run_line(&mut e, &bad)
            .unwrap()
            .is_err()
    );
}

#[test]
fn ng271_a_float_node_written_elsewhere_reads_back_as_the_shared_node() {
    let (mut e, group) = editor();
    let math = add(&mut e, group, "add", "float");
    let blend = add(&mut e, group, "mix", "float");
    operation(&mut e, group, &math, "max").unwrap();
    // A noise keeps it from folding to one constant.
    let noise = add(&mut e, group, "noise3d", "float");
    wire(&mut e, group, &noise, input(&math, "in1"));
    wire(&mut e, group, &math, input(&blend, "fg"));
    set(&mut e, group, &blend, "mix", "0.5");
    wire(&mut e, group, &blend, diffuse(MATERIAL));
    // The file is plain MaterialX: a max node and a mix node.
    let p = crate::materialx::tree_standard::group_surface(&e.scene, group).unwrap();
    let text = crate::materialx::tree::write(&p, &e.scene, "Mat");
    let d = crate::materialx::doc::parse(&text).unwrap();
    assert_eq!(d.element(&math).expect(&text).category, "max");
    let m = d.element(&blend).unwrap();
    assert_eq!((m.category.as_str(), m.ty.as_str()), ("mix", "float"));
    assert_eq!(
        m.input("fg").unwrap().nodename.as_deref(),
        Some(math.as_str())
    );
    assert_eq!(crate::materialx::tree::read(&text).unwrap(), p);
}

#[test]
fn ng271_clamp_and_linear_blend_calculate_as_materialx() {
    let (mut e, group) = editor();
    let blend = add(&mut e, group, "mix", "float");
    set(&mut e, group, &blend, "fg", "1");
    set(&mut e, group, &blend, "mix", "2");
    wire(&mut e, group, &blend, diffuse(MATERIAL));
    // Blend isn't held between 0 and 1.
    assert_eq!(grey(&e, group), 2.);
    let clamp = add(&mut e, group, "clamp", "float");
    set(&mut e, group, &clamp, "in", "0.5");
    set(&mut e, group, &clamp, "low", "1");
    set(&mut e, group, &clamp, "high", "0.25");
    wire(&mut e, group, &clamp, diffuse(MATERIAL));
    // Min above Max: Max wins.
    assert_eq!(grey(&e, group), 0.25);
}

#[test]
fn ng271_switch_picks_by_position_and_renders() {
    let (mut e, group) = editor();
    let sw = add(&mut e, group, "switch", "float");
    for (i, v) in ["0.1", "0.2", "0.3"].iter().enumerate() {
        set(&mut e, group, &sw, &format!("in{}", i + 1), v);
    }
    wire(&mut e, group, &sw, diffuse(MATERIAL));
    assert_eq!(grey(&e, group), 0.1);
    for (which, want) in [("2", 0.3), ("1.9", 0.2), ("-4", 0.1), ("12", 0.)] {
        set(&mut e, group, &sw, "which", which);
        assert_eq!(grey(&e, group), want, "which {which}");
    }
    // A wired Index renders through comparisons and mixes, and varies.
    let noise = add(&mut e, group, "noise3d", "float");
    set(&mut e, group, &noise, "amplitude", "3");
    wire(&mut e, group, &noise, input(&sw, "which"));
    let Expr::Nodes(out) = base(&e, group) else {
        panic!("a wired switch renders through nodes")
    };
    assert!(out.flat.nodes.iter().any(|n| n.cycles == "mix_float"));
    let at = |x: f64| {
        let p = crate::shader_eval::ShadingPoint {
            position: [x, 0.3, 0.7],
            ..Default::default()
        };
        out.lowered.eval_at(&p, &|_, _| [0.; 4])
    };
    let seen: Vec<[f64; 3]> = (0..12).map(|i| at(f64::from(i) * 0.37)).collect();
    assert!(seen.iter().any(|v| *v != seen[0]), "{seen:?}");
}
