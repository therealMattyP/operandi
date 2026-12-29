//! Questions about wires answer as the edits do, and several edits are one.
use super::*;
use crate::nodes::graph_add_list::{graph_kind, graph_kinds, input_taking, output_giving};
use crate::nodes::graph_layer_edit::GraphEdit;
use std::path::Path;

const FILE: &str = include_str!("../../../../fixtures/material-graph/painted-wood.mtlx");

fn graph() -> MaterialXGraph {
    MaterialXGraph::new("Painted_Wood", Path::new(""), FILE.to_string())
}

fn end(node: &str, port: &str) -> End {
    let node = NodeAt {
        nodegraph: None,
        name: node.into(),
    };
    (node, port.into())
}

fn connect(from: &End, to: &End) -> GraphEdit {
    GraphEdit::Connect {
        from: from.0.clone(),
        output: from.1.clone(),
        to: to.0.clone(),
        input: to.1.clone(),
    }
}

#[test]
fn ng180_the_answer_is_the_edits_own() {
    let g = graph();
    let check = WireCheck::new(&g).unwrap();
    let outs = [("Noise", "out"), ("Noise", "out.g"), ("Mix", "out")];
    let ins = [
        ("Noise", "amplitude"),
        ("Noise", "amplitude.x"),
        ("Mix", "fg"),
        ("Mix", "fg.r"),
        ("Mix", "bg.g"),
        ("Mix", "mix"),
        ("Surface", "base_color"),
        ("Surface", "nothing"),
    ];
    for (a, out) in outs {
        for (b, input) in ins {
            let (from, to) = (end(a, out), end(b, input));
            let edit = g.edited_by(&connect(&from, &to));
            assert_eq!(
                check.refusal(&from, &to),
                edit.err(),
                "{a}.{out} {b}.{input}"
            );
        }
    }
}

#[test]
fn every_kind_with_a_port_of_a_type_can_be_wired_by_it() {
    let g = graph();
    for kind in graph_kinds().filter(|k| k.ty != "surfaceshader") {
        let out = output_giving(kind, kind.ty);
        assert!(out.is_some(), "{} gives nothing", kind.label);
        let Some(input) = input_taking(kind, "color3") else {
            continue;
        };
        let new = NodeAt {
            nodegraph: None,
            name: "New".into(),
        };
        let steps = GraphEdit::Steps {
            label: "Add".into(),
            edits: vec![
                GraphEdit::Add {
                    nodegraph: None,
                    category: kind.category.into(),
                    ty: kind.ty.into(),
                    name: Some("New".into()),
                    at: [0., 0.],
                },
                connect(&end("Noise", "out"), &(new, input.into())),
            ],
        };
        let (_, label) = g.edited_by(&steps).unwrap();
        assert_eq!(label, "Add");
    }
}

#[test]
fn steps_make_all_their_edits_or_none() {
    let g = graph();
    let add = GraphEdit::Add {
        nodegraph: None,
        category: "invert".into(),
        ty: "float".into(),
        name: Some("New".into()),
        at: [0., 0.],
    };
    let bad = connect(&end("New", "out"), &end("Mix", "nothing"));
    let steps = GraphEdit::Steps {
        label: "Add".into(),
        edits: vec![add, bad],
    };
    assert!(g.edited_by(&steps).is_err());
}

#[test]
fn a_part_is_a_number_and_a_new_name_is_free() {
    let check = WireCheck::new(&graph()).unwrap();
    assert_eq!(check.output_type(&end("Noise", "out")).unwrap(), "color3");
    assert_eq!(check.output_type(&end("Noise", "out.g")).unwrap(), "float");
    assert_eq!(check.input_type(&end("Mix", "bg.r")).unwrap(), "float");
    let noise = graph_kind("noise3d", "color3").unwrap();
    assert_eq!(check.new_name(None, noise), "Noise2");
}
