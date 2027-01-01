//! Rig nodes that feed each other: a modifier's output wired into other
//! modifiers and into several channels, fixed values in unwired inputs,
//! Logic, Math Multi, Measure Distance and Random, and Visible driven by
//! them (viewport, render and export alike).
use operandi_core::*;
use serde_json::Value;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("headless")
}

fn ok(e: &mut Editor, text: &str) -> Option<String> {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"))
}

fn item(e: &mut Editor) -> u64 {
    e.scene.new_mesh().unwrap();
    e.scene.items.last().unwrap().id
}

/// Adds an unwired modifier; its piece id.
fn node(e: &mut Editor, kind: &str) -> u64 {
    ok(e, &format!("operandi.rig.modifierAdd kind:{kind} item:0"));
    e.scene.animation.rig.pieces.last().unwrap().id
}

fn connect(e: &mut Editor, from: &str, to: &str) {
    ok(e, &format!("operandi.graph.connect from:{from} to:{to}"));
}

fn set(e: &mut Editor, port: &str, value: f64) {
    ok(e, &format!("operandi.graph.set port:{port} value:{value}"));
}

fn channel(item: u64, name: &str) -> animation::ChannelKey {
    animation::ChannelKey::new(item, name)
}

fn shown(e: &Editor, item: u64, name: &str) -> f64 {
    let s = e.evaluated(evaluate::Purpose::Final);
    animation::read(&s, &channel(item, name)).unwrap()
}

/// A switch box's `Option` (0..4) compared with 2: `logic` drives `target`.
fn option_scene() -> (Editor, u64, u64, u64) {
    let mut e = Editor::default();
    let (control, target) = (item(&mut e), item(&mut e));
    ok(
        &mut e,
        &format!("operandi.rig.userChannelAdd item:{control} name:Option type:integer"),
    );
    let logic = node(&mut e, "logic");
    connect(
        &mut e,
        &format!("item:{control}.Option"),
        &format!("piece:{logic}.A"),
    );
    set(&mut e, &format!("piece:{logic}.B"), 2.);
    (e, control, target, logic)
}

fn choose(e: &mut Editor, control: u64, option: u32) {
    ok(
        e,
        &format!("operandi.channel.setValues channels:{{{control}:Option}} values:{option}"),
    );
}

#[test]
fn nodes_feed_each_other_and_several_channels() {
    let mut e = Editor::default();
    let (a, b, c) = (item(&mut e), item(&mut e), item(&mut e));
    e.scene.item_mut(a).unwrap().transform.translation.x = 3.;
    let (double, plus) = (node(&mut e, "math"), node(&mut e, "math"));
    ok(
        &mut e,
        &format!("operandi.graph.setting node:piece:{double} name:operation value:multiply"),
    );
    set(&mut e, &format!("piece:{double}.B"), 2.);
    set(&mut e, &format!("piece:{plus}.B"), 1.);
    connect(
        &mut e,
        &format!("item:{a}.pos.X"),
        &format!("piece:{double}.A"),
    );
    connect(
        &mut e,
        &format!("piece:{double}.out"),
        &format!("piece:{plus}.A"),
    );
    connect(
        &mut e,
        &format!("piece:{plus}.out"),
        &format!("item:{b}.pos.Y"),
    );
    // A second and a third channel keep the first wire.
    connect(
        &mut e,
        &format!("piece:{plus}.out"),
        &format!("item:{c}.pos.Z"),
    );
    connect(
        &mut e,
        &format!("piece:{double}.out"),
        &format!("item:{c}.pos.X"),
    );
    let all = |e: &Editor| {
        [
            shown(e, b, "pos.Y"),
            shown(e, c, "pos.Z"),
            shown(e, c, "pos.X"),
        ]
    };
    assert_eq!(all(&e), [7., 7., 6.]);

    // The Schematic shows every wire from the node that makes the value.
    let s = rig_schematic::build(&e.scene);
    let from = |id: u64| {
        s.wires
            .iter()
            .filter(|w| w.from == format!("piece:{id}") && w.from_port == "out")
            .count()
    };
    assert_eq!((from(double), from(plus)), (2, 2));
    assert!(
        s.nodes
            .iter()
            .all(|n| !n.broken && !n.label.contains("missing"))
    );

    // Live values: each node's own output.
    let posed = e.evaluated(evaluate::Purpose::Final);
    let value = |node: u64| {
        rigging::schematic_values::port_value(
            &posed,
            &s.wires,
            &format!("piece:{node}"),
            "out",
            true,
        )
    };
    assert_eq!((value(double), value(plus)), (Some(6.), Some(7.)));

    // Saved and opened again.
    let saved = persistence::encode(&e.scene).unwrap();
    let again = Editor {
        scene: persistence::decode(&saved).unwrap(),
        ..Default::default()
    };
    assert_eq!(all(&again), [7., 7., 6.]);
}

#[test]
fn loops_are_refused_and_change_nothing() {
    let mut e = Editor::default();
    let (one, two) = (node(&mut e, "math"), node(&mut e, "logic"));
    connect(
        &mut e,
        &format!("piece:{one}.out"),
        &format!("piece:{two}.A"),
    );
    let before = e.scene.animation.rig.clone();
    for (from, to) in [(two, one), (one, one)] {
        let text = format!("operandi.graph.connect from:piece:{from}.out to:piece:{to}.A");
        assert!(line(&mut e, &text).is_err(), "{text}");
        assert_eq!(e.scene.animation.rig, before);
    }
}

#[test]
fn deleting_or_unwiring_a_node_in_a_chain_leaves_no_loose_ends() {
    let (mut e, _, target, logic) = option_scene();
    let next = node(&mut e, "math");
    connect(
        &mut e,
        &format!("piece:{logic}.out"),
        &format!("piece:{next}.A"),
    );
    connect(
        &mut e,
        &format!("piece:{next}.out"),
        &format!("item:{target}.pos.X"),
    );
    connect(
        &mut e,
        &format!("piece:{logic}.out"),
        &format!("item:{target}.pos.Y"),
    );
    connect(
        &mut e,
        &format!("piece:{logic}.out"),
        &format!("item:{target}.pos.Z"),
    );
    let full = e.scene.animation.rig.clone();
    ok(
        &mut e,
        &format!("operandi.graph.disconnect to:piece:{next}.A"),
    );
    assert!(rig::modifier_inputs(e.scene.animation.rig.piece(next).unwrap()).is_empty());
    e.dispatch(Command::Undo).unwrap();
    ok(
        &mut e,
        &format!("operandi.graph.delete nodes:{{piece:{logic}}}"),
    );
    let rig = &e.scene.animation.rig;
    // The next node stays without that input, the link from it is gone.
    assert_eq!(rig.pieces.iter().map(|p| p.id).collect::<Vec<_>>(), [next]);
    assert!(rig::modifier_inputs(&rig.pieces[0]).is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.animation.rig, full);
}

#[test]
fn logic_compares_with_and_without_fixed_values() {
    let mut e = Editor::default();
    let out = item(&mut e);
    let logic = node(&mut e, "logic");
    connect(
        &mut e,
        &format!("piece:{logic}.out"),
        &format!("item:{out}.pos.X"),
    );
    set(&mut e, &format!("piece:{logic}.True"), 10.);
    set(&mut e, &format!("piece:{logic}.False"), -10.);
    // For A below, equal to and above B = 2.
    for (op, want) in [
        ("equal", [false, true, false]),
        ("notEqual", [true, false, true]),
        ("greaterThan", [false, false, true]),
        ("greaterThanOrEqual", [false, true, true]),
        ("lessThan", [true, false, false]),
        ("lessThanOrEqual", [true, true, false]),
    ] {
        ok(
            &mut e,
            &format!("operandi.rig.modifierSet piece:{logic} op:{op}"),
        );
        set(&mut e, &format!("piece:{logic}.B"), 2.);
        for (a, want) in [1., 2., 3.].into_iter().zip(want) {
            set(&mut e, &format!("piece:{logic}.A"), a);
            assert_eq!(
                shown(&e, out, "pos.X"),
                if want { 10. } else { -10. },
                "{a} {op} 2"
            );
        }
    }
    for (op, want) in [("and", [false, false, true]), ("or", [false, true, true])] {
        ok(
            &mut e,
            &format!("operandi.rig.modifierSet piece:{logic} op:{op}"),
        );
        for ((a, b), want) in [(0., 0.), (1., 0.), (3., 2.)].into_iter().zip(want) {
            set(&mut e, &format!("piece:{logic}.A"), a);
            set(&mut e, &format!("piece:{logic}.B"), b);
            assert_eq!(shown(&e, out, "pos.X") > 0., want, "{a} {op} {b}");
        }
    }
    // A sum that is a rounding error away counts as equal.
    ok(
        &mut e,
        &format!("operandi.rig.modifierSet piece:{logic} op:equal"),
    );
    set(&mut e, &format!("piece:{logic}.A"), 0.1 + 0.2);
    set(&mut e, &format!("piece:{logic}.B"), 0.3);
    assert_eq!(shown(&e, out, "pos.X"), 10.);
    // The margin grows with the numbers (RLN-Q01), and goes for every
    // comparison, not for And and Or.
    for (a, b, equal) in [
        (0., 0.9e-10, true),
        (0., 1.1e-10, false),
        (1., 1.0000002, true),
        (1., 1.000001, false),
        (1000., 1000.0001, true),
        (1000., 1000.001, false),
        (-1000., -1000.0001, true),
    ] {
        set(&mut e, &format!("piece:{logic}.A"), a);
        set(&mut e, &format!("piece:{logic}.B"), b);
        for (op, want) in [
            ("equal", equal),
            ("notEqual", !equal),
            ("greaterThan", !equal && a > b),
            ("greaterThanOrEqual", equal || a > b),
            ("lessThan", !equal && a < b),
            ("lessThanOrEqual", equal || a < b),
        ] {
            ok(
                &mut e,
                &format!("operandi.rig.modifierSet piece:{logic} op:{op}"),
            );
            assert_eq!(shown(&e, out, "pos.X") > 0., want, "{a} {op} {b}");
        }
    }
    ok(
        &mut e,
        &format!("operandi.rig.modifierSet piece:{logic} op:or"),
    );
    set(&mut e, &format!("piece:{logic}.A"), 0.);
    set(&mut e, &format!("piece:{logic}.B"), 1e-12);
    assert_eq!(shown(&e, out, "pos.X"), 10., "anything but exactly 0");
    // Only its own operations.
    let err = line(
        &mut e,
        &format!("operandi.rig.modifierSet piece:{logic} op:power"),
    )
    .unwrap_err();
    assert!(err.contains("greaterThan"), "{err}");
}

#[test]
fn math_multi_and_switch_offer_a_port_for_one_more() {
    let mut e = Editor::default();
    let out = item(&mut e);
    let parts: Vec<u64> = (1..=4)
        .map(|n| {
            let i = item(&mut e);
            e.scene.item_mut(i).unwrap().transform.translation.x = f64::from(n);
            i
        })
        .collect();
    let multi = node(&mut e, "mathMulti");
    connect(
        &mut e,
        &format!("piece:{multi}.out"),
        &format!("item:{out}.pos.X"),
    );
    let ports = |e: &Editor| {
        let s = rig_schematic::build(&e.scene);
        s.nodes.into_iter().find(|n| n.id == multi).unwrap().inputs
    };
    assert_eq!(ports(&e), ["A", "B"]);
    for (part, port) in parts.iter().zip(["A", "B", "C", "D"]) {
        assert!(ports(&e).iter().any(|p| p == port), "{port} is offered");
        connect(
            &mut e,
            &format!("item:{part}.pos.X"),
            &format!("piece:{multi}.{port}"),
        );
    }
    assert_eq!(ports(&e), ["A", "B", "C", "D", "E"]);
    for (op, want) in [
        ("add", 10.),
        ("subtract", -8.),
        ("multiply", 24.),
        ("divide", 1. / 24.),
        ("min", 1.),
        ("max", 4.),
        ("average", 2.5),
    ] {
        ok(
            &mut e,
            &format!("operandi.rig.modifierSet piece:{multi} op:{op}"),
        );
        assert!((shown(&e, out, "pos.X") - want).abs() < 1e-12, "{op}");
    }
}

#[test]
fn distance_and_random() {
    let mut e = Editor::default();
    let (a, out) = (item(&mut e), item(&mut e));
    e.scene.item_mut(a).unwrap().transform.translation = glam::DVec3::new(3., 4., 12.);
    let distance = node(&mut e, "measureDistance");
    for axis in ["X", "Y", "Z"] {
        connect(
            &mut e,
            &format!("item:{a}.world.pos.{axis}"),
            &format!("piece:{distance}.A.{axis}"),
        );
    }
    connect(
        &mut e,
        &format!("piece:{distance}.out"),
        &format!("item:{out}.pos.X"),
    );
    assert!((shown(&e, out, "pos.X") - 13.).abs() < 1e-12);

    let random = node(&mut e, "random");
    connect(
        &mut e,
        &format!("piece:{random}.out"),
        &format!("item:{out}.pos.Y"),
    );
    set(&mut e, &format!("piece:{random}.Min"), 5.);
    set(&mut e, &format!("piece:{random}.Max"), 7.);
    let mut seen = Vec::new();
    for seed in 0..50 {
        set(&mut e, &format!("piece:{random}.Seed"), f64::from(seed));
        let v = shown(&e, out, "pos.Y");
        assert!((5. ..7.).contains(&v) && !seen.contains(&v), "{seed}: {v}");
        assert_eq!(v, shown(&e, out, "pos.Y"), "the same seed, the same number");
        seen.push(v);
    }
    let mean = seen.iter().sum::<f64>() / 50.;
    assert!((5.6..6.4).contains(&mean), "spread over the range: {mean}");
    // Min above Max is the same range.
    let last = shown(&e, out, "pos.Y");
    set(&mut e, &format!("piece:{random}.Min"), 7.);
    set(&mut e, &format!("piece:{random}.Max"), 5.);
    assert_eq!(shown(&e, out, "pos.Y"), last);
}

#[test]
fn an_option_shows_and_hides_a_group_with_all_in_it() {
    let (mut e, control, group, logic) = option_scene();
    let child = item(&mut e);
    e.scene.item_mut(child).unwrap().parent = Some(group);
    // Option 2 shows the group; any other hides it with its children.
    set(&mut e, &format!("piece:{logic}.False"), 3.);
    connect(
        &mut e,
        &format!("piece:{logic}.out"),
        &format!("item:{group}.visible"),
    );
    let seen = |e: &Editor| {
        let s = e.evaluated(evaluate::Purpose::Final);
        let eye = [group, child].map(|i| s.shows(s.item(i).unwrap()));
        let view = [group, child].map(|i| s.drawn_in_viewport(i, true));
        assert_eq!(eye, view, "renders and 3D views agree");
        eye
    };
    for (option, want) in [(0, false), (2, true), (3, false), (2, true)] {
        choose(&mut e, control, option);
        assert_eq!(seen(&e), [want; 2], "option {option}");
    }
    // The document's own eyes stay as they were.
    choose(&mut e, control, 1);
    assert!(e.scene.items.iter().all(|i| i.visible));
}

/// RLN-Q03: only the driven Visible counts, whatever the item's eye says.
#[test]
fn a_driven_visible_stands_in_for_the_items_own_eye() {
    let mut e = Editor::default();
    let (value, group) = (item(&mut e), item(&mut e));
    let (plain, yes) = (item(&mut e), item(&mut e));
    for child in [plain, yes] {
        e.scene.item_mut(child).unwrap().parent = Some(group);
    }
    e.scene.item_mut(yes).unwrap().common.display.visible = item_common::DisplayVisible::Yes;
    // Its own eye is off, with all under it.
    let own = e.scene.item_mut(group).unwrap();
    (own.visible, own.hides_children) = (false, true);
    connect(
        &mut e,
        &format!("item:{value}.pos.X"),
        &format!("item:{group}.visible"),
    );
    let seen = |e: &Editor| {
        let s = e.evaluated(evaluate::Purpose::Final);
        let ids = [group, plain, yes];
        let eye = ids.map(|i| s.shows(s.item(i).unwrap()));
        let render = s.resolved_eyes();
        assert_eq!(eye, ids.map(|i| render.item(i).unwrap().visible));
        assert_eq!(eye, ids.map(|i| s.drawn_in_viewport(i, true)));
        eye
    };
    for (visible, want) in [
        (0., [true, true, true]),
        (1., [true, true, true]),
        (2., [false, true, true]),
        // A child set to Yes stays.
        (3., [false, false, true]),
    ] {
        ok(
            &mut e,
            &format!("operandi.channel.setValues channels:{{{value}:pos.X}} values:{visible}"),
        );
        assert_eq!(seen(&e), want, "Visible {visible}");
    }
}

/// A formula of several variables, each with its own wire.
#[test]
fn an_expression_reads_one_input_per_variable() {
    let mut e = Editor::default();
    let (from, out) = (item(&mut e), item(&mut e));
    e.scene.item_mut(from).unwrap().transform.translation = glam::DVec3::new(5., 7., 4.);
    let formula = node(&mut e, "expression");
    ok(
        &mut e,
        &format!("operandi.rig.modifierSet piece:{formula} expr:{{((A+B)/C) - D}}"),
    );
    for (channel, input) in [
        ("pos.X", "A"),
        ("pos.Y", "B"),
        ("pos.Z", "C"),
        ("scl.X", "D"),
    ] {
        connect(
            &mut e,
            &format!("item:{from}.{channel}"),
            &format!("piece:{formula}.{input}"),
        );
    }
    connect(
        &mut e,
        &format!("piece:{formula}.out"),
        &format!("item:{out}.pos.X"),
    );
    assert_eq!(shown(&e, out, "pos.X"), 2.);
}

#[test]
fn the_rig_query_gives_every_nodes_own_value() {
    let (mut e, control, target, logic) = option_scene();
    let next = node(&mut e, "math");
    set(&mut e, &format!("piece:{next}.B"), 4.);
    connect(
        &mut e,
        &format!("piece:{logic}.out"),
        &format!("piece:{next}.A"),
    );
    connect(
        &mut e,
        &format!("piece:{next}.out"),
        &format!("item:{target}.pos.X"),
    );
    choose(&mut e, control, 2);
    assert_eq!(shown(&e, target, "pos.X"), 5.);
    let answer = ok(&mut e, "operandi.rig.query").expect("an answer");
    let q: Value = serde_json::from_str(&answer).unwrap();
    let value = |id: u64| {
        let all = q["pieces"].as_array().unwrap();
        all.iter().find(|p| p["id"] == id).unwrap()["value"].as_f64()
    };
    assert_eq!((value(logic), value(next)), (Some(1.), Some(5.)));
}

/// Math `node` drives `pos.X` of two items whose own `pos.X` is 3: the first
/// as its own channel, the second through a link.
fn two_targets() -> (Editor, u64, [u64; 2]) {
    let mut e = Editor::default();
    let math = node(&mut e, "math");
    set(&mut e, &format!("piece:{math}.A"), 5.);
    let targets = [(); 2].map(|()| {
        let i = item(&mut e);
        e.scene.item_mut(i).unwrap().transform.translation.x = 3.;
        connect(
            &mut e,
            &format!("piece:{math}.out"),
            &format!("item:{i}.pos.X"),
        );
        i
    });
    (e, math, targets)
}

fn enable(e: &mut Editor, piece: u64, on: bool) {
    let on = u8::from(on);
    ok(
        e,
        &format!("operandi.rig.set piece:{piece} channel:enable value:{on}"),
    );
}

#[test]
fn a_node_that_is_off_or_divides_by_zero_gives_0() {
    let (mut e, math, targets) = two_targets();
    let both = |e: &Editor| targets.map(|i| shown(e, i, "pos.X"));
    assert_eq!(both(&e), [5., 5.]);
    enable(&mut e, math, false);
    assert_eq!(both(&e), [0., 0.], "turned off");
    enable(&mut e, math, true);
    assert_eq!(both(&e), [5., 5.]);
    ok(
        &mut e,
        &format!("operandi.rig.modifierSet piece:{math} op:divide"),
    );
    assert_eq!(both(&e), [0., 0.], "5 / 0");
    set(&mut e, &format!("piece:{math}.B"), 2.);
    assert_eq!(both(&e), [2.5, 2.5]);
    // RNB-20: a tiny divisor counts as 0.
    set(&mut e, &format!("piece:{math}.B"), 1e-12);
    assert_eq!(both(&e), [0., 0.], "5 / 1e-12");
}

/// RNB-21, 23: a formula with no answer drives 0. The next node still reads
/// infinity, so what it makes of it can be a plain number again.
#[test]
fn a_formula_without_an_answer_drives_0() {
    let mut e = Editor::default();
    let i = item(&mut e);
    e.scene.item_mut(i).unwrap().transform.translation.x = 3.;
    let math = node(&mut e, "math");
    set(&mut e, &format!("piece:{math}.B"), 2.);
    let formula = node(&mut e, "expression");
    let (from, to) = (format!("piece:{formula}.out"), format!("item:{i}.pos.X"));
    connect(&mut e, &from, &to);
    let mut shows = |expr: &str| {
        let line = format!("operandi.rig.modifierSet piece:{formula} expr:{{{expr}}}");
        ok(&mut e, &line);
        shown(&e, i, "pos.X")
    };
    assert_eq!(shows("6 / 2"), 3.);
    for expr in ["5 / 0", "-5 / 0", "0 / 0", "1 / (1 / 0)"] {
        assert_eq!(shows(expr), 0., "{expr}");
    }
    shows("5 / 0");
    let last = item(&mut e);
    connect(&mut e, &from, &format!("piece:{math}.A"));
    ok(
        &mut e,
        &format!("operandi.rig.modifierSet piece:{math} op:min"),
    );
    connect(
        &mut e,
        &format!("piece:{math}.out"),
        &format!("item:{last}.pos.X"),
    );
    assert_eq!(
        shown(&e, last, "pos.X"),
        2.,
        "the smaller of infinity and 2"
    );
}

/// An off node doesn't take a channel from a wire that is on.
#[test]
fn a_wire_that_is_on_wins_over_a_node_that_is_off() {
    let (mut e, math, [first, _]) = two_targets();
    let source = item(&mut e);
    e.scene.item_mut(source).unwrap().transform.translation.y = 8.;
    enable(&mut e, math, false);
    let line = format!("operandi.rig.linkAdd driven:{first}:pos.X driver:{source}:pos.Y");
    ok(&mut e, &line);
    assert_eq!(shown(&e, first, "pos.X"), 8.);
}

#[test]
fn an_input_fed_by_a_node_that_is_off_reads_0() {
    let (mut e, math, _) = two_targets();
    let (plus, multi, switch) = (
        node(&mut e, "math"),
        node(&mut e, "mathMulti"),
        node(&mut e, "switch"),
    );
    set(&mut e, &format!("piece:{plus}.A"), 10.);
    set(&mut e, &format!("piece:{plus}.B"), 1.);
    ok(
        &mut e,
        &format!("operandi.rig.modifierSet piece:{multi} op:multiply"),
    );
    let source = item(&mut e);
    e.scene.item_mut(source).unwrap().transform.translation.x = 4.;
    connect(
        &mut e,
        &format!("item:{source}.pos.X"),
        &format!("piece:{multi}.B"),
    );
    let outs = [plus, multi, switch].map(|n| {
        connect(
            &mut e,
            &format!("piece:{math}.out"),
            &format!("piece:{n}.A"),
        );
        let i = item(&mut e);
        e.scene.item_mut(i).unwrap().transform.translation.y = 7.;
        connect(
            &mut e,
            &format!("piece:{n}.out"),
            &format!("item:{i}.pos.Y"),
        );
        i
    });
    let all = |e: &Editor| outs.map(|i| shown(e, i, "pos.Y"));
    assert_eq!(all(&e), [6., 20., 5.]);
    enable(&mut e, math, false);
    assert_eq!(all(&e), [1., 0., 0.]);
}

#[test]
fn the_offer_of_one_more_input_is_no_port_in_queries() {
    let mut e = Editor::default();
    let source = item(&mut e);
    let multi = node(&mut e, "mathMulti");
    let ports = |e: &mut Editor| {
        let answer = ok(e, "operandi.graph.query").expect("an answer");
        let q: Value = serde_json::from_str(&answer).unwrap();
        let nodes = q["nodes"].as_array().unwrap().clone();
        let n = nodes
            .iter()
            .find(|n| n["key"] == format!("piece:{multi}"))
            .unwrap();
        let inputs = n["inputs"].as_array().unwrap();
        let names = inputs.iter().map(|p| p["name"].as_str().unwrap());
        names.map(String::from).collect::<Vec<_>>()
    };
    assert_eq!(ports(&mut e), ["A", "B"]);
    for port in ["A", "B"] {
        connect(
            &mut e,
            &format!("item:{source}.pos.X"),
            &format!("piece:{multi}.{port}"),
        );
    }
    // The canvas offers C now; the query lists it once it's wired.
    assert_eq!(ports(&mut e), ["A", "B"]);
    connect(
        &mut e,
        &format!("item:{source}.pos.X"),
        &format!("piece:{multi}.C"),
    );
    assert_eq!(ports(&mut e), ["A", "B", "C"]);
}
