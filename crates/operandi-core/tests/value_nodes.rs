//! Node graph 2.3 (#1395, NG-253): one shared set of value nodes (Math,
//! Clamp, Expression, Linear Blend, Switch) with the same names, inputs,
//! settings and behaviour in every domain. The rig stores them as
//! `mod.<id>` pieces and reads everything about them from the set.
use operandi_core::nodes::value_nodes::{self, Eval, MATH_OPS, MoreInputs, SET};
use operandi_core::*;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) -> Option<String> {
    match command_line::run_line(e, text).expect("headless") {
        Ok(out) => out,
        Err(err) => panic!("{text}: {err}"),
    }
}

/// The node's output with these wired inputs and stored settings.
fn eval(id: &str, inputs: &[(&str, f64)], settings: &[(&str, f64)], op: Option<&str>) -> f64 {
    let wired: Vec<String> = inputs.iter().map(|(n, _)| (*n).to_owned()).collect();
    let input = |n: &str| inputs.iter().find(|(k, _)| *k == n).map(|(_, v)| *v);
    let setting = |n: &str| {
        settings
            .iter()
            .find(|(k, _)| *k == n)
            .map(|(_, v)| *v)
            .or_else(|| value_nodes::default_setting(id, n))
            .unwrap_or(0.)
    };
    value_nodes::evaluate(
        id,
        &Eval {
            input: &input,
            setting: &setting,
            op,
            wired: &wired,
            expression: &|| 42.,
        },
    )
    .expect("a value node")
}

#[test]
fn ng253_the_rig_modifiers_are_the_shared_set_in_its_order() {
    let ids: Vec<String> = SET.iter().map(|n| format!("mod.{}", n.id)).collect();
    assert_eq!(rig::MODIFIERS, ids.as_slice());
    for node in SET {
        let kind = format!("mod.{}", node.id);
        assert_eq!(rig::label(&kind), node.name, "one name everywhere");
        for s in node.settings {
            assert_eq!(rig::default_value(&kind, s.name), Some(s.default));
        }
        for i in node.inputs {
            assert_eq!(i.ty.name(), "number", "value types only (NG-21)");
        }
    }
    assert_eq!(rig::default_value("mod.clamp", "max"), Some(1.));
    assert_eq!(rig::default_value("mod.math", "blend"), None);
}

#[test]
fn ng253_each_value_node_computes_the_same_in_every_domain() {
    let ab = [("A", 6.), ("B", 3.)];
    let results: Vec<f64> = MATH_OPS
        .iter()
        .map(|m| eval("math", &ab, &[], Some(m.name)))
        .collect();
    assert_eq!(results, [9., 3., 18., 2., 3., 6., 216.]);
    assert_eq!(eval("math", &ab, &[], Some("nope")), 9., "unknown ops add");
    assert_eq!(value_nodes::math_op(None).formula, "A + B");

    // Clamp: unwired Min/Max read their settings, swapped bounds still clamp.
    assert_eq!(eval("clamp", &[("A", 5.)], &[], None), 1.);
    assert_eq!(
        eval("clamp", &[("A", 5.)], &[("min", 9.), ("max", 2.)], None),
        5.
    );
    assert_eq!(eval("clamp", &[("A", -1.), ("Min", 0.5)], &[], None), 0.5);

    // Linear Blend: the blend is held to 0..1.
    assert_eq!(eval("blend", &ab, &[("blend", 0.5)], None), 4.5);
    assert_eq!(
        eval("blend", &[("A", 6.), ("B", 3.), ("Blend", 7.)], &[], None),
        3.
    );

    // Switch: picks among the wired inputs other than Index, in name order.
    let choices = [("C", 30.), ("A", 10.), ("B", 20.)];
    assert_eq!(eval("switch", &choices, &[("index", 2.)], None), 30.);
    assert_eq!(eval("switch", &choices, &[("index", 9.)], None), 0.);
    let wired_index = [("Index", 1.), ("A", 10.), ("B", 20.)];
    assert_eq!(eval("switch", &wired_index, &[], None), 20.);

    // Expression: the domain evaluates its formula.
    assert_eq!(eval("expression", &[], &[], None), 42.);
    assert_eq!(
        value_nodes::get("expression").unwrap().more,
        MoreInputs::Formula
    );
    assert!(
        value_nodes::evaluate(
            "bevel",
            &Eval {
                input: &|_| None,
                setting: &|_| 0.,
                op: None,
                wired: &[],
                expression: &|| 0.,
            }
        )
        .is_none()
    );
}

#[test]
fn ng253_a_rig_modifier_shows_and_computes_the_shared_node() {
    let mut e = Editor::default();
    for _ in 0..2 {
        e.scene.new_mesh().unwrap();
    }
    let (a, b) = (e.scene.items[0].id, e.scene.items[1].id);
    ok(
        &mut e,
        &format!("operandi.channel.setValues channels:{{{a}:pos.X}} values:0.25"),
    );
    ok(
        &mut e,
        &format!("operandi.rig.modifierAdd kind:clamp inputs:A={a}:pos.X output:{b}:pos.Y"),
    );
    let piece = e.scene.animation.rig.pieces.last().unwrap().clone();
    assert_eq!(rig::channel_names(&piece), ["enable", "min", "max"]);
    let model = rig_schematic::build(&e.scene);
    let node = model.nodes.iter().find(|n| n.piece).unwrap();
    assert_eq!(node.inputs, ["A", "Min", "Max"], "the shared inputs");
    let world = rig_eval::evaluate(&e.scene);
    let applied = rig_eval::apply(&e.scene, &world, false).expect("the rig runs");
    let y = animation::read(
        &applied,
        &animation::ChannelKey::parse(&format!("{b}:pos.Y")).unwrap(),
    )
    .expect("a channel");
    assert!((y - 0.25).abs() < 1e-9, "0.25 is inside 0..1: {y}");
}

#[test]
fn ng253_kinds_lists_the_shared_set_with_settings_and_materialx() {
    let mut e = Editor::default();
    let kinds: Value =
        serde_json::from_str(&ok(&mut e, "operandi.graph.kinds level:rig").unwrap()).unwrap();
    let values: Vec<&Value> = kinds
        .as_array()
        .unwrap()
        .iter()
        .filter(|k| k["family"] == "value")
        .collect();
    let ids: Vec<&str> = values
        .iter()
        .map(|k| k["valueNode"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["expression", "blend", "math", "clamp", "switch"]);
    let clamp = values.iter().find(|k| k["valueNode"] == "clamp").unwrap();
    assert_eq!(clamp["materialx"], "clamp");
    assert_eq!(clamp["settings"][1]["name"], "max");
    assert_eq!(clamp["settings"][1]["default"], 1.);
    let math = values.iter().find(|k| k["valueNode"] == "math").unwrap();
    assert_eq!(math["ops"][1]["op"], "subtract");
    assert_eq!(math["ops"][1]["materialx"], "subtract");
    let expression = values
        .iter()
        .find(|k| k["valueNode"] == "expression")
        .unwrap();
    assert!(expression["materialx"].is_null(), "no MaterialX node");
}
