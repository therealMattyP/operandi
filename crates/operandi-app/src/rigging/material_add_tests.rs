//! New nodes on a Node Material's graph (NG-457, NG-458, NG-173).
use super::super::material_canvas::tests::{app, frame, model, node as shown};
use super::super::material_wires::tests::source;
use super::*;
use eframe::egui::{Context, Event, Key, Modifiers};

fn open(app: &mut Operandi, to: AddTo) -> Adding {
    app.material_add_open(to, Pos2::ZERO);
    app.graph_window.level.adding.take().expect("offers")
}

fn add(app: &mut Operandi, to: AddTo, label: &str) {
    let adding = open(app, to);
    let offer = adding.offers.iter().find(|o| o.kind.label == label);
    app.material_add(offer.expect("offered"), &adding.to)
        .unwrap();
}

fn rects(app: &mut Operandi) -> Vec<(String, [f32; 4])> {
    let boxes = model(app).boxes;
    boxes.into_iter().map(|b| (b.id.0, b.rect)).collect()
}

#[test]
fn ng457_on_empty_space_a_node_lands_there_wired_to_nothing() {
    let (mut app, _) = app();
    let before = rects(&mut app);
    let count = app.editor.history.undo.len();
    // Right beside Mix, which has no reason to move.
    let mix = before.iter().find(|(k, _)| k == "free:Mix").unwrap().1;
    let at = Pos2::new(mix[0] - 230., mix[1] + 4.);
    add(&mut app, AddTo::At(at), "Noise");
    let new = shown(&model(&mut app), "free:Noise2").rect;
    // Places are saved to a hundredth of a unit.
    assert!((Pos2::new(new[0], new[1]) - at).length() < 0.1, "{new:?}");
    for (key, rect) in &before {
        assert_eq!(shown(&model(&mut app), key).rect, *rect, "{key} moved");
    }
    let level = app.material_level().unwrap();
    let on_new = |w: &operandi_core::nodes::graph_model::Wire| {
        [&w.from, &w.to]
            .iter()
            .any(|p| p.node.to_string() == "free:Noise2")
    };
    assert!(!level.graph.wires.iter().any(on_new));
    let selected = &app.graph_window.level.shell.selected;
    assert_eq!(*selected, ["free:Noise2".to_string()].into());
    assert_eq!(app.editor.history.undo.len(), count + 1);
    app.execute("app.undo");
    assert_eq!(rects(&mut app), before);
}

#[test]
fn ng173_a_wire_offers_what_fits_and_joins_it() {
    let (mut app, _) = app();
    let from = PortRef::new("free:Noise", "out", Side::Output);
    let adding = open(&mut app, AddTo::From(from.clone(), Pos2::ZERO));
    let labels: Vec<_> = adding.offers.iter().map(|o| o.kind.label).collect();
    assert!(
        labels.contains(&"Mix") && !labels.contains(&"Position"),
        "{labels:?}"
    );
    add(
        &mut app,
        AddTo::From(from, Pos2::new(900., 500.)),
        "Multiply",
    );
    let fed = source(&mut app, "free:Multiply.in1");
    assert_eq!(fed.as_deref(), Some("free:Noise.out"), "{}", app.status);
    // Dragged back from an input: the new node feeds it, on its left.
    let into = PortRef::new("group:Wear", "amount", Side::Input);
    add(
        &mut app,
        AddTo::From(into, Pos2::new(0., 900.)),
        "Cell Noise",
    );
    let fed = source(&mut app, "group:Wear.amount").unwrap();
    let m = model(&mut app);
    let new = shown(&m, fed.split('.').next().unwrap()).rect;
    assert_eq!(new[0] + new[2], 0.);
}

#[test]
fn ng458_into_a_link_it_goes_between_and_makes_room() {
    let (mut app, _) = app();
    let before = rects(&mut app);
    let count = app.editor.history.undo.len();
    add(
        &mut app,
        AddTo::Into("free:Surface.base_color".into()),
        "Multiply",
    );
    assert_eq!(
        source(&mut app, "free:Multiply.in1").as_deref(),
        Some("free:Mix.out")
    );
    let fed = source(&mut app, "free:Surface.base_color");
    assert_eq!(fed.as_deref(), Some("free:Multiply.out"));
    let m = model(&mut app);
    let (a, new, b) = (
        shown(&m, "free:Mix").rect,
        shown(&m, "free:Multiply").rect,
        shown(&m, "free:Surface").rect,
    );
    assert!(new[0] >= a[0] + a[2] + ROOM - 1., "{a:?} {new:?}");
    assert!(b[0] >= new[0] + new[2] + ROOM - 1., "{new:?} {b:?}");
    assert_eq!(app.editor.history.undo.len(), count + 1);
    app.execute("app.undo");
    assert_eq!(rects(&mut app), before);
}

#[test]
fn a_node_added_in_a_group_stays_in_it() {
    let (mut app, _) = app();
    app.material_go_in("group:Wear");
    add(&mut app, AddTo::Into("level:output.rough".into()), "Invert");
    let fed = source(&mut app, "level:output.rough");
    assert_eq!(fed.as_deref(), Some("free:Invert.out"), "{}", app.status);
}

#[test]
fn ng170_tab_opens_the_browser_and_escape_adds_nothing() {
    let (mut app, _) = app();
    let ctx = Context::default();
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame(&mut app, &ctx, vec![]);
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(Pos2::new(500., 600.))],
    );
    let count = app.editor.history.undo.len();
    frame(&mut app, &ctx, vec![key(Key::Tab)]);
    assert!(app.graph_window.level.adding.is_some());
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![key(Key::Escape)]);
    frame(&mut app, &ctx, vec![]);
    assert!(app.graph_window.level.adding.is_none());
    assert_eq!(app.editor.history.undo.len(), count);
}
