//! Values of a Node Material's graph in its nodes and in the side panel
//! (#2725): what shows, one undo step an edit or a drag, Esc, and that a
//! wired or read-only input can't be changed.
use super::super::material_canvas::tests::{app, frame, model, node, on_screen};
use super::*;
use crate::node_canvas::model::{BoxId, CanvasModel};
use crate::tests::pointer;
use eframe::egui::{Context, Event, Modifiers, Pos2};

const MIX: &str = "free:Mix";

fn at(node: &str, port: &str) -> PortRef {
    PortRef::parse(&format!("{node}.{port}")).unwrap()
}

/// The values on `key`'s box: each input and its field's text.
fn shown(app: &mut Operandi, key: &str) -> Vec<(String, String)> {
    model(app);
    let fields = app.graph_window.level.fields();
    let own = &fields[&BoxId::new(key)];
    let text = |f: &Field| match f {
        Field::Cell(c) => c.text.clone(),
        Field::Swatch(s) => format!("{:?}", s.rgb),
    };
    let list = own.values.iter();
    list.map(|(p, f)| (port_name(p), text(f))).collect()
}

fn edit(app: &mut Operandi, port: &PortRef, what: ValueEdit) {
    let level = app.material_level().unwrap();
    app.material_values_edit(&level, vec![(port.clone(), what)]);
}

fn drag(dx: f64, started: bool, stopped: bool, cancel: bool) -> ValueEdit {
    ValueEdit::Cell(CellEdit::Drag {
        dx,
        started,
        stopped,
        cancel,
    })
}

fn steps(app: &Operandi) -> usize {
    app.editor.history.undo.len()
}

fn text(app: &mut Operandi, port: &PortRef) -> String {
    let level = app.material_level().unwrap();
    level.values[&port.whole()].text.clone()
}

fn strings(list: &[(&str, &str)]) -> Vec<(String, String)> {
    let own = |s: &str| s.to_owned();
    list.iter().map(|(a, b)| (own(a), own(b))).collect()
}

#[test]
fn ng95_a_node_shows_the_values_no_wire_drives() {
    let (mut app, _) = app();
    // fg and mix are wired; bg is a colour: its swatch.
    assert_eq!(shown(&mut app, MIX), strings(&[("bg", "[0.8, 0.3, 0.1]")]));
    assert_eq!(shown(&mut app, "group:Wear"), strings(&[("amount", "0.6")]));
    assert_eq!(shown(&mut app, "free:Spare"), strings(&[("value", "0.25")]));
    assert!(shown(&mut app, "free:Surface").is_empty());
    // A closed vector shows none until it opens (NG-120).
    assert!(shown(&mut app, "free:Noise").is_empty());
}

#[test]
fn ng120_a_vector_opens_into_parts_that_edit_alone() {
    let (mut app, _) = app();
    let amplitude = at("free:Noise", "amplitude");
    model(&mut app);
    let split = |on| ValueEdit::Split { on, every: false };
    edit(&mut app, &amplitude, split(true));
    let half = "0.5";
    assert_eq!(
        shown(&mut app, "free:Noise"),
        strings(&[
            ("amplitude.x", half),
            ("amplitude.y", half),
            ("amplitude.z", half)
        ])
    );
    let y = PortRef {
        component: Some("y".into()),
        ..amplitude.clone()
    };
    edit(&mut app, &y, ValueEdit::Cell(CellEdit::Typed("2".into())));
    assert_eq!(rows::numbers(&text(&mut app, &y)).unwrap(), [0.5, 2., 0.5]);
    edit(&mut app, &amplitude, split(false));
    assert!(shown(&mut app, "free:Noise").is_empty());
}

#[test]
fn a_typed_value_is_one_undo_step_and_bad_text_changes_nothing() {
    let (mut app, _) = app();
    let value = at("free:Spare", "value");
    let before = steps(&app);
    edit(
        &mut app,
        &value,
        ValueEdit::Cell(CellEdit::Typed("0.7".into())),
    );
    assert_eq!(text(&mut app, &value), "0.7");
    assert_eq!(steps(&app), before + 1);
    edit(
        &mut app,
        &value,
        ValueEdit::Cell(CellEdit::Typed("abc".into())),
    );
    assert_eq!(text(&mut app, &value), "0.7");
    assert_eq!(steps(&app), before + 1);
    app.execute("app.undo");
    assert_eq!(text(&mut app, &value), "0.25");
    app.execute("app.redo");
    assert_eq!(text(&mut app, &value), "0.7");
}

#[test]
fn a_drag_is_one_undo_step_and_esc_leaves_none() {
    let (mut app, _) = app();
    let value = at("free:Spare", "value");
    let before = steps(&app);
    edit(&mut app, &value, drag(10., true, false, false));
    edit(&mut app, &value, drag(10., false, false, false));
    assert_eq!(text(&mut app, &value), "0.35", "it follows the drag");
    edit(&mut app, &value, drag(0., false, true, false));
    assert_eq!(steps(&app), before + 1);
    // Another drag, taken back.
    edit(&mut app, &value, drag(40., true, false, false));
    assert_eq!(text(&mut app, &value), "0.55");
    edit(&mut app, &value, drag(0., false, true, true));
    assert_eq!(text(&mut app, &value), "0.35");
    assert_eq!(steps(&app), before + 1);
    assert!(app.graph_window.level.dragged.is_none());
}

#[test]
fn a_side_panel_drag_is_one_undo_step_too() {
    let (mut app, _) = app();
    let value = at("free:Spare", "value");
    let before = steps(&app);
    for v in [0.3, 0.4, 0.5] {
        edit(&mut app, &value, ValueEdit::Slide(v));
    }
    edit(&mut app, &value, ValueEdit::SlideEnd(false));
    assert_eq!(text(&mut app, &value), "0.5");
    assert_eq!(steps(&app), before + 1);
    edit(&mut app, &value, ValueEdit::Slide(0.9));
    edit(&mut app, &value, ValueEdit::SlideEnd(true));
    assert_eq!(text(&mut app, &value), "0.5");
    assert_eq!(steps(&app), before + 1);
}

#[test]
fn a_colour_gesture_is_one_undo_step() {
    let (mut app, _) = app();
    let bg = at(MIX, "bg");
    let before = steps(&app);
    let gesture = colour_field::next_gesture();
    for red in [0.1, 0.2, 0.3] {
        edit(&mut app, &bg, ValueEdit::Colour([red, 0.5, 0.5], gesture));
    }
    assert_eq!(text(&mut app, &bg), "0.3, 0.5, 0.5");
    assert_eq!(steps(&app), before + 1);
    let next = colour_field::next_gesture();
    edit(&mut app, &bg, ValueEdit::Colour([1., 0.5, 0.5], next));
    assert_eq!(steps(&app), before + 2);
    app.execute("app.undo");
    app.execute("app.undo");
    assert_eq!(text(&mut app, &bg), "0.8, 0.3, 0.1");
}

#[test]
fn ng311b_a_default_joins_the_node_once_set_and_leaves_it_on_reset() {
    let (mut app, _) = app();
    let metal = at("free:Surface", "base_metalness");
    assert!(shown(&mut app, "free:Surface").is_empty());
    edit(&mut app, &metal, ValueEdit::Set(Some("0.4".into())));
    assert_eq!(
        shown(&mut app, "free:Surface"),
        strings(&[("base_metalness", "0.4")])
    );
    edit(&mut app, &metal, ValueEdit::Set(None));
    assert!(shown(&mut app, "free:Surface").is_empty());
}

/// A default dragged in the side panel stays where it is, there and on the
/// node, until the button is up (Sylvain, 2026-12-28).
#[test]
fn a_dragged_default_moves_only_after_the_drag() {
    let (mut app, _) = app();
    let ctx = Context::default();
    let metal = at("free:Surface", "base_metalness");
    frame(&mut app, &ctx, vec![]);
    let away = Pos2::new(5., 5.);
    frame(&mut app, &ctx, vec![pointer(away, true, Modifiers::NONE)]);
    for v in [0.2, 0.3] {
        edit(&mut app, &metal, ValueEdit::Slide(v));
        frame(&mut app, &ctx, vec![]);
        assert_eq!(text(&mut app, &metal), v.to_string(), "the picture follows");
        assert_eq!(app.graph_window.level.held, Some(metal.clone()));
        assert!(shown(&mut app, "free:Surface").is_empty());
    }
    edit(&mut app, &metal, ValueEdit::SlideEnd(false));
    frame(&mut app, &ctx, vec![pointer(away, false, Modifiers::NONE)]);
    assert_eq!(app.graph_window.level.held, None);
    assert_eq!(
        shown(&mut app, "free:Surface"),
        strings(&[("base_metalness", "0.3")])
    );
    // One already in use never leaves its place.
    edit(&mut app, &metal, ValueEdit::Slide(0.6));
    assert_eq!(app.graph_window.level.held, None);
}

#[test]
fn a_wired_input_is_refused_with_its_reason() {
    let (mut app, _) = app();
    let before = app.editor.revision;
    edit(
        &mut app,
        &at(MIX, "fg"),
        ValueEdit::Set(Some("1, 1, 1".into())),
    );
    assert!(app.status.contains("wired"), "{}", app.status);
    assert_eq!(app.editor.revision, before);
}

#[test]
fn inside_a_group_a_value_edits_that_node() {
    let (mut app, _) = app();
    app.material_go_in("group:Wear");
    assert_eq!(shown(&mut app, "free:Half"), strings(&[("in2", "0.5")]));
    let in2 = at("free:Half", "in2");
    edit(
        &mut app,
        &in2,
        ValueEdit::Cell(CellEdit::Typed("0.8".into())),
    );
    assert_eq!(text(&mut app, &in2), "0.8", "{}", app.status);
}

/// The middle of `port`'s field on screen.
fn field_at(app: &Operandi, m: &CanvasModel, key: &str, port: &str) -> Pos2 {
    let fields = app.graph_window.level.fields();
    let own = &fields[&BoxId::new(key)];
    let (_, f) = own
        .values
        .iter()
        .find(|(p, _)| port_name(p) == port)
        .unwrap();
    let (y, span) = match f {
        Field::Cell(c) => (c.y, c.span),
        Field::Swatch(s) => (s.y, s.span),
    };
    let corner = node(m, key).page_rect().min;
    on_screen(app, corner + vec2((span[0] + span[1]) / 2., y))
}

#[test]
fn the_mouse_drags_a_value_and_opens_a_colour() {
    let (mut app, _) = app();
    let ctx = Context::default();
    app.graph_window.pan = vec2(20., 60.);
    app.graph_window.zoom = 0.8;
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    let m = model(&mut app);
    let value = at("free:Spare", "value");
    let p = field_at(&app, &m, "free:Spare", "value");
    let (before, pan) = (steps(&app), app.graph_window.pan);
    frame(&mut app, &ctx, vec![Event::PointerMoved(p)]);
    frame(&mut app, &ctx, vec![pointer(p, true, Modifiers::NONE)]);
    for x in [20., 40.] {
        frame(&mut app, &ctx, vec![Event::PointerMoved(p + vec2(x, 0.))]);
    }
    let end = p + vec2(40., 0.);
    frame(&mut app, &ctx, vec![pointer(end, false, Modifiers::NONE)]);
    assert_eq!(text(&mut app, &value), "0.45", "{}", app.status);
    assert_eq!(steps(&app), before + 1);
    assert_eq!(app.graph_window.pan, pan, "the page stays");
    // A click on a colour's swatch opens the picker.
    let p = field_at(&app, &m, MIX, "bg");
    frame(&mut app, &ctx, vec![Event::PointerMoved(p)]);
    frame(&mut app, &ctx, vec![pointer(p, true, Modifiers::NONE)]);
    frame(&mut app, &ctx, vec![pointer(p, false, Modifiers::NONE)]);
    assert!(crate::colour_picker::is_open());
    crate::colour_picker::close();
}

#[test]
fn ng91_long_names_leave_room_for_values_and_neighbours_move_over() {
    let (mut app, _) = app();
    let long = at("free:Surface", "specular_roughness_anisotropy");
    let place = |app: &mut Operandi, key: &str| node(&model(app), key).page_rect();
    edit(&mut app, &long, ValueEdit::Set(Some("0.4".into())));
    let fields = {
        model(&mut app);
        app.graph_window.level.fields()
    };
    let own = &fields[&BoxId::new("free:Surface")];
    let Field::Cell(cell) = &own.values[0].1 else {
        panic!("a number")
    };
    assert!(cell.span[1] - cell.span[0] > 40., "{:?}", cell.span);
    let surface = place(&mut app, "free:Surface");
    let m = model(&mut app);
    for b in m.boxes.iter().filter(|b| b.id.0 != "free:Surface") {
        assert!(!b.page_rect().intersects(surface), "{}", b.id.0);
    }
}
