//! The canvas options the Node View board needs (One Schematic step 3,
//! decisions D1, D2, D3, D5, D7 and D8): each is off by default, so the
//! graph and the Schematic don't change, and each is tested on and off.
use super::events::{CanvasEvent, WireDrop};
use super::geometry_tests::{node, port};
use super::gesture::{CanvasState, PointerFrame, StepInput};
use super::gesture_tests::{A_OUT, B_IN, EMPTY, accepts, editable};
use super::model::{BoxId, CanvasModel, PortDrag, PortRef, Side};
use super::nav::SimpleNav;
use super::style::{CanvasStyle, DragHit, KeyFocus, PanAnchor, PortPick};
use super::view::CanvasView;
use eframe::egui::{PointerButton, Pos2, Rect, Vec2, pos2, vec2};

/// How far a drag moves before it starts (egui's click distance is 6).
const FIRST_STEP: f32 = 7.;

/// One whole drag with `button` on `model`: pressed at `from`, started
/// `FIRST_STEP` towards `to`, moved to `to` and let go. Every event, and
/// how far the view panned.
fn drag(
    model: &CanvasModel,
    style: &CanvasStyle,
    button: PointerButton,
    from: Pos2,
    to: Pos2,
) -> (Vec<CanvasEvent>, Vec2) {
    let mut state = CanvasState::default();
    let mut view = CanvasView::default();
    let cx = StepInput {
        pinned: None,
        fan: &super::gesture::NO_FAN,
        model,
        style,
        nav: &SimpleNav,
        accepts: &accepts,
        tool: None,
        panel: Rect::from_min_size(Pos2::ZERO, vec2(800., 600.)),
    };
    let first = from + (to - from).normalized() * FIRST_STEP;
    let frame = |pos: Pos2, delta: Vec2| PointerFrame {
        pos: Some(pos),
        hovered: true,
        press_origin: Some(from),
        dragging: true,
        delta,
        ..PointerFrame::default()
    };
    let mut events = state.step(
        &mut view,
        &cx,
        &PointerFrame {
            drag_started: Some(button),
            ..frame(first, first - from)
        },
    );
    events.extend(state.step(&mut view, &cx, &frame(to, to - first)));
    events.extend(state.step(
        &mut view,
        &cx,
        &PointerFrame {
            dragging: false,
            drag_stopped: true,
            delta: Vec2::ZERO,
            ..frame(to, Vec2::ZERO)
        },
    ));
    (events, view.pan)
}

/// Whether the events include a box move starting.
fn moved(events: &[CanvasEvent]) -> bool {
    events
        .iter()
        .any(|e| matches!(e, CanvasEvent::MoveStarted { .. }))
}

/// Inside box `a` of `editable()`, clear of its port.
const ON_A: Pos2 = pos2(40., 40.);

#[test]
fn a_middle_drag_on_a_box_pans_by_default() {
    let style = CanvasStyle::default();
    let (events, pan) = drag(
        &editable(),
        &style,
        PointerButton::Middle,
        ON_A,
        ON_A + vec2(30., 20.),
    );
    assert!(!moved(&events), "{events:?}");
    assert_eq!(pan, vec2(30., 20.));
}

#[test]
fn with_edit_any_button_middle_and_secondary_drags_move_boxes() {
    let style = CanvasStyle {
        edit_any_button: true,
        ..CanvasStyle::default()
    };
    for button in [PointerButton::Middle, PointerButton::Secondary] {
        let (events, pan) = drag(&editable(), &style, button, ON_A, ON_A + vec2(30., 20.));
        assert!(moved(&events), "{button:?}: {events:?}");
        assert_eq!(pan, Vec2::ZERO);
    }
}

#[test]
fn with_edit_any_button_a_middle_drag_draws_a_wire() {
    let style = CanvasStyle {
        edit_any_button: true,
        ..CanvasStyle::default()
    };
    let (events, _) = drag(&editable(), &style, PointerButton::Middle, A_OUT, EMPTY);
    assert!(
        events.iter().any(|e| matches!(
            e,
            CanvasEvent::WireDropped {
                drop: WireDrop::Empty,
                ..
            }
        )),
        "{events:?}"
    );
}

#[test]
fn a_pan_port_pans_without_a_message() {
    let mut model = editable();
    model.boxes[1].ports[0].drag = PortDrag::Pan;
    let style = CanvasStyle::default();
    let (events, pan) = drag(
        &model,
        &style,
        PointerButton::Primary,
        B_IN,
        B_IN + vec2(0., 40.),
    );
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(pan, vec2(0., 40.));
}

/// The `WireDropped` event's drop, the one event a wire drag ends with.
fn wire_drop_of(events: &[CanvasEvent]) -> &WireDrop {
    events
        .iter()
        .find_map(|e| match e {
            CanvasEvent::WireDropped { drop, .. } => Some(drop),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no wire drop in {events:?}"))
}

/// `editable()` with a box `d` whose input refuses everything wired to it
/// and whose output is a second output, both away from the others.
fn with_d(drops_ignored: bool) -> CanvasModel {
    let mut m = editable();
    let mut d = node(
        "d",
        [500., 100., 100., 60.],
        vec![port("in", Side::Input, 30.), port("out", Side::Output, 30.)],
    );
    for p in &mut d.ports {
        p.drops_ignored = drops_ignored;
    }
    m.boxes.push(d);
    m
}

const D_IN: Pos2 = pos2(500., 130.);
const D_OUT: Pos2 = pos2(600., 130.);

/// Only outputs into inputs of other boxes, and never into `d`.
fn picky(from: &PortRef, to: &PortRef) -> bool {
    accepts(from, to) && to.node != BoxId::new("d")
}

/// A primary drag on `model` judged by `picky`.
fn picky_drag(model: &CanvasModel, from: Pos2, to: Pos2) -> Vec<CanvasEvent> {
    let mut state = CanvasState::default();
    let mut view = CanvasView::default();
    let style = CanvasStyle::default();
    let cx = StepInput {
        pinned: None,
        fan: &super::gesture::NO_FAN,
        model,
        style: &style,
        nav: &SimpleNav,
        accepts: &picky,
        tool: None,
        panel: Rect::from_min_size(Pos2::ZERO, vec2(800., 600.)),
    };
    let first = from + (to - from).normalized() * FIRST_STEP;
    let mut events = state.step(
        &mut view,
        &cx,
        &PointerFrame {
            pos: Some(first),
            hovered: true,
            press_origin: Some(from),
            drag_started: Some(PointerButton::Primary),
            dragging: true,
            delta: first - from,
            ..PointerFrame::default()
        },
    );
    events.extend(state.step(
        &mut view,
        &cx,
        &PointerFrame {
            pos: Some(to),
            hovered: true,
            drag_stopped: true,
            ..PointerFrame::default()
        },
    ));
    events
}

#[test]
fn a_misfit_input_refuses_a_wire_unless_it_ignores_drops() {
    let refused = picky_drag(&with_d(false), A_OUT, D_IN);
    assert!(
        matches!(wire_drop_of(&refused), WireDrop::Incompatible { .. }),
        "{refused:?}"
    );
    let ignored = picky_drag(&with_d(true), A_OUT, D_IN);
    assert_eq!(wire_drop_of(&ignored), &WireDrop::Empty);
}

#[test]
fn an_output_that_ignores_drops_counts_as_empty_space() {
    let refused = picky_drag(&with_d(false), A_OUT, D_OUT);
    assert!(
        matches!(wire_drop_of(&refused), WireDrop::Incompatible { .. }),
        "{refused:?}"
    );
    assert_eq!(
        wire_drop_of(&picky_drag(&with_d(true), A_OUT, D_OUT)),
        &WireDrop::Empty
    );
}

#[test]
fn a_lifted_wire_let_go_off_its_port_is_dropped_on_empty_space() {
    let mut model = editable();
    model.boxes[1].ports[0].drops_ignored = true;
    let events = picky_drag(&model, B_IN, B_IN + vec2(2., 30.));
    assert_eq!(wire_drop_of(&events), &WireDrop::Empty);
}

/// Pressed just inside box `a`'s top edge and moved up: from the press the
/// box is hit; from where the drag starts, empty space.
#[test]
fn drag_hit_started_tests_where_the_drag_starts() {
    let from = pos2(40., 2.);
    let to = pos2(40., -60.);
    let press = CanvasStyle::default();
    let (events, pan) = drag(&editable(), &press, PointerButton::Primary, from, to);
    assert!(moved(&events), "{events:?}");
    assert_eq!(pan, Vec2::ZERO);
    let started = CanvasStyle {
        drag_hit: DragHit::Started,
        ..CanvasStyle::default()
    };
    let (events, pan) = drag(&editable(), &started, PointerButton::Primary, from, to);
    assert!(!moved(&events), "{events:?}");
    assert_eq!(pan, to - from);
}

/// With `DragHit::Started` a moved box is grabbed where the drag starts,
/// so the frame the drag starts in doesn't move it.
#[test]
fn drag_hit_started_grabs_the_box_where_the_drag_starts() {
    let started = CanvasStyle {
        drag_hit: DragHit::Started,
        ..CanvasStyle::default()
    };
    let (events, _) = drag(
        &editable(),
        &started,
        PointerButton::Primary,
        ON_A,
        ON_A + vec2(30., 0.),
    );
    let moves: Vec<[f32; 2]> = events
        .iter()
        .filter_map(|e| match e {
            CanvasEvent::BoxMoved { to, .. } => Some(*to),
            _ => None,
        })
        .collect();
    assert_eq!(moves, [[30. - FIRST_STEP, 0.]]);
}

#[test]
fn off_area_focus_takes_keys_only_off_windows() {
    let style = CanvasStyle {
        keys: KeyFocus::HoveredOrFocusedOffAreas,
        ..CanvasStyle::default()
    };
    let mut model = editable();
    model.boxes.truncate(2);
    let key = |over_area: bool| {
        let mut state = CanvasState::default();
        let cx = StepInput {
            pinned: None,
            fan: &super::gesture::NO_FAN,
            model: &model,
            style: &style,
            nav: &SimpleNav,
            accepts: &accepts,
            tool: None,
            panel: Rect::from_min_size(Pos2::ZERO, vec2(800., 600.)),
        };
        state.step(
            &mut CanvasView::default(),
            &cx,
            &PointerFrame {
                focused: true,
                over_area,
                delete: true,
                ..PointerFrame::default()
            },
        )
    };
    assert_eq!(key(false), [CanvasEvent::DeleteKey { backspace: false }]);
    assert!(key(true).is_empty());
}

/// An output and an input of different boxes 4 points apart, and a point
/// 1 point from the input: nearest picks the input, outputs-first the
/// output.
#[test]
fn port_pick_outputs_first_prefers_an_output_in_reach() {
    use super::geometry::ScreenGeometry;
    let mut model = editable();
    model.boxes[0].rect = [204., 100., 100., 60.];
    model.boxes[0].ports[0].side = Side::Output;
    let input = B_IN;
    let p = input + vec2(1., 0.);
    let pick = |port_pick: PortPick| {
        let style = CanvasStyle {
            port_pick,
            ..CanvasStyle::default()
        };
        let t = CanvasView::default().transform(Rect::ZERO, PanAnchor::Screen);
        ScreenGeometry::new(&model, &style, &t).port_at(p)
    };
    assert_eq!(
        pick(PortPick::Nearest),
        Some(PortRef::new("b", "in", Side::Input))
    );
    assert_eq!(
        pick(PortPick::OutputsFirst),
        Some(PortRef::new("a", "out", Side::Output))
    );
}

/// A wire let go where an output that ignores drops sits beside an input
/// lands on the input (the board's outputs, D2 with D7).
#[test]
fn a_drop_passes_over_an_output_that_ignores_drops() {
    use super::geometry::ScreenGeometry;
    let mut model = editable();
    model.boxes[0].rect = [204., 100., 100., 60.];
    model.boxes[0].ports[0].drops_ignored = true;
    let style = CanvasStyle {
        port_pick: PortPick::OutputsFirst,
        ..CanvasStyle::default()
    };
    let t = CanvasView::default().transform(Rect::ZERO, PanAnchor::Screen);
    let geo = ScreenGeometry::new(&model, &style, &t);
    let p = B_IN + vec2(1., 0.);
    assert_eq!(geo.port_at(p), Some(PortRef::new("a", "out", Side::Output)));
    let from = PortRef::new("c", "out", Side::Output);
    assert_eq!(
        geo.drop_port_at(p, &from),
        Some(PortRef::new("b", "in", Side::Input))
    );
}

/// With `drops_other_side` (the board, NG-180), a wire lands only on a
/// port on the other side than the one it was drawn from, so a wire from
/// an output passes over an output that takes drops.
#[test]
fn a_drop_lands_only_on_the_other_side_when_asked() {
    use super::geometry::ScreenGeometry;
    let mut model = editable();
    model.boxes[0].rect = [204., 100., 100., 60.];
    let mut style = CanvasStyle {
        port_pick: PortPick::OutputsFirst,
        ..CanvasStyle::default()
    };
    let t = CanvasView::default().transform(Rect::ZERO, PanAnchor::Screen);
    let p = B_IN + vec2(1., 0.);
    let from = PortRef::new("c", "out", Side::Output);
    let a_out = Some(PortRef::new("a", "out", Side::Output));
    assert_eq!(
        ScreenGeometry::new(&model, &style, &t).drop_port_at(p, &from),
        a_out
    );
    style.drops_other_side = true;
    let geo = ScreenGeometry::new(&model, &style, &t);
    assert_eq!(
        geo.drop_port_at(p, &from),
        Some(PortRef::new("b", "in", Side::Input))
    );
    let from_input = PortRef::new("c", "in", Side::Input);
    assert_eq!(geo.drop_port_at(p, &from_input), a_out);
}
