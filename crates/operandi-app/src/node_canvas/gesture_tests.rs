//! The shared node canvas's gestures, driven frame by frame without egui:
//! moves, wiring, navigation, clicks, keys and cancelling.
use super::events::{CancelReason, CanvasEvent, MoveEnd, WireDrop};
use super::geometry_tests::{node, pair, port};
use super::gesture::{CanvasState, PointerFrame, Preview, StepInput};
use super::model::{BoxId, CanvasModel, Interaction, PortDrag, PortRef, Side};
use super::nav::{CanvasNav, NavKind, SimpleNav};
use super::style::{CanvasStyle, KeyFocus};
use super::view::CanvasView;
use eframe::egui::{Modifiers, PointerButton, Pos2, Rect, Vec2, pos2, vec2};

/// The panel fills the window from its corner, so at the default view a
/// page point is the screen point.
fn panel() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))
}

/// Outputs and inputs of different boxes may be joined.
pub(super) fn accepts(from: &PortRef, to: &PortRef) -> bool {
    from.side != to.side && from.node != to.node
}

/// `pair()` made editable: both boxes move, `a.out` starts wires, the wire
/// into `b.in` can be picked up, and box `c`'s input is locked.
pub(super) fn editable() -> CanvasModel {
    let mut m = pair();
    for b in &mut m.boxes {
        b.movable = true;
    }
    m.boxes[0].ports[0].drag = PortDrag::StartWire;
    m.boxes[1].ports[0].drag = PortDrag::LiftWire {
        from: PortRef::new("a", "out", Side::Output),
    };
    let mut c = node(
        "c",
        [300., 300., 100., 60.],
        vec![port("in", Side::Input, 30.)],
    );
    c.ports[0].drag = PortDrag::Refuse("locked".into());
    c.movable = true;
    m.boxes.push(c);
    m
}

pub(super) const A_OUT: Pos2 = pos2(100., 30.);
pub(super) const B_IN: Pos2 = pos2(300., 130.);
const C_IN: Pos2 = pos2(300., 330.);
pub(super) const EMPTY: Pos2 = pos2(600., 500.);

/// One canvas: its model, style, navigation, gesture and view.
struct Rig {
    model: CanvasModel,
    style: CanvasStyle,
    nav: Box<dyn CanvasNav>,
    state: CanvasState,
    view: CanvasView,
}

impl Rig {
    fn new(model: CanvasModel) -> Self {
        Self {
            model,
            style: CanvasStyle::default(),
            nav: Box::new(SimpleNav),
            state: CanvasState::default(),
            view: CanvasView::default(),
        }
    }

    fn step(&mut self, f: PointerFrame) -> Vec<CanvasEvent> {
        let cx = StepInput {
            pinned: None,
            fan: &super::gesture::NO_FAN,
            model: &self.model,
            style: &self.style,
            nav: self.nav.as_ref(),
            accepts: &accepts,
            tool: None,
            panel: panel(),
        };
        self.state.step(&mut self.view, &cx, &f)
    }

    /// The frame a drag passes the threshold in, at `at` after pressing
    /// at `from`.
    fn start(
        &mut self,
        button: PointerButton,
        mods: Modifiers,
        from: Pos2,
        at: Pos2,
    ) -> Vec<CanvasEvent> {
        self.step(PointerFrame {
            press_origin: Some(from),
            drag_started: Some(button),
            dragging: true,
            delta: at - from,
            mods,
            ..over(at)
        })
    }

    fn drag_to(&mut self, from: Pos2, to: Pos2) -> Vec<CanvasEvent> {
        self.step(PointerFrame {
            press_origin: Some(from),
            dragging: true,
            delta: to - from,
            ..over(to)
        })
    }

    fn release(&mut self, at: Pos2) -> Vec<CanvasEvent> {
        self.step(PointerFrame {
            drag_stopped: true,
            ..over(at)
        })
    }

    /// A whole primary drag from `from` to `to` in two moves.
    fn drag(&mut self, from: Pos2, to: Pos2) -> Vec<CanvasEvent> {
        let mid = from + (to - from) / 2.;
        let mut events = self.start(PointerButton::Primary, Modifiers::NONE, from, mid);
        events.extend(self.drag_to(mid, to));
        events.extend(self.release(to));
        events
    }
}

/// The pointer resting over the canvas at `p`.
fn over(p: Pos2) -> PointerFrame {
    PointerFrame {
        pos: Some(p),
        hovered: true,
        ..PointerFrame::default()
    }
}

fn moves(events: &[CanvasEvent]) -> Vec<&CanvasEvent> {
    events
        .iter()
        .filter(|e| {
            matches!(
                e,
                CanvasEvent::MoveStarted { .. }
                    | CanvasEvent::BoxMoved { .. }
                    | CanvasEvent::MoveEnded { .. }
            )
        })
        .collect()
}

#[test]
fn a_press_without_a_drag_is_a_click_and_moves_nothing() {
    let mut rig = Rig::new(editable());
    let events = rig.step(PointerFrame {
        clicked: true,
        ..over(pos2(50., 40.))
    });
    let [CanvasEvent::Clicked(hits)] = events.as_slice() else {
        panic!("{events:?}");
    };
    assert_eq!(hits.node, Some(BoxId::new("a")));
    assert!(rig.state.is_idle());
    assert_eq!(rig.view, CanvasView::default());
}

#[test]
fn dragging_a_box_reports_one_start_each_change_and_one_end() {
    let mut rig = Rig::new(editable());
    let events = rig.drag(pos2(50., 40.), pos2(90., 70.));
    let a = || BoxId::new("a");
    assert_eq!(
        moves(&events),
        [
            &CanvasEvent::MoveStarted {
                id: a(),
                from: [0., 0.]
            },
            &CanvasEvent::BoxMoved {
                id: a(),
                to: [20., 15.]
            },
            &CanvasEvent::BoxMoved {
                id: a(),
                to: [40., 30.]
            },
            &CanvasEvent::MoveEnded {
                id: a(),
                from: [0., 0.],
                to: [40., 30.],
                end: MoveEnd::Finished,
            },
        ]
    );
    assert!(rig.state.is_idle());
    // The canvas leaves the model alone: the level applies the move.
    assert_eq!(rig.model, editable());
}

#[test]
fn a_box_move_previews_where_the_pointer_has_taken_it() {
    let mut rig = Rig::new(editable());
    rig.start(
        PointerButton::Primary,
        Modifiers::NONE,
        pos2(50., 40.),
        pos2(60., 40.),
    );
    assert_eq!(
        rig.state.preview(),
        Preview::Move {
            id: BoxId::new("a"),
            to: [10., 0.],
        }
    );
    // Holding still sends nothing new.
    assert!(moves(&rig.drag_to(pos2(60., 40.), pos2(60., 40.))).is_empty());
}

#[test]
fn a_box_that_is_not_movable_pans_instead() {
    let mut model = editable();
    model.boxes[0].movable = false;
    let mut rig = Rig::new(model);
    let events = rig.drag(pos2(50., 40.), pos2(90., 70.));
    assert!(moves(&events).is_empty());
    assert_eq!(rig.view.pan, vec2(40., 30.));
}

/// NG-298: on a read-only level a drag on a node says why, and the view
/// stays; empty canvas still pans.
#[test]
fn a_drag_on_a_locked_levels_node_is_refused_and_the_view_stays() {
    let mut model = editable();
    model.boxes[0].movable = false;
    let mut rig = Rig::new(model);
    rig.style.locked_drag = Some("read only");
    let events = rig.drag(pos2(50., 40.), pos2(90., 70.));
    assert_eq!(events, [CanvasEvent::Refused("read only".into())]);
    assert_eq!(rig.view.pan, vec2(0., 0.));
    rig.drag(EMPTY, EMPTY + vec2(10., 0.));
    assert_eq!(rig.view.pan, vec2(10., 0.));
}

#[test]
fn a_wire_dropped_on_each_kind_of_target_reports_its_outcome() {
    let a_out = || PortRef::new("a", "out", Side::Output);
    let cases = [
        (
            B_IN,
            WireDrop::Compatible {
                to: PortRef::new("b", "in", Side::Input),
            },
        ),
        // Back onto its own port.
        (A_OUT, WireDrop::Unchanged),
        (EMPTY, WireDrop::Empty),
    ];
    for (to, want) in cases {
        let mut rig = Rig::new(editable());
        let events = rig.drag(A_OUT, to);
        assert_eq!(
            events,
            [CanvasEvent::WireDropped {
                from: a_out(),
                lifted: None,
                drop: want,
            }],
            "{to:?}"
        );
    }
    // An output onto an output: `accepts` refuses it.
    let mut model = editable();
    model.boxes[1].ports.push(port("out", Side::Output, 40.));
    let mut rig = Rig::new(model);
    let events = rig.drag(A_OUT, pos2(400., 140.));
    assert_eq!(
        events,
        [CanvasEvent::WireDropped {
            from: a_out(),
            lifted: None,
            drop: WireDrop::Incompatible {
                to: PortRef::new("b", "out", Side::Output),
            },
        }]
    );
}

#[test]
fn a_lifted_wire_keeps_its_far_end_and_disconnects_on_empty_space() {
    let mut rig = Rig::new(editable());
    rig.start(
        PointerButton::Primary,
        Modifiers::NONE,
        B_IN,
        B_IN + vec2(20., 0.),
    );
    let from = PortRef::new("a", "out", Side::Output);
    // The loose end follows the pointer from the fixed end.
    assert_eq!(
        rig.state.preview(),
        Preview::Wire {
            from: from.clone(),
            at: B_IN + vec2(20., 0.),
        }
    );
    let lifted = Some(PortRef::new("b", "in", Side::Input));
    assert_eq!(
        rig.release(EMPTY),
        [CanvasEvent::WireDropped {
            from: from.clone(),
            lifted: lifted.clone(),
            drop: WireDrop::Empty,
        }]
    );
    let mut rig = Rig::new(editable());
    assert_eq!(
        rig.drag(B_IN, B_IN),
        [CanvasEvent::WireDropped {
            from,
            lifted,
            drop: WireDrop::Unchanged,
        }]
    );
}

#[test]
fn a_locked_port_refuses_and_the_drag_moves_nothing() {
    let mut rig = Rig::new(editable());
    let events = rig.drag(C_IN, C_IN + vec2(-40., 0.));
    assert_eq!(events, [CanvasEvent::Refused("locked".into())]);
    assert_eq!(rig.view.pan, vec2(0., 0.));
}

#[test]
fn a_drag_on_a_port_with_no_drag_rule_moves_its_box() {
    let mut model = editable();
    model.boxes[0].ports[0].drag = PortDrag::None;
    let mut rig = Rig::new(model);
    let events = rig.drag(A_OUT - vec2(2., 0.), A_OUT + vec2(18., 0.));
    assert!(matches!(
        moves(&events).last(),
        Some(CanvasEvent::MoveEnded { to: [20., 0.], .. })
    ));
}

#[test]
fn empty_space_middle_and_secondary_drags_pan() {
    for button in [
        PointerButton::Primary,
        PointerButton::Middle,
        PointerButton::Secondary,
    ] {
        let mut rig = Rig::new(editable());
        // Middle and secondary pan even from a box.
        let from = if button == PointerButton::Primary {
            EMPTY
        } else {
            pos2(50., 40.)
        };
        let mut events = rig.start(button, Modifiers::NONE, from, from + vec2(5., 5.));
        events.extend(rig.drag_to(from + vec2(5., 5.), from + vec2(25., -5.)));
        events.extend(rig.release(from + vec2(25., -5.)));
        assert!(events.is_empty(), "{events:?}");
        assert_eq!(rig.view.pan, vec2(25., -5.));
    }
}

/// A level's navigation: Alt claims every drag, by button.
struct AltNav;

impl CanvasNav for AltNav {
    fn drag_kind(&self, button: PointerButton, mods: Modifiers) -> Option<NavKind> {
        if !mods.alt {
            return None;
        }
        Some(match button {
            PointerButton::Primary => NavKind::BoxZoom,
            PointerButton::Secondary => NavKind::Zoom,
            PointerButton::Middle => NavKind::PanVertical,
            _ => NavKind::Pan,
        })
    }

    fn wheel_factor(&self, _scroll_y: f32, pinch: f32) -> f32 {
        pinch
    }

    fn drag_zoom_factor(&self, delta: Vec2) -> f32 {
        1. + delta.x / 100.
    }
}

fn nav_drag(button: PointerButton, from: Pos2, to: Pos2) -> (Rig, Vec<CanvasEvent>) {
    let mut rig = Rig::new(editable());
    rig.nav = Box::new(AltNav);
    let mut events = rig.start(button, Modifiers::ALT, from, from);
    events.extend(rig.drag_to(from, to));
    events.extend(rig.release(to));
    (rig, events)
}

#[test]
fn the_levels_navigation_claims_drags_before_boxes_and_ports() {
    // Over box `a`: no move, only a vertical pan.
    let (rig, events) = nav_drag(PointerButton::Middle, pos2(50., 40.), pos2(80., 10.));
    assert!(events.is_empty());
    assert_eq!(rig.view.pan, vec2(0., -30.));

    // Drag zoom about where the drag started.
    let at = pos2(200., 200.);
    let (rig, _) = nav_drag(PointerButton::Secondary, at, at + vec2(50., 0.));
    assert!((rig.view.zoom - 1.5).abs() < 1e-5);
    let t = rig.view.transform(panel(), rig.style.anchor);
    assert!(t.to_page(at).distance(at) < 1e-3);
}

#[test]
fn box_zoom_fills_the_panel_with_the_dragged_rectangle_and_ignores_a_slip() {
    let (rig, _) = nav_drag(PointerButton::Primary, pos2(100., 100.), pos2(300., 250.));
    // min(800 / 200, 600 / 150) = 4, held to the zoom limit.
    assert_eq!(rig.view.zoom, rig.style.zoom.max);
    let t = rig.view.transform(panel(), rig.style.anchor);
    assert!(t.to_screen(pos2(200., 175.)).distance(panel().center()) < 1e-3);

    let mut rig = Rig::new(editable());
    rig.nav = Box::new(AltNav);
    rig.start(PointerButton::Primary, Modifiers::ALT, EMPTY, EMPTY);
    rig.drag_to(EMPTY, EMPTY + vec2(30., 2.));
    assert_eq!(
        rig.state.preview(),
        Preview::BoxZoom(Rect::from_two_pos(EMPTY, EMPTY + vec2(30., 2.)))
    );
    rig.release(EMPTY + vec2(30., 2.));
    assert_eq!(rig.view, CanvasView::default());
}

#[test]
fn the_wheel_zooms_about_the_pointer_only_while_it_is_over_the_canvas() {
    let mut rig = Rig::new(editable());
    let at = pos2(400., 300.);
    rig.step(PointerFrame {
        scroll_y: 100.,
        ..over(at)
    });
    assert!((rig.view.zoom - (0.2_f32).exp()).abs() < 1e-5);
    let t = rig.view.transform(panel(), rig.style.anchor);
    assert!(t.to_page(at).distance(at) < 1e-3);

    let was = rig.view;
    rig.step(PointerFrame {
        scroll_y: 100.,
        hovered: false,
        ..over(at)
    });
    assert_eq!(rig.view, was);
}

#[test]
fn losing_the_drag_cancels_a_move_once() {
    let mut rig = Rig::new(editable());
    rig.start(
        PointerButton::Primary,
        Modifiers::NONE,
        pos2(50., 40.),
        pos2(70., 40.),
    );
    // A frame where the canvas no longer holds the drag.
    let events = rig.step(over(pos2(80., 40.)));
    assert_eq!(
        events,
        [CanvasEvent::MoveEnded {
            id: BoxId::new("a"),
            from: [0., 0.],
            to: [20., 0.],
            end: MoveEnd::Cancelled(CancelReason::LostCapture),
        }]
    );
    assert!(rig.state.is_idle());
    assert!(rig.step(over(pos2(80., 40.))).is_empty());
}

#[test]
fn a_wire_whose_port_leaves_the_model_is_cancelled() {
    let mut rig = Rig::new(editable());
    rig.start(
        PointerButton::Primary,
        Modifiers::NONE,
        A_OUT,
        A_OUT + vec2(10., 0.),
    );
    rig.model.boxes[0].ports.clear();
    let events = rig.drag_to(A_OUT + vec2(10., 0.), A_OUT + vec2(20., 0.));
    assert_eq!(
        events,
        [CanvasEvent::WireDropped {
            from: PortRef::new("a", "out", Side::Output),
            lifted: None,
            drop: WireDrop::Cancelled(CancelReason::ModelChanged),
        }]
    );
}

#[test]
fn a_moving_box_that_is_hidden_or_removed_is_cancelled() {
    let changes: [fn(&mut CanvasModel); 2] = [
        |m| m.boxes[0].hidden = true,
        |m| {
            m.boxes.remove(0);
        },
    ];
    for change in changes {
        let mut rig = Rig::new(editable());
        rig.start(
            PointerButton::Primary,
            Modifiers::NONE,
            pos2(50., 40.),
            pos2(55., 40.),
        );
        change(&mut rig.model);
        let events = rig.drag_to(pos2(55., 40.), pos2(60., 40.));
        assert!(matches!(
            events.as_slice(),
            [CanvasEvent::MoveEnded {
                end: MoveEnd::Cancelled(CancelReason::ModelChanged),
                ..
            }]
        ));
    }
}

#[test]
fn cancel_is_idempotent_and_ends_every_kind_of_gesture() {
    let mut rig = Rig::new(editable());
    rig.start(
        PointerButton::Primary,
        Modifiers::NONE,
        A_OUT,
        A_OUT + vec2(10., 0.),
    );
    let first = rig.state.cancel(&mut rig.view, CancelReason::Caller);
    assert!(matches!(
        first.as_slice(),
        [CanvasEvent::WireDropped {
            drop: WireDrop::Cancelled(CancelReason::Caller),
            ..
        }]
    ));
    assert!(
        rig.state
            .cancel(&mut rig.view, CancelReason::Caller)
            .is_empty()
    );
    // The rest of the drag does nothing.
    assert!(rig.drag_to(A_OUT, A_OUT + vec2(30., 0.)).is_empty());
    assert!(rig.release(A_OUT + vec2(30., 0.)).is_empty());
}

#[test]
fn escape_cancels_only_when_the_style_allows_and_puts_a_pan_back() {
    let mut rig = Rig::new(editable());
    rig.start(
        PointerButton::Primary,
        Modifiers::NONE,
        EMPTY,
        EMPTY + vec2(30., 0.),
    );
    let escape = PointerFrame {
        escape: true,
        dragging: true,
        ..over(EMPTY + vec2(30., 0.))
    };
    rig.step(escape.clone());
    assert!(!rig.state.is_idle());
    assert_eq!(rig.view.pan, vec2(30., 0.));

    rig.style.escape_cancels = true;
    assert!(rig.step(escape).is_empty());
    assert!(rig.state.is_idle());
    assert_eq!(rig.view, CanvasView::default());
}

#[test]
fn a_read_only_canvas_navigates_and_clicks_but_edits_nothing() {
    let mut model = editable();
    model.interaction = Interaction::ReadOnly;
    let mut rig = Rig::new(model);
    let mut events = rig.drag(pos2(50., 40.), pos2(90., 70.));
    events.extend(rig.drag(A_OUT, B_IN));
    events.extend(rig.drag(C_IN, EMPTY));
    events.extend(rig.step(PointerFrame {
        secondary_clicked: true,
        delete: true,
        backspace: true,
        ..over(pos2(50., 40.))
    }));
    assert!(events.is_empty(), "{events:?}");
    assert_ne!(rig.view.pan, Vec2::ZERO);

    let events = rig.step(PointerFrame {
        clicked: true,
        double_clicked: true,
        ..over(pos2(50., 40.))
    });
    assert!(matches!(
        events.as_slice(),
        [CanvasEvent::Clicked(_), CanvasEvent::DoubleClicked(_)]
    ));
}

#[test]
fn ng153_one_click_on_the_go_in_mark_opens_the_level() {
    // Only a box that opens a level has the mark. A double-click never
    // opens one (NG-76a): on the mark its first click already did, and
    // anywhere else it stays a double-click.
    let mut model = pair();
    model.boxes[0].opens = true;
    model.boxes[0].header_h = 20.;
    model.boxes[1].header_h = 20.;
    let mark = |r: [f32; 4]| {
        let rect = Rect::from_min_size(pos2(r[0], r[1]), vec2(r[2], r[3]));
        super::geometry::go_in_mark(rect, 20.).center()
    };
    let (a, b) = (mark(model.boxes[0].rect), mark(model.boxes[1].rect));
    let mut rig = Rig::new(model);
    let double = |p| PointerFrame {
        double_clicked: true,
        ..over(p)
    };
    let click = |p| PointerFrame {
        clicked: true,
        ..over(p)
    };
    let events = rig.step(click(a));
    assert!(
        matches!(events.as_slice(), [CanvasEvent::OpenLevel(id)] if *id == BoxId::new("a")),
        "{events:?}"
    );
    assert!(rig.step(double(a)).is_empty(), "it opens once");
    let events = rig.step(click(b));
    assert!(
        matches!(events.as_slice(), [CanvasEvent::Clicked(_)]),
        "b opens nothing: {events:?}"
    );
    let events = rig.step(double(pos2(20., 45.)));
    assert!(
        matches!(events.as_slice(), [CanvasEvent::DoubleClicked(_)]),
        "{events:?}"
    );
    let events = rig.step(double(b));
    assert!(
        matches!(events.as_slice(), [CanvasEvent::DoubleClicked(_)]),
        "{events:?}"
    );
}

#[test]
fn a_secondary_click_asks_for_the_menu_with_page_and_screen_points() {
    let mut rig = Rig::new(editable());
    rig.view.pan = vec2(10., 0.);
    let events = rig.step(PointerFrame {
        secondary_clicked: true,
        ..over(pos2(60., 40.))
    });
    let [CanvasEvent::ContextMenu { hits, page, screen }] = events.as_slice() else {
        panic!("{events:?}");
    };
    assert_eq!(hits.node, Some(BoxId::new("a")));
    assert_eq!((*page, *screen), (pos2(50., 40.), pos2(60., 40.)));
}

#[test]
fn delete_keys_follow_the_styles_focus_rule() {
    let cases = [
        (KeyFocus::Hovered, true, false, true),
        (KeyFocus::Hovered, false, true, false),
        (KeyFocus::HoveredOrFocused, false, true, true),
        (KeyFocus::HoveredOrFocused, false, false, false),
    ];
    for (keys, hovered, focused, reaches) in cases {
        let mut rig = Rig::new(editable());
        rig.style.keys = keys;
        let events = rig.step(PointerFrame {
            delete: true,
            backspace: true,
            hovered,
            focused,
            ..over(EMPTY)
        });
        let want = if reaches {
            vec![
                CanvasEvent::DeleteKey { backspace: false },
                CanvasEvent::DeleteKey { backspace: true },
            ]
        } else {
            vec![]
        };
        assert_eq!(events, want, "{keys:?} {hovered} {focused}");
    }
}
