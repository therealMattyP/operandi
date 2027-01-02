//! A Node Material level's port columns (NG-272): what they hold, and that
//! gestures on them reach the level's own ends.
use super::material_canvas::tests::{app, frame, model, node, on_screen};
use crate::Operandi;
use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::marking::SelectOp;
use crate::node_canvas::model::{BoxId, CanvasBox, PortDrag, PortRef, Side};
use crate::nodes::material_columns::on_level;
use crate::nodes::material_level::AddTo;
use crate::nodes::schematic_banks::{BAR_INSET, COLUMNS, PAD_ALONG};
use crate::tests::pointer;
use eframe::egui::{Context, Event, Modifiers, Pos2, pos2, vec2};
use operandi_core::material_graph::OUTPUT_KEY;
use operandi_core::nodes::mtlx_graph::INPUT_KEY;

fn names(app: &mut Operandi) -> Vec<(String, Side)> {
    let m = model(app);
    let ports = node(&m, COLUMNS).ports.iter();
    ports.map(|p| (p.name.clone(), p.side)).collect()
}

/// What feeds input `end` of the level shown.
fn source(app: &mut Operandi, end: &str) -> Option<String> {
    let level = app.material_level().unwrap();
    let mut wires = level.graph.wires.iter();
    let wire = wires.find(|w| w.to.to_string() == end)?;
    Some(wire.from.to_string())
}

fn steps(app: &Operandi) -> usize {
    app.editor.history.undo.len()
}

/// Where the left column's first port takes wires, on screen: the panel
/// is 700 high.
fn left_port(app: &Operandi, columns: &CanvasBox) -> Pos2 {
    let depth = columns.banks.unwrap().depth[0];
    pos2(BAR_INSET + depth * app.graph_window.zoom, 350.)
}

#[test]
fn ng272_the_graphs_top_ends_in_the_material_output() {
    let (mut app, _) = app();
    let ports = names(&mut app);
    assert!(
        ports.iter().all(|(_, side)| *side == Side::Input),
        "{ports:?}"
    );
    assert!(
        ports.contains(&("out:surfaceshader".into(), Side::Input)),
        "{ports:?}"
    );
    let m = model(&mut app);
    assert!(m.boxes.iter().all(|b| b.id.0 != OUTPUT_KEY));
    let wire = m.wires.iter().find(|w| w.to.node.0 == COLUMNS).unwrap();
    assert_eq!(wire.from.node.0, "free:Surface");
    // The wire keeps the level's own name.
    assert_eq!(wire.id, "level:output.surfaceshader");
}

#[test]
fn every_wire_ends_on_a_port_that_is_drawn() {
    let (mut app, _) = app();
    for inside in [false, true] {
        if inside {
            app.material_go_in("group:Wear");
        }
        let m = model(&mut app);
        for end in m.wires.iter().flat_map(|w| [&w.from, &w.to]) {
            assert!(
                node(&m, &end.node.0).port(&end.port, end.side).is_some(),
                "{end:?}"
            );
        }
    }
}

#[test]
fn a_columns_port_is_its_end_nodes() {
    for (side, column, own) in [
        (Side::Output, "in:amount.x", (INPUT_KEY, "amount.x")),
        (Side::Input, "out:rough", (OUTPUT_KEY, "rough")),
    ] {
        let there = PortRef::new(COLUMNS, column, side);
        assert_eq!(on_level(&there), PortRef::new(own.0, own.1, side));
    }
    let node = PortRef::new("free:Mix", "fg", Side::Input);
    assert_eq!(on_level(&node), node);
}

#[test]
fn fit_leaves_the_nodes_clear_of_the_columns() {
    let (mut app, _) = app();
    let m = model(&mut app);
    let columns = node(&m, COLUMNS);
    let [left, right] = columns.banks.unwrap().depth;
    let room = columns.page_rect();
    for b in m.boxes.iter().filter(|b| b.id.0 != COLUMNS) {
        let r = b.page_rect();
        assert!(r.left() >= room.left() + left + PAD_ALONG - 0.1);
        assert!(r.right() <= room.right() - right - PAD_ALONG + 0.1);
    }
}

#[test]
fn the_mouse_wires_from_a_column_and_back_onto_it() {
    let (mut app, _) = app();
    app.material_go_in("group:Wear");
    let ctx = Context::default();
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    let m = model(&mut app);
    let half = node(&m, "free:Half");
    let in2 = half.port("in2", Side::Input).unwrap().y;
    let in2 = on_screen(&app, pos2(half.rect[0], half.rect[1] + in2));
    let amount = left_port(&app, node(&m, COLUMNS));
    let drag = |app: &mut Operandi, a: Pos2, b: Pos2| {
        frame(app, &ctx, vec![Event::PointerMoved(a)]);
        frame(app, &ctx, vec![pointer(a, true, Modifiers::NONE)]);
        frame(app, &ctx, vec![Event::PointerMoved(a.lerp(b, 0.5))]);
        frame(app, &ctx, vec![Event::PointerMoved(b)]);
        frame(app, &ctx, vec![pointer(b, false, Modifiers::NONE)]);
        frame(app, &ctx, vec![]);
    };
    let count = steps(&app);
    drag(&mut app, amount, in2);
    let fed = source(&mut app, "free:Half.in2");
    assert_eq!(fed.as_deref(), Some("level:input.amount"), "{}", app.status);
    assert_eq!(steps(&app), count + 1);
    app.execute("app.undo");
    assert_eq!(source(&mut app, "free:Half.in2"), None);
    // From the node to the column, let go beside the port: a new one
    // (NG-217).
    frame(&mut app, &ctx, vec![]);
    drag(&mut app, in2, pos2(BAR_INSET + 4., 550.));
    let fed = source(&mut app, "free:Half.in2");
    assert_eq!(fed.as_deref(), Some("level:input.in2"), "{}", app.status);
    assert!(app.graph_window.level.adding.is_none());
}

#[test]
fn a_wire_to_the_right_column_reaches_the_level_and_can_be_lifted_off() {
    let (mut app, _) = app();
    let to = PortRef::new(COLUMNS, "out:surfaceshader", Side::Input);
    let m = model(&mut app);
    let port = node(&m, COLUMNS).port(&to.port, to.side).unwrap();
    let from = PortRef::new("free:Surface", "out", Side::Output);
    assert_eq!(port.drag, PortDrag::LiftWire { from: from.clone() });
    app.material_canvas_event(CanvasEvent::WireDropped {
        from: from.clone(),
        lifted: Some(to.clone()),
        drop: WireDrop::Empty,
    });
    assert_eq!(source(&mut app, "level:output.surfaceshader"), None);
    app.material_canvas_event(CanvasEvent::WireDropped {
        from,
        lifted: None,
        drop: WireDrop::Compatible { to },
    });
    let fed = source(&mut app, "level:output.surfaceshader");
    assert_eq!(fed.as_deref(), Some("free:Surface.out"), "{}", app.status);
}

#[test]
fn nothing_is_added_under_a_column_and_a_box_leaves_it_out() {
    let (mut app, _) = app();
    let ctx = Context::default();
    frame(&mut app, &ctx, vec![]);
    let at = pos2(BAR_INSET + 4., 350.);
    frame(&mut app, &ctx, vec![Event::PointerMoved(at)]);
    frame(&mut app, &ctx, vec![]);
    app.material_canvas_event(CanvasEvent::ContextMenu {
        hits: Hits::default(),
        page: Pos2::ZERO,
        screen: at,
    });
    assert!(app.graph_window.level.adding.is_none());
    app.material_canvas_event(CanvasEvent::Marked {
        boxes: vec![BoxId::new(COLUMNS), BoxId::new("free:Mix")],
        wires: vec![],
        op: SelectOp::Replace,
    });
    let selected = &app.graph_window.level.shell.selected;
    assert_eq!(*selected, ["free:Mix".to_string()].into());
}

/// The wire into the material output carries a finished surface, which no
/// listed node passes on: the reason shows where the click was.
#[test]
fn a_wire_nothing_fits_says_why_by_the_pointer() {
    let (mut app, _) = app();
    let ctx = Context::default();
    let at = pos2(500., 350.);
    let ask = |app: &mut Operandi| {
        frame(app, &ctx, vec![Event::PointerMoved(at)]);
        app.material_canvas_event(CanvasEvent::ContextMenu {
            hits: Hits {
                wire: Some("level:output.surfaceshader".into()),
                ..Hits::default()
            },
            page: Pos2::ZERO,
            screen: at,
        });
        frame(app, &ctx, vec![]);
    };
    let shown = |app: &Operandi| app.graph_window.level.shell.no_add.clone();
    ask(&mut app);
    assert!(app.graph_window.level.adding.is_none());
    let (_, why) = shown(&app).expect("a reason");
    assert!(why.contains("No node can go on this wire"), "{why}");
    // It stays while the pointer does, and goes once it leaves.
    frame(&mut app, &ctx, vec![Event::PointerMoved(at + vec2(5., 0.))]);
    assert!(shown(&app).is_some());
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(at + vec2(90., 0.))],
    );
    assert!(shown(&app).is_none());
    // A list that opens takes its place.
    ask(&mut app);
    app.material_add_open(AddTo::At(Pos2::ZERO), at);
    assert!(shown(&app).is_none() && app.graph_window.level.adding.is_some());
}

#[test]
fn a_node_put_into_a_columns_wire_goes_beside_the_other_end() {
    let (mut app, _) = app();
    app.material_go_in("group:Wear");
    let before = node(&model(&mut app), "free:Half").page_rect();
    let to = AddTo::Into("level:output.rough".into());
    app.material_add_open(to.clone(), Pos2::ZERO);
    let adding = app.graph_window.level.adding.clone().unwrap();
    let invert = adding.offers.iter().find(|o| o.kind.label == "Invert");
    app.material_add(invert.unwrap(), &to).unwrap();
    let m = model(&mut app);
    let new = node(&m, "free:Invert").page_rect();
    assert!(new.left() > before.right(), "{new:?} {before:?}");
    assert!((node(&m, "free:Half").page_rect().min - before.min).length() < 0.1);
}

#[test]
fn a_blender_style_graph_has_columns_too() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/node-graphs/tinted_noise_group.json"
    );
    let mut app = crate::tests::box_app();
    app.execute(&format!("operandi.nodeMaterial.import filename:{file}"));
    let graphs = &app.editor.scene.shader_tree.node_graphs.graphs;
    let id = graphs.last().expect("imported").id;
    app.execute(&format!("operandi.graph.openLevel level:mtlx:{id}"));
    assert_eq!(names(&mut app), [("out:Surface".into(), Side::Input)]);
    let m = model(&mut app);
    let card = m.boxes.iter().find(|b| b.opens).unwrap();
    app.material_go_in(&card.id.0);
    assert_eq!(
        names(&mut app),
        [
            ("in:Color".into(), Side::Output),
            ("out:Color".into(), Side::Input)
        ]
    );
}
