//! Boxes on top (NG-76b), through real pointer drags on the canvas.
use super::canvas::{CanvasInput, show_with_box_extras};
use super::events::CanvasEvent;
use super::geometry_tests::{node, port, wire};
use super::gesture::CanvasState;
use super::lift::{lifted_last, wire_lifted};
use super::model::{BoxId, CanvasModel, Display, Interaction, Side};
use super::nav::SimpleNav;
use super::style::CanvasStyle;
use super::view::CanvasView;
use eframe::egui::{
    self, CentralPanel, Context, Event, Frame, Modifiers, PointerButton, Pos2, Rect, pos2, vec2,
};
use std::collections::BTreeSet;

/// Boxes `a`, `b` and `c`, in that order, with `a` wired to `b`; every
/// one can be moved.
fn three() -> CanvasModel {
    let mut m = CanvasModel {
        interaction: Interaction::Edit,
        ..Default::default()
    };
    for (id, x) in [("a", 0.), ("b", 200.), ("c", 400.)] {
        let ports = vec![port("in", Side::Input, 50.), port("out", Side::Output, 50.)];
        let mut b = node(id, [x, 0., 100., 60.], ports);
        b.movable = true;
        m.boxes.push(b);
    }
    m.wires.push(wire("ab", ("a", "out"), ("b", "in")));
    m
}

struct Rig {
    ctx: Context,
    model: CanvasModel,
    state: CanvasState,
    view: CanvasView,
}

impl Rig {
    fn new(model: CanvasModel) -> Self {
        Self {
            ctx: Context::default(),
            model,
            state: CanvasState::default(),
            view: CanvasView::default(),
        }
    }

    /// One frame, saving moves as a level does: the boxes in the order
    /// they were drawn, and the box under the pointer.
    fn frame(&mut self, events: Vec<Event>) -> (Vec<String>, Option<BoxId>) {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
            events,
            ..Default::default()
        };
        let (mut drawn, mut under, mut moved) = (vec![], None, vec![]);
        let style = CanvasStyle {
            group_moves: true,
            ..Default::default()
        };
        let _ = self.ctx.run(raw, |ctx| {
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                drawn.clear();
                let input = CanvasInput {
                    model: &self.model,
                    style: &style,
                    nav: &SimpleNav,
                    accepts: &|_, _| true,
                    tool: None,
                    outside_wire: None,
                    pinned: None,
                };
                let out = show_with_box_extras(
                    ui,
                    &mut self.state,
                    &mut self.view,
                    &input,
                    None,
                    &mut |_, f| drawn.push(f.canvas_box.id.0.clone()),
                );
                under = out.hover.node;
                moved.extend(out.events);
            });
        });
        for e in moved {
            if let CanvasEvent::MoveEnded { id, to, .. } = e {
                let i = self.model.index_of(&id).expect("the moved box");
                self.model.boxes[i].rect[0] = to[0];
                self.model.boxes[i].rect[1] = to[1];
            }
        }
        (drawn, under)
    }

    fn press(&mut self, at: Pos2, pressed: bool) -> (Vec<String>, Option<BoxId>) {
        self.frame(vec![Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }])
    }

    fn move_to(&mut self, at: Pos2) -> (Vec<String>, Option<BoxId>) {
        self.frame(vec![Event::PointerMoved(at)])
    }

    /// Drags from `from` to `to`; what is drawn while the button is down.
    fn drag(&mut self, from: Pos2, to: Pos2) -> Vec<String> {
        self.move_to(from);
        self.press(from, true);
        self.move_to(from + (to - from) / 2.);
        let (during, _) = self.move_to(to);
        self.press(to, false);
        during
    }
}

const ON_A: Pos2 = pos2(50., 10.);
const ON_B: Pos2 = pos2(250., 10.);

#[test]
fn ng76b_a_dragged_box_is_on_top_until_the_next_drag() {
    let mut rig = Rig::new(three());
    assert_eq!(rig.move_to(ON_A).0, ["a", "b", "c"]);
    assert_eq!(rig.drag(ON_A, ON_B), ["b", "c", "a"], "while it is dragged");
    let (drawn, under) = rig.move_to(ON_B);
    assert_eq!(drawn, ["b", "c", "a"], "after the drop");
    assert_eq!(under, Some(BoxId::new("a")), "it takes the pointer over b");
    // The box on top is the one the next drag picks up; then c's turn.
    assert_eq!(
        rig.drag(pos2(450., 10.), pos2(450., 200.)),
        ["a", "b", "c"],
        "only the last one dragged is up"
    );
}

#[test]
fn ng76b_a_frame_stays_behind_and_what_it_carries_comes_up() {
    let mut m = three();
    let mut f = node("f", [-20., 100., 200., 200.], vec![]);
    f.display = Display::Frame;
    f.header_h = 30.;
    f.movable = true;
    m.boxes.insert(0, f);
    m.carries.insert(BoxId::new("f"), vec![BoxId::new("a")]);
    let mut rig = Rig::new(m);
    let drawn = rig.drag(pos2(50., 110.), pos2(50., 200.));
    assert_eq!(drawn, ["f", "b", "c", "a"]);
}

#[test]
fn ng76b_wires_come_up_with_the_box_they_end_on() {
    let m = three();
    let up = |id: &str| BTreeSet::from([BoxId::new(id)]);
    assert!(wire_lifted(&m.wires[0], &up("a")), "its output end");
    assert!(wire_lifted(&m.wires[0], &up("b")), "its input end");
    assert!(!wire_lifted(&m.wires[0], &up("c")));
}

#[test]
fn a_model_already_in_order_is_not_copied() {
    let m = three();
    let set = |ids: &[&str]| ids.iter().map(|i| BoxId::new(*i)).collect::<BTreeSet<_>>();
    assert_eq!(lifted_last(&m, &set(&[])), None);
    assert_eq!(lifted_last(&m, &set(&["c"])), None, "already last");
    assert_eq!(lifted_last(&m, &set(&["gone"])), None);
    let order = lifted_last(&m, &set(&["a", "b"])).expect("reordered");
    let ids: Vec<_> = order.boxes.iter().map(|b| b.id.0.as_str()).collect();
    assert_eq!(ids, ["c", "a", "b"]);
}

/// Sylvain, 2026-12-28: a selected node is above every other one.
#[test]
fn ng76c_selected_boxes_are_on_top_while_selected() {
    let mut rig = Rig::new(three());
    rig.model.boxes[0].selected = true;
    // `a` covers `b`: it is drawn last and takes the pointer.
    rig.model.boxes[0].rect[0] = 200.;
    rig.move_to(ON_A);
    let (drawn, under) = rig.move_to(ON_B);
    assert_eq!(drawn, ["b", "c", "a"]);
    assert_eq!(under, Some(BoxId::new("a")));
    // Another box dragged is up during its drag only.
    let during = rig.drag(pos2(450., 10.), pos2(450., 200.));
    assert_eq!(during, ["b", "a", "c"]);
    assert_eq!(rig.move_to(pos2(700., 500.)).0, ["b", "c", "a"]);
    // Nothing selected: the last one dragged, as on the other levels.
    rig.model.boxes[0].selected = false;
    assert_eq!(rig.move_to(pos2(700., 501.)).0, ["a", "b", "c"]);
}

#[test]
fn ng76c_a_selected_frame_stays_behind() {
    let mut m = three();
    m.boxes[1].display = Display::Frame;
    m.boxes[1].selected = true;
    assert!(CanvasState::default().on_top(&m).is_empty());
}
