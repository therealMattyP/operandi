//! Selection drags, the cut line and chain drags on the shared canvas
//! (node graph spec NG-160..162, NG-184a, NG-210a; One Schematic step 5B).
use super::events::{CanvasEvent, MoveEnd};
use super::gesture::{CanvasState, PointerFrame, StepInput};
use super::gesture_tests::{accepts, editable};
use super::marking::{CanvasTool, SelectOp};
use super::model::{BoxId, CanvasModel};
use super::nav::SimpleNav;
use super::style::CanvasStyle;
use super::view::CanvasView;
use eframe::egui::{Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use std::collections::BTreeSet;

/// One canvas with a tool, the rig level's switches on.
struct Canvas {
    model: CanvasModel,
    style: CanvasStyle,
    tool: Option<CanvasTool>,
    state: CanvasState,
    view: CanvasView,
}

impl Canvas {
    fn new(tool: Option<CanvasTool>) -> Self {
        Self {
            model: editable(),
            style: CanvasStyle {
                group_moves: true,
                middle_cuts: true,
                ..CanvasStyle::default()
            },
            tool,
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
            nav: &SimpleNav,
            accepts: &accepts,
            panel: Rect::from_min_size(Pos2::ZERO, vec2(800., 600.)),
            tool: self.tool,
        };
        self.state.step(&mut self.view, &cx, &f)
    }

    /// A whole drag along `path` with `button` and `mods`.
    fn drag(&mut self, button: PointerButton, mods: Modifiers, path: &[Pos2]) -> Vec<CanvasEvent> {
        let mut events = self.step(PointerFrame {
            press_origin: Some(path[0]),
            drag_started: Some(button),
            dragging: true,
            delta: path[1] - path[0],
            mods,
            ..over(path[1])
        });
        for w in path[1..].windows(2) {
            events.extend(self.step(PointerFrame {
                press_origin: Some(path[0]),
                dragging: true,
                delta: w[1] - w[0],
                mods,
                ..over(w[1])
            }));
        }
        let end = *path.last().unwrap();
        events.extend(self.step(PointerFrame {
            drag_stopped: true,
            ..over(end)
        }));
        events
    }

    fn select(&mut self, ids: &[&str]) {
        for b in &mut self.model.boxes {
            b.selected = ids.contains(&b.id.0.as_str());
        }
    }
}

fn over(p: Pos2) -> PointerFrame {
    PointerFrame {
        pos: Some(p),
        hovered: true,
        ..PointerFrame::default()
    }
}

fn ids(names: &[&str]) -> Vec<BoxId> {
    names.iter().map(|n| BoxId::new(*n)).collect()
}

fn marked(events: &[CanvasEvent]) -> (Vec<BoxId>, Vec<String>, SelectOp) {
    match events
        .iter()
        .find(|e| matches!(e, CanvasEvent::Marked { .. }))
    {
        Some(CanvasEvent::Marked { boxes, wires, op }) => (boxes.clone(), wires.clone(), *op),
        _ => panic!("no Marked in {events:?}"),
    }
}

const LEFT: PointerButton = PointerButton::Primary;

#[test]
fn ng162_a_box_drag_on_empty_space_selects_the_boxes_it_touches_and_their_wires() {
    let mut c = Canvas::new(Some(CanvasTool::Box));
    // From above-left of a to the middle of b: touches a and b, not c.
    let events = c.drag(
        LEFT,
        Modifiers::NONE,
        &[pos2(-20., -20.), pos2(200., 80.), pos2(350., 130.)],
    );
    let (boxes, wires, op) = marked(&events);
    assert_eq!(boxes, ids(&["a", "b"]));
    assert_eq!(wires, ["w"]);
    assert_eq!(op, SelectOp::Replace);
    assert_eq!(
        c.view,
        CanvasView::default(),
        "a selection drag doesn't pan"
    );
    assert!(c.state.is_idle());
}

#[test]
fn ng162_a_lasso_selects_the_boxes_whose_centre_it_holds() {
    let mut c = Canvas::new(Some(CanvasTool::Lasso));
    // Round c's centre (350, 330), clipping a corner of b without its centre.
    let path = [
        pos2(280., 150.),
        pos2(450., 150.),
        pos2(450., 420.),
        pos2(280., 420.),
        pos2(280., 152.),
    ];
    let (boxes, wires, _) = marked(&c.drag(LEFT, Modifiers::NONE, &path));
    assert_eq!(boxes, ids(&["c"]));
    assert!(wires.is_empty(), "w has only one end inside");
}

#[test]
fn ng162_shift_adds_and_cmd_toggles() {
    let mut c = Canvas::new(Some(CanvasTool::Box));
    let path = [pos2(500., 400.), pos2(550., 450.), pos2(600., 500.)];
    let (_, _, op) = marked(&c.drag(LEFT, Modifiers::SHIFT, &path));
    assert_eq!(op, SelectOp::Add);
    let (_, _, op) = marked(&c.drag(LEFT, Modifiers::COMMAND, &path));
    assert_eq!(op, SelectOp::Toggle);

    let mut set = BTreeSet::from([1, 2]);
    SelectOp::Toggle.apply(&mut set, &[2, 3]);
    assert_eq!(set, BTreeSet::from([1, 3]));
    SelectOp::Add.apply(&mut set, &[4]);
    assert_eq!(set, BTreeSet::from([1, 3, 4]));
    SelectOp::Replace.apply(&mut set, &[5]);
    assert_eq!(set, BTreeSet::from([5]));
}

#[test]
fn without_a_tool_a_drag_on_empty_space_still_pans() {
    let mut c = Canvas::new(None);
    let events = c.drag(
        LEFT,
        Modifiers::NONE,
        &[pos2(600., 500.), pos2(620., 510.), pos2(640., 520.)],
    );
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(c.view.pan, vec2(40., 20.));
}

#[test]
fn ng184a_a_middle_drag_cuts_the_wires_it_crosses_and_never_pans() {
    let mut c = Canvas::new(Some(CanvasTool::Box));
    // A vertical line at x = 200 crosses w (from a's output at (100, 30)
    // to b's input at (300, 130)).
    let events = c.drag(
        PointerButton::Middle,
        Modifiers::NONE,
        &[pos2(200., -50.), pos2(200., 50.), pos2(200., 250.)],
    );
    assert_eq!(
        events,
        [CanvasEvent::Cut {
            wires: vec!["w".into()]
        }]
    );
    assert_eq!(c.view, CanvasView::default());
    // One that misses every wire still ends the cut, with nothing in it.
    let events = c.drag(
        PointerButton::Middle,
        Modifiers::NONE,
        &[pos2(600., 0.), pos2(600., 100.), pos2(600., 200.)],
    );
    assert_eq!(events, [CanvasEvent::Cut { wires: vec![] }]);
}

#[test]
fn ng184a_the_cut_tool_cuts_with_a_left_drag_even_over_a_box() {
    let mut c = Canvas::new(Some(CanvasTool::Cut));
    // Starts on box b, which would otherwise move, and runs left along
    // y = 110 across w.
    let events = c.drag(
        LEFT,
        Modifiers::NONE,
        &[pos2(320., 110.), pos2(250., 110.), pos2(150., 110.)],
    );
    assert_eq!(
        events,
        [CanvasEvent::Cut {
            wires: vec!["w".into()]
        }]
    );
}

#[test]
fn ng184a_a_middle_drag_pans_where_the_level_doesnt_cut_with_it() {
    let mut c = Canvas::new(Some(CanvasTool::Box));
    c.style.middle_cuts = false;
    let events = c.drag(
        PointerButton::Middle,
        Modifiers::NONE,
        &[pos2(200., -50.), pos2(200., 50.), pos2(200., 250.)],
    );
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(c.view.pan, vec2(0., 300.));
}

#[test]
fn ng210_dragging_a_selected_box_moves_the_whole_selection_as_one_move() {
    let mut c = Canvas::new(Some(CanvasTool::Box));
    c.select(&["a", "c"]);
    let events = c.drag(
        LEFT,
        Modifiers::NONE,
        &[pos2(50., 30.), pos2(60., 40.), pos2(70., 50.)],
    );
    let n = events.len();
    assert_eq!(
        events[n - 2..],
        [
            CanvasEvent::MovedWith {
                boxes: vec![(BoxId::new("c"), [300., 300.], [320., 320.])],
                end: MoveEnd::Finished,
            },
            CanvasEvent::MoveEnded {
                id: BoxId::new("a"),
                from: [0., 0.],
                to: [20., 20.],
                end: MoveEnd::Finished,
            },
        ]
    );
}

#[test]
fn ng210_a_box_that_isnt_selected_moves_alone() {
    let mut c = Canvas::new(Some(CanvasTool::Box));
    c.select(&["c"]);
    let events = c.drag(
        LEFT,
        Modifiers::NONE,
        &[pos2(50., 30.), pos2(60., 40.), pos2(70., 50.)],
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, CanvasEvent::MovedWith { .. }))
    );
}

#[test]
fn ng210a_shift_drags_take_the_boxes_downstream_and_cmd_shift_upstream() {
    let mut c = Canvas::new(Some(CanvasTool::Box));
    let path = [pos2(50., 30.), pos2(60., 30.), pos2(70., 30.)];
    let events = c.drag(LEFT, Modifiers::SHIFT, &path);
    assert!(events.contains(&CanvasEvent::MovedWith {
        boxes: vec![(BoxId::new("b"), [300., 100.], [320., 100.])],
        end: MoveEnd::Finished,
    }));
    // Upstream from b is a; downstream from b is nothing.
    let from_b = [pos2(350., 130.), pos2(360., 130.), pos2(370., 130.)];
    let up = Modifiers {
        shift: true,
        ..Modifiers::COMMAND
    };
    let events = c.drag(LEFT, up, &from_b);
    assert!(events.contains(&CanvasEvent::MovedWith {
        boxes: vec![(BoxId::new("a"), [0., 0.], [20., 0.])],
        end: MoveEnd::Finished,
    }));
    let events = c.drag(LEFT, Modifiers::SHIFT, &from_b);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, CanvasEvent::MovedWith { .. }))
    );
}

#[test]
fn the_boxes_moving_along_preview_where_they_are_going() {
    let mut c = Canvas::new(Some(CanvasTool::Box));
    c.select(&["a", "b"]);
    c.step(PointerFrame {
        press_origin: Some(pos2(50., 30.)),
        drag_started: Some(LEFT),
        dragging: true,
        delta: vec2(10., 0.),
        ..over(pos2(60., 30.))
    });
    assert_eq!(c.state.followers(), [(BoxId::new("b"), [310., 100.])]);
}
