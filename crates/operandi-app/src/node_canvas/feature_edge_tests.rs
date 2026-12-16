//! Edge cases of the canvas features Step 5B and node graph 1.5 / 2.2b
//! added: compact boxes in a vertical flow, the selection rectangle and
//! lasso, the cut line, and the ✕ that removes an unwired mapped channel
//! (node graph spec NG-75..79, NG-128b, NG-162, NG-184a). Test-only; the
//! happy paths are in dots_tests.rs, marking_tests.rs and canvas_tests.rs.
use super::canvas::{CanvasInput, show};
use super::dots::{Edge, Orientation, facing};
use super::events::CanvasEvent;
use super::geometry::ScreenGeometry;
use super::geometry_tests::{at, node, port, wire};
use super::gesture::{CanvasState, PointerFrame, StepInput};
use super::gesture_tests::{A_OUT, accepts, editable};
use super::marking::{CanvasTool, SelectOp};
use super::model::{BoxId, CanvasModel, Display, PortRef, Side};
use super::nav::SimpleNav;
use super::style::CanvasStyle;
use super::view::CanvasView;
use crate::tests::pointer;
use eframe::egui::{
    self, CentralPanel, Context, Event, Frame, Modifiers, PointerButton, Pos2, Rect, pos2, vec2,
};

// ------------------------------------------------------------ orientation

#[test]
fn ng77_stubs_sit_upstream_and_downstream_in_both_flows() {
    use Orientation::{Horizontal, Vertical};
    assert_eq!(Orientation::default(), Horizontal);
    assert_eq!(Edge::default_for(Side::Input, Horizontal), Edge::Left);
    assert_eq!(Edge::default_for(Side::Output, Horizontal), Edge::Right);
    assert_eq!(Edge::default_for(Side::Input, Vertical), Edge::Top);
    assert_eq!(Edge::default_for(Side::Output, Vertical), Edge::Bottom);
    for e in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        assert_eq!(e.opposite().opposite(), e);
        assert_eq!(e.out() + e.opposite().out(), vec2(0., 0.), "{e:?}");
    }
}

#[test]
fn ng79_in_a_vertical_flow_the_margin_keeps_the_flow_side_up_to_55_degrees() {
    let c = pos2(0., 0.);
    let v = Orientation::Vertical;
    // dx = 1.40 dy: still inside the margin, so downstream (Bottom).
    assert_eq!(facing(Side::Output, c, pos2(140., 100.), v), Edge::Bottom);
    // dx = 1.50 dy: past it, so the side.
    assert_eq!(facing(Side::Output, c, pos2(150., 100.), v), Edge::Right);
    assert_eq!(facing(Side::Input, pos2(150., 100.), c, v), Edge::Left);
    // A box straight below is reached through Bottom, and back through Top.
    assert_eq!(facing(Side::Output, c, pos2(10., 100.), v), Edge::Bottom);
    assert_eq!(facing(Side::Input, pos2(10., 100.), c, v), Edge::Top);
}

#[test]
fn ng79_a_box_on_top_of_its_neighbour_takes_the_flow_side() {
    let c = pos2(50., 50.);
    assert_eq!(
        facing(Side::Output, c, c, Orientation::Horizontal),
        Edge::Right
    );
    assert_eq!(
        facing(Side::Output, c, c, Orientation::Vertical),
        Edge::Bottom
    );
}

/// A compact source with a target below it and one far to its right, each
/// wired from `src.out`.
fn compact_column() -> CanvasModel {
    let mut m = CanvasModel {
        boxes: vec![
            node(
                "src",
                [0., 0., 100., 30.],
                vec![port("out", Side::Output, 0.)],
            ),
            node(
                "below",
                [0., 300., 100., 30.],
                vec![port("in", Side::Input, 0.)],
            ),
            node(
                "side",
                [600., 20., 100., 30.],
                vec![port("in", Side::Input, 0.)],
            ),
        ],
        wires: vec![
            wire("down", ("src", "out"), ("below", "in")),
            wire("across", ("src", "out"), ("side", "in")),
        ],
        ..CanvasModel::default()
    };
    for b in &mut m.boxes {
        b.display = Display::Compact;
    }
    m
}

fn edges_of(geo: &ScreenGeometry, node: &str, name: &str) -> Vec<Edge> {
    let mut e: Vec<Edge> = geo
        .dots()
        .iter()
        .filter(|d| !d.fan && d.port.node.0 == node && d.port.port == name)
        .map(|d| d.edge)
        .collect();
    e.sort();
    e.dedup();
    e
}

#[test]
fn ng77_a_vertical_compact_output_has_a_dot_toward_each_box_it_feeds() {
    let model = compact_column();
    let style = CanvasStyle {
        orientation: Orientation::Vertical,
        ..CanvasStyle::default()
    };
    let geo = ScreenGeometry::new(&model, &style, &at(1.));
    assert_eq!(edges_of(&geo, "src", "out"), [Edge::Right, Edge::Bottom]);
    assert_eq!(edges_of(&geo, "below", "in"), [Edge::Top]);
    assert_eq!(edges_of(&geo, "side", "in"), [Edge::Left]);
    // The same graph flowing left to right: the box below is now across
    // the flow, the one to the side along it.
    let style = CanvasStyle::default();
    let flat = ScreenGeometry::new(&model, &style, &at(1.));
    assert_eq!(edges_of(&flat, "src", "out"), [Edge::Right, Edge::Bottom]);
    assert_eq!(edges_of(&flat, "below", "in"), [Edge::Top]);
    assert_eq!(edges_of(&flat, "side", "in"), [Edge::Left]);
}

#[test]
fn ng77_a_compact_box_with_no_wires_shows_no_dots_until_it_is_hovered() {
    let mut model = compact_column();
    model.wires.clear();
    let style = CanvasStyle::default();
    let geo = ScreenGeometry::new(&model, &style, &at(1.));
    assert!(geo.dots().iter().all(|d| d.fan), "{:?}", geo.dots());
}

// ------------------------------------------------------------ selection and cut

/// One canvas with a tool and the rig level's switches on, stepped frame
/// by frame (the same shape as marking_tests.rs).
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

    fn drag(&mut self, button: PointerButton, path: &[Pos2]) -> Vec<CanvasEvent> {
        let mut events = self.step(PointerFrame {
            press_origin: Some(path[0]),
            drag_started: Some(button),
            dragging: true,
            delta: path[1] - path[0],
            ..over(path[1])
        });
        for w in path[1..].windows(2) {
            events.extend(self.step(PointerFrame {
                press_origin: Some(path[0]),
                dragging: true,
                delta: w[1] - w[0],
                ..over(w[1])
            }));
        }
        events.extend(self.step(PointerFrame {
            drag_stopped: true,
            ..over(*path.last().unwrap())
        }));
        events
    }
}

fn over(p: Pos2) -> PointerFrame {
    PointerFrame {
        pos: Some(p),
        hovered: true,
        ..PointerFrame::default()
    }
}

fn marked(events: &[CanvasEvent]) -> Option<(Vec<BoxId>, Vec<String>, SelectOp)> {
    events.iter().find_map(|e| match e {
        CanvasEvent::Marked { boxes, wires, op } => Some((boxes.clone(), wires.clone(), *op)),
        _ => None,
    })
}

fn ids(names: &[&str]) -> Vec<BoxId> {
    names.iter().map(|n| BoxId::new(*n)).collect()
}

#[test]
fn ng162_a_rectangle_dragged_up_and_left_selects_what_one_dragged_down_does() {
    // Both corners in empty space (a press on a box would move it):
    // around a (0,0)-(100,60) and b (300,100)-(400,160), not c.
    let down = Canvas::new(Some(CanvasTool::Box)).drag(
        PointerButton::Primary,
        &[pos2(-20., -20.), pos2(200., 80.), pos2(420., 180.)],
    );
    let up = Canvas::new(Some(CanvasTool::Box)).drag(
        PointerButton::Primary,
        &[pos2(420., 180.), pos2(200., 80.), pos2(-20., -20.)],
    );
    assert_eq!(marked(&down).unwrap().0, ids(&["a", "b"]));
    assert_eq!(marked(&down), marked(&up));
}

#[test]
fn ng162_a_rectangle_over_empty_space_reports_an_empty_selection() {
    let events = Canvas::new(Some(CanvasTool::Box)).drag(
        PointerButton::Primary,
        &[pos2(500., 420.), pos2(560., 470.), pos2(620., 520.)],
    );
    let (boxes, wires, op) = marked(&events).expect("a finished drag reports");
    assert!(boxes.is_empty() && wires.is_empty());
    assert_eq!(
        op,
        SelectOp::Replace,
        "Replace with nothing clears the selection"
    );
}

#[test]
fn ng162_a_lasso_that_is_only_a_line_holds_no_box() {
    // Through a's and b's centres, (50, 30) and (350, 130), out and back
    // along the same line, starting and turning in empty space.
    let path = [
        pos2(-100., -20.),
        pos2(200., 80.),
        pos2(500., 180.),
        pos2(200., 80.),
        pos2(-100., -19.),
    ];
    let events = Canvas::new(Some(CanvasTool::Lasso)).drag(PointerButton::Primary, &path);
    let (boxes, _, _) = marked(&events).expect("a finished lasso reports");
    assert!(boxes.is_empty(), "{boxes:?}");
}

#[test]
fn ng162_the_lasso_follows_the_view_after_a_pan() {
    let mut c = Canvas::new(Some(CanvasTool::Lasso));
    c.view.pan = vec2(100., 50.);
    // c's centre is (350, 330) on the page, (450, 380) on screen now.
    let path = [
        pos2(400., 340.),
        pos2(500., 340.),
        pos2(500., 420.),
        pos2(400., 420.),
        pos2(400., 342.),
    ];
    assert_eq!(
        marked(&c.drag(PointerButton::Primary, &path)).unwrap().0,
        ids(&["c"])
    );
}

#[test]
fn ng184a_a_cut_through_a_box_and_no_wire_cuts_nothing() {
    let mut c = Canvas::new(Some(CanvasTool::Cut));
    // Across box c only (no wire reaches c in this model).
    let events = c.drag(
        PointerButton::Primary,
        &[pos2(290., 330.), pos2(350., 330.), pos2(410., 330.)],
    );
    assert_eq!(events, [CanvasEvent::Cut { wires: vec![] }]);
}

/// The cut is the straight line from where the drag starts to where it
/// ends; the path between doesn't count (observed on main `6835d02eb`).
/// So a straight cut across w names it once, and a drag that wanders
/// across w but ends level with its start cuts nothing.
#[test]
fn ng184a_a_cut_is_the_straight_line_from_start_to_end() {
    let across = Canvas::new(Some(CanvasTool::Cut)).drag(
        PointerButton::Primary,
        &[pos2(200., -50.), pos2(200., 100.), pos2(200., 250.)],
    );
    assert_eq!(
        across,
        [CanvasEvent::Cut {
            wires: vec!["w".into()]
        }]
    );
    let wander = Canvas::new(Some(CanvasTool::Cut)).drag(
        PointerButton::Primary,
        &[
            pos2(180., -50.),
            pos2(180., 250.),
            pos2(220., 250.),
            pos2(220., -50.),
        ],
    );
    assert_eq!(wander, [CanvasEvent::Cut { wires: vec![] }]);
}

#[test]
fn ng184a_a_level_that_cannot_be_edited_does_not_cut() {
    let mut c = Canvas::new(Some(CanvasTool::Cut));
    for b in &mut c.model.boxes {
        b.movable = false;
    }
    c.model.interaction = super::model::Interaction::ReadOnly;
    let events = c.drag(
        PointerButton::Middle,
        &[pos2(200., -50.), pos2(200., 50.), pos2(200., 250.)],
    );
    assert!(
        !events.iter().any(|e| matches!(e, CanvasEvent::Cut { .. })),
        "{events:?}"
    );
}

// ------------------------------------------------------------ mapped channels (NG-128b)

const SIZE: egui::Vec2 = egui::vec2(800., 600.);

/// A canvas shown in egui, every port on `b` and `c` removable.
struct Level {
    model: CanvasModel,
    style: CanvasStyle,
    state: CanvasState,
    view: CanvasView,
    events: Vec<CanvasEvent>,
}

impl Level {
    fn new() -> Self {
        let mut model = editable();
        for b in model.boxes.iter_mut().filter(|b| b.id.0 != "a") {
            for p in &mut b.ports {
                p.removable = true;
            }
        }
        Self {
            model,
            style: CanvasStyle::default(),
            state: CanvasState::default(),
            view: CanvasView::default(),
            events: vec![],
        }
    }

    fn frame(&mut self, ctx: &Context, input: Vec<Event>) {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events: input,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                let input = CanvasInput {
                    model: &self.model,
                    style: &self.style,
                    nav: &SimpleNav,
                    accepts: &accepts,
                    tool: None,
                    outside_wire: None,
                };
                let out = show(ui, &mut self.state, &mut self.view, &input);
                self.events.extend(out.events);
            });
        });
    }

    fn removable_marks(&self) -> Vec<PortRef> {
        self.state
            .marks
            .removes
            .iter()
            .map(|(p, _)| p.clone())
            .collect()
    }
}

#[test]
fn ng128b_only_unwired_removable_ports_get_a_remove_mark() {
    let ctx = Context::default();
    let mut level = Level::new();
    level.frame(&ctx, vec![]);
    // b.in has w on it; c.in has no wire; a's ports aren't removable.
    assert_eq!(
        level.removable_marks(),
        [PortRef::new("c", "in", Side::Input)]
    );
}

#[test]
fn ng128b_clicking_the_mark_reports_remove_port_not_a_click() {
    let ctx = Context::default();
    let mut level = Level::new();
    level.frame(&ctx, vec![]);
    let (_, r) = level.state.marks.removes[0].clone();
    let at = r.center();
    level.frame(&ctx, vec![Event::PointerMoved(at)]);
    level.frame(&ctx, vec![pointer(at, true, Modifiers::NONE)]);
    level.frame(&ctx, vec![pointer(at, false, Modifiers::NONE)]);
    assert_eq!(
        level.events,
        [CanvasEvent::RemovePort(PortRef::new(
            "c",
            "in",
            Side::Input
        ))]
    );
}

#[test]
fn ng128b_no_remove_mark_while_a_wire_is_drawn() {
    let ctx = Context::default();
    let mut level = Level::new();
    level.frame(&ctx, vec![Event::PointerMoved(A_OUT)]);
    level.frame(&ctx, vec![pointer(A_OUT, true, Modifiers::NONE)]);
    level.frame(&ctx, vec![Event::PointerMoved(A_OUT + vec2(60., 40.))]);
    level.frame(&ctx, vec![Event::PointerMoved(A_OUT + vec2(120., 80.))]);
    assert!(
        level.removable_marks().is_empty(),
        "{:?}",
        level.removable_marks()
    );
    // Once the wire is let go the mark comes back.
    level.frame(
        &ctx,
        vec![pointer(A_OUT + vec2(120., 80.), false, Modifiers::NONE)],
    );
    level.frame(&ctx, vec![]);
    assert_eq!(
        level.removable_marks(),
        [PortRef::new("c", "in", Side::Input)]
    );
}
