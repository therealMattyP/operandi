//! Wiring, cutting and deleting on a Node Material's graph (NG-311e).
use super::super::material_canvas::tests::{app, frame, model, node as shown, on_screen};
use super::*;
use crate::node_canvas::events::CanvasEvent;
use crate::nodes::material_level::InputPick;
use crate::tests::pointer;
use eframe::egui::{Context, Event, Modifiers, Pos2};

fn out(node: &str, port: &str) -> PortRef {
    PortRef::new(node, port, Side::Output)
}

fn input(node: &str, port: &str) -> PortRef {
    PortRef::new(node, port, Side::Input)
}

/// Lets a wire go as the canvas reports it.
fn drop_wire(app: &mut Operandi, from: &PortRef, lifted: Option<&PortRef>, drop: WireDrop) {
    app.material_event(CanvasEvent::WireDropped {
        from: from.clone(),
        lifted: lifted.cloned(),
        drop,
    });
}

fn onto(to: &PortRef) -> WireDrop {
    WireDrop::Compatible { to: to.clone() }
}

/// The output wired into `end` (`free:Mix.fg`).
pub(in crate::rigging) fn source(app: &mut Operandi, end: &str) -> Option<String> {
    let level = app.material_level().unwrap();
    let mut wires = level.graph.wires.iter();
    let w = wires.find(|w| w.to.to_string() == end)?;
    Some(w.from.to_string())
}

fn steps(app: &Operandi) -> usize {
    app.editor.history.undo.len()
}

#[test]
fn ng180_a_wire_connects_in_one_undo_step_and_moves_nothing() {
    let (mut app, _) = app();
    let places = |app: &mut Operandi| -> Vec<[f32; 2]> {
        let boxes = model(app).boxes;
        boxes.iter().map(|b| [b.rect[0], b.rect[1]]).collect()
    };
    let (before, count) = (places(&mut app), steps(&app));
    // From the input back to the output works the same (NG-180).
    let (from, to) = (input("group:Wear", "amount"), out("free:Spare", "out"));
    drop_wire(&mut app, &from, None, onto(&to));
    assert_eq!(
        source(&mut app, "group:Wear.amount").as_deref(),
        Some("free:Spare.out"),
        "{}",
        app.status
    );
    assert_eq!(steps(&app), count + 1);
    assert_eq!(places(&mut app), before);
    app.execute("app.undo");
    assert_eq!(source(&mut app, "group:Wear.amount"), None);
    app.execute("app.redo");
    assert!(source(&mut app, "group:Wear.amount").is_some());
}

#[test]
fn ng185_a_refused_wire_says_why_and_changes_nothing() {
    let (mut app, _) = app();
    let count = steps(&app);
    let (from, to) = (out("free:Mix", "out"), input("free:Noise", "amplitude"));
    let why = app.material_wires(|w| w.refusal(&from, &to)).unwrap();
    assert_eq!(why.as_deref(), Some("That wire would make a loop"));
    drop_wire(&mut app, &from, None, WireDrop::Incompatible { to });
    assert_eq!(app.status, "That wire would make a loop");
    assert_eq!(steps(&app), count);
}

#[test]
fn ng182_replacing_a_wire_asks_first() {
    let (mut app, _) = app();
    let count = steps(&app);
    let (from, to) = (out("free:Spare", "out"), input("free:Mix", "mix"));
    drop_wire(&mut app, &from, None, onto(&to));
    let ask = app.graph_window.level.replace.clone().expect("asks");
    assert_eq!(
        ask.message,
        "Mix.mix already has a wire from Noise.out.g. Replace it with the wire from Spare.out?"
    );
    assert_eq!(steps(&app), count, "nothing yet");
    app.graph_window.level.replace = None;
    assert!(app.material_steps(&ask.label, ask.edits));
    assert_eq!(
        source(&mut app, "free:Mix.mix").as_deref(),
        Some("free:Spare.out")
    );
    assert_eq!(steps(&app), count + 1);
    // The same wire again does nothing.
    drop_wire(&mut app, &from, None, onto(&to));
    assert!(app.graph_window.level.replace.is_none());
    assert_eq!(steps(&app), count + 1);
}

#[test]
fn ng183_a_picked_up_wire_moves_or_disconnects() {
    let (mut app, _) = app();
    let count = steps(&app);
    let (from, fg) = (out("free:Noise", "out"), input("free:Mix", "fg"));
    let bg = input("free:Mix", "bg");
    let m = model(&mut app);
    let drag = |b: &PortRef| {
        shown(&m, &b.node.0)
            .port(&b.port, b.side)
            .unwrap()
            .drag
            .clone()
    };
    use crate::node_canvas::model::PortDrag;
    assert_eq!(drag(&fg), PortDrag::LiftWire { from: from.clone() });
    assert_eq!(drag(&bg), PortDrag::StartWire);
    drop_wire(&mut app, &from, Some(&fg), onto(&bg));
    assert_eq!(source(&mut app, "free:Mix.fg"), None);
    assert_eq!(
        source(&mut app, "free:Mix.bg").as_deref(),
        Some("free:Noise.out")
    );
    assert_eq!(steps(&app), count + 1);
    // Let go on empty space: disconnected, with no menu.
    app.graph_window.level.over = None;
    drop_wire(&mut app, &from, Some(&bg), WireDrop::Empty);
    assert_eq!(source(&mut app, "free:Mix.bg"), None);
    assert!(app.graph_window.level.adding.is_none());
    // Its own colour is back (NG-24).
    let level = app.material_level().unwrap();
    let own = graph_model::PortRef::parse("free:Mix.bg").unwrap();
    assert_eq!(level.values[&own].text, "0.8, 0.3, 0.1");
}

#[test]
fn ng181_a_nodes_body_takes_the_first_input_that_fits() {
    let (mut app, _) = app();
    app.graph_window.level.over = Some("free:Mix".into());
    let from = out("free:Noise", "out");
    // fg has a wire: bg is the first that is free.
    drop_wire(&mut app, &from, None, WireDrop::Empty);
    assert_eq!(
        source(&mut app, "free:Mix.bg").as_deref(),
        Some("free:Noise.out")
    );
    // Nothing on Spare takes one, and it opens no menu.
    app.graph_window.level.over = Some("free:Spare".into());
    drop_wire(&mut app, &from, None, WireDrop::Empty);
    assert_eq!(app.status, "Nothing on Spare takes this wire");
    assert!(app.graph_window.level.adding.is_none());
}

#[test]
fn ng178_the_in_button_lists_the_other_inputs() {
    let (mut app, _) = app();
    let from = out("free:Spare", "out");
    let plus = input("free:Surface", ADD);
    let m = model(&mut app);
    assert!(shown(&m, "free:Surface").port(ADD, Side::Input).is_some());
    assert!(
        shown(&m, "group:Wear").port(ADD, Side::Input).is_none(),
        "shows all"
    );
    drop_wire(&mut app, &from, None, onto(&plus));
    let pick = app.graph_window.level.pick.clone().expect("a list");
    let rows = app.material_input_rows(&pick);
    let row = |name: &str| rows.iter().find(|r| r.name == name);
    assert!(row("base_metalness").unwrap().refused.is_none());
    assert_eq!(
        row("specular_color").unwrap().refused.as_deref(),
        Some("A float output can't drive a color3 input")
    );
    assert!(row("base_color").is_none(), "it has a row already");
    app.material_input_picked(&pick, "base_metalness");
    assert_eq!(
        source(&mut app, "free:Surface.base_metalness").as_deref(),
        Some("free:Spare.out")
    );
    // With no wire the input joins the rows, at its default.
    let pick = InputPick { wire: None, ..pick };
    let count = steps(&app);
    app.material_input_picked(&pick, "coat_weight");
    let m = model(&mut app);
    assert!(
        shown(&m, "free:Surface")
            .port("coat_weight", Side::Input)
            .is_some()
    );
    assert_eq!(steps(&app), count + 1);
}

#[test]
fn ng184_delete_and_cut_are_one_step_each() {
    let (mut app, _) = app();
    let count = steps(&app);
    app.material_event(CanvasEvent::Cut {
        wires: vec!["free:Mix.fg".into(), "free:Mix.mix".into()],
    });
    assert_eq!(app.status, "Cut 2 wires");
    assert_eq!(steps(&app), count + 1);
    assert_eq!(source(&mut app, "free:Mix.fg"), None);
    app.execute("app.undo");
    assert!(source(&mut app, "free:Mix.mix").is_some());
    // A wire and a node together; the material stays.
    let shell = &mut app.graph_window.level.shell;
    shell.selected = ["free:Mix", "level:output"].map(String::from).into();
    shell.selected_wires = ["free:Surface.specular_roughness".to_string()].into();
    app.material_event(CanvasEvent::DeleteKey { backspace: true });
    let m = model(&mut app);
    assert!(
        m.boxes.iter().all(|b| b.id.0 != "free:Mix"),
        "{}",
        app.status
    );
    let level = app.material_level().unwrap();
    let mut nodes = level.graph.nodes.iter();
    assert!(nodes.any(|n| n.key.to_string() == "level:output"));
    assert_eq!(source(&mut app, "free:Surface.specular_roughness"), None);
    assert_eq!(source(&mut app, "free:Surface.base_color"), None);
    assert_eq!(steps(&app), count + 1);
    app.execute("app.undo");
    shown(&model(&mut app), "free:Mix");
    // Alone, it is refused.
    app.graph_window
        .level
        .shell
        .select_only(Some("level:output".into()), None);
    app.material_event(CanvasEvent::DeleteKey { backspace: false });
    assert_eq!(app.status, "The graph's ends stay: every graph has them");
}

#[test]
fn inside_a_group_its_ends_take_wires() {
    let (mut app, _) = app();
    app.material_go_in("group:Wear");
    let (from, to) = (out("level:input", "amount"), input("free:Half", "in2"));
    drop_wire(&mut app, &from, None, onto(&to));
    assert_eq!(
        source(&mut app, "free:Half.in2").as_deref(),
        Some("level:input.amount"),
        "{}",
        app.status
    );
}

#[test]
fn a_blender_style_graph_refuses_every_edit() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/node-graphs/tinted_noise_group.json"
    );
    let mut app = crate::tests::box_app();
    app.execute(&format!("operandi.nodeMaterial.import filename:{file}"));
    let id = app
        .editor
        .scene
        .shader_tree
        .node_graphs
        .graphs
        .last()
        .unwrap()
        .id;
    app.execute(&format!("operandi.graph.openLevel level:mtlx:{id}"));
    let m = model(&mut app);
    let refuses = |p: &crate::node_canvas::model::Port| {
        matches!(p.drag, crate::node_canvas::model::PortDrag::Refuse(_))
    };
    assert!(m.boxes.iter().flat_map(|b| &b.ports).all(refuses));
    let count = steps(&app);
    app.status.clear();
    let key = m.boxes[0].id.0.clone();
    app.graph_window.level.shell.selected = [key].into();
    app.material_event(CanvasEvent::DeleteKey { backspace: false });
    assert!(!app.status.is_empty());
    let all = m.boxes.iter().filter(|b| b.id.0 != "columns");
    app.graph_window.level.shell.selected = all.map(|b| b.id.0.clone()).collect();
    for edit in [Operandi::material_group, Operandi::material_ungroup] {
        app.status.clear();
        edit(&mut app);
        assert!(!app.status.is_empty());
    }
    let to = crate::nodes::material_level::AddTo::At(Pos2::ZERO);
    app.material_add_open(to, Pos2::ZERO);
    assert!(app.graph_window.level.adding.is_none());
    assert_eq!(steps(&app), count);
}

#[test]
fn the_mouse_draws_a_wire_from_port_to_port_and_onto_a_body() {
    let (mut app, _) = app();
    let ctx = Context::default();
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    let m = model(&mut app);
    let dot = |app: &Operandi, p: &PortRef| {
        let b = shown(&m, &p.node.0);
        let port = b.port(&p.port, p.side).unwrap();
        let x = if p.side == Side::Input {
            b.rect[0]
        } else {
            b.rect[0] + b.rect[2]
        };
        on_screen(app, Pos2::new(x, b.rect[1] + port.y))
    };
    let drag = |app: &mut Operandi, a: Pos2, b: Pos2| {
        frame(app, &ctx, vec![Event::PointerMoved(a)]);
        frame(app, &ctx, vec![pointer(a, true, Modifiers::NONE)]);
        frame(app, &ctx, vec![Event::PointerMoved(a.lerp(b, 0.5))]);
        frame(app, &ctx, vec![Event::PointerMoved(b)]);
        frame(app, &ctx, vec![pointer(b, false, Modifiers::NONE)]);
        frame(app, &ctx, vec![]);
    };
    let spare = dot(&app, &out("free:Spare", "out"));
    let amount = dot(&app, &input("group:Wear", "amount"));
    drag(&mut app, spare, amount);
    assert_eq!(
        source(&mut app, "group:Wear.amount").as_deref(),
        Some("free:Spare.out"),
        "{}",
        app.status
    );
    // On the header of Mix: its body.
    let mix = shown(&m, "free:Mix").rect;
    let header = on_screen(&app, Pos2::new(mix[0] + 60., mix[1] + 10.));
    let noise = dot(&app, &out("free:Noise", "out"));
    drag(&mut app, noise, header);
    assert_eq!(
        source(&mut app, "free:Mix.bg").as_deref(),
        Some("free:Noise.out"),
        "{}",
        app.status
    );
}
