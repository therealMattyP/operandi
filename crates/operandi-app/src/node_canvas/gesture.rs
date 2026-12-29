//! The canvas's pointer and key handling as a pure state machine: one
//! `PointerFrame` in, the view updated and `CanvasEvent`s out. `canvas.rs`
//! fills the frame from egui; tests fill it by hand.
use super::dots::{FAN_REACH, Fan, PLUS_REACH, WIRE_REACH};
use super::events::{CancelReason, CanvasEvent, MoveEnd, WireDrop};
use super::geometry::ScreenGeometry;
use super::marking::{self, CanvasTool, SelectOp};
use super::model::{BoxId, CanvasModel, Interaction, PortDrag, PortRef};
use super::nav::{CanvasNav, NavKind};
use super::style::{CanvasStyle, DragHit, FitMargin, FitStyle};
use super::view::CanvasView;
use eframe::egui::{Modifiers, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use std::collections::BTreeMap;

/// A box-zoom rectangle smaller than this many points either way is a
/// slip, not a zoom.
const BOX_ZOOM_MIN: f32 = 4.;

/// What the pointer and keys did over the canvas this frame.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PointerFrame {
    /// The pointer, when it is anywhere in the window.
    pub pos: Option<Pos2>,
    /// Where the button that started this frame's drag went down.
    pub press_origin: Option<Pos2>,
    /// A drag passed egui's threshold this frame, with this button.
    pub drag_started: Option<PointerButton>,
    /// The canvas holds a drag this frame.
    pub dragging: bool,
    /// How far the pointer moved this frame.
    pub delta: Vec2,
    /// The button of the canvas's drag was released this frame.
    pub drag_stopped: bool,
    pub clicked: bool,
    pub double_clicked: bool,
    pub secondary_clicked: bool,
    /// Modifiers held (when a drag starts, they pick its kind).
    pub mods: Modifiers,
    pub scroll_y: f32,
    /// This frame's scroll split by where it came from: a mouse wheel's
    /// (lines and pages, in points, up/down only) and a trackpad's
    /// two-finger swipe (points, which way the content moves).
    pub wheel_y: f32,
    pub swipe: Vec2,
    /// The pinch's zoom factor; 1 when there is none.
    pub pinch: f32,
    pub hovered: bool,
    /// The canvas has keyboard focus.
    pub focused: bool,
    /// The pointer is over a floating window or menu.
    pub over_area: bool,
    pub delete: bool,
    pub backspace: bool,
    pub escape: bool,
}

impl Default for PointerFrame {
    fn default() -> Self {
        Self {
            pos: None,
            press_origin: None,
            drag_started: None,
            dragging: false,
            delta: Vec2::ZERO,
            drag_stopped: false,
            clicked: false,
            double_clicked: false,
            secondary_clicked: false,
            mods: Modifiers::NONE,
            scroll_y: 0.,
            wheel_y: 0.,
            swipe: Vec2::ZERO,
            pinch: 1.,
            hovered: false,
            focused: false,
            over_area: false,
            delete: false,
            backspace: false,
            escape: false,
        }
    }
}

/// What one frame's step works with.
pub(crate) struct StepInput<'a> {
    pub model: &'a CanvasModel,
    pub style: &'a CanvasStyle,
    pub nav: &'a dyn CanvasNav,
    /// Whether a wire from the first port may end on the second (NE-08).
    pub accepts: &'a dyn Fn(&PortRef, &PortRef) -> bool,
    /// The panel's rectangle on screen.
    pub panel: Rect,
    /// What a primary drag on empty space does: `None` pans (the board
    /// and the graph today); a tool selects or cuts (NG-162, NG-184a).
    pub tool: Option<CanvasTool>,
    /// The boxes whose port fan is up, with the ports each shows (NG-78):
    /// their fan dots can be hit like any other.
    pub fan: &'a BTreeMap<BoxId, Vec<PortRef>>,
    /// The box held to a screen rectangle (`CanvasInput::pinned`): pressed
    /// and dropped on where it is drawn.
    pub pinned: Option<&'a (BoxId, Rect)>,
}

/// No port fan: for canvases without one, and tests.
pub(crate) static NO_FAN: BTreeMap<BoxId, Vec<PortRef>> = BTreeMap::new();

impl StepInput<'_> {
    /// This frame's screen geometry, with the pinned box and the fan.
    pub(crate) fn geometry(&self, t: &super::view::Transform) -> ScreenGeometry<'_> {
        ScreenGeometry::new(self.model, self.style, t)
            .with_pinned(self.pinned)
            .with_fan(self.fan.clone())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Gesture {
    #[default]
    Idle,
    /// A drag the level's navigation claimed. `start` is the view to put
    /// back on Escape; `at` the pointer now (for box zoom).
    Navigate {
        kind: NavKind,
        anchor: Pos2,
        at: Pos2,
        start: CanvasView,
    },
    /// The canvas's own pan: a drag nothing else wanted.
    Pan { start: CanvasView },
    /// `grab` is the pointer's page offset from the box's corner.
    MoveBox {
        id: BoxId,
        from: [f32; 2],
        grab: Vec2,
        now: [f32; 2],
        /// Boxes moving with it (style `group_moves`), at their start.
        others: Vec<(BoxId, [f32; 2])>,
    },
    /// A selection drag (NG-162): the rectangle's corners, or the lasso's
    /// points, on screen.
    Mark {
        lasso: bool,
        op: SelectOp,
        points: Vec<Pos2>,
    },
    /// The cut line (NG-184a), on screen.
    Cut { from: Pos2, at: Pos2 },
    /// A press on a port the level handles itself (`PortDrag::Hold`):
    /// nothing happens until it is let go.
    Hold,
    /// A wire's elbow being dragged (NG-184b): its page point now.
    MoveElbow {
        wire: String,
        index: usize,
        from: [f32; 2],
        now: [f32; 2],
    },
    /// A drag on a resizable box's corner (NG-184c): its size at the
    /// start, the pointer's page point then, and the size now.
    Resize {
        id: BoxId,
        from: [f32; 2],
        anchor: Pos2,
        now: [f32; 2],
        min: [f32; 2],
    },
    /// `at` is the loose end on screen.
    DrawWire {
        from: PortRef,
        lifted: Option<PortRef>,
        at: Pos2,
    },
}

/// What the canvas draws for a gesture in progress.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Preview {
    None,
    Move {
        id: BoxId,
        to: [f32; 2],
    },
    Wire {
        from: PortRef,
        at: Pos2,
    },
    BoxZoom(Rect),
    /// A selection rectangle (two corners) or lasso, on screen.
    Mark {
        lasso: bool,
        points: Vec<Pos2>,
    },
    Cut {
        from: Pos2,
        at: Pos2,
    },
    /// A box being resized: its `[width, height]` now, in page units.
    Resize {
        id: BoxId,
        size: [f32; 2],
    },
    /// A wire's elbow being dragged, at `at` in page units.
    Elbow {
        wire: String,
        index: usize,
        at: [f32; 2],
    },
}

/// A canvas's gesture between frames; one per canvas, kept by the level
/// next to its `CanvasView`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CanvasState {
    gesture: Gesture,
    /// The compact box whose port fan is up (NG-78).
    fan_box: Option<BoxId>,
    /// The box whose "+" buttons a dragged wire keeps up (NG-178d).
    wire_box: Option<BoxId>,
    /// Where the last frame drew its fan pills and ✕ marks (NG-128b).
    pub(crate) marks: super::paint_fan::FanMarks,
    /// The boxes the last drag moved, drawn on top (NG-76b, `lift.rs`).
    pub(super) lifted: std::collections::BTreeSet<BoxId>,
}

impl CanvasState {
    pub(crate) fn is_idle(&self) -> bool {
        self.gesture == Gesture::Idle
    }

    /// Which port fans are up this frame (NG-78), given where the
    /// pointer is (`None` off the canvas) on `geo`, drawn without a fan:
    /// while a wire is drawn, every compact box's that can take it; while
    /// idle, the compact box (or expanded box with "+" buttons) under the
    /// pointer's, kept while the pointer stays within `FAN_REACH` of it;
    /// during any other gesture, none.
    pub(crate) fn next_fan(&mut self, geo: &ScreenGeometry, pointer: Option<Pos2>) -> Fan {
        if !geo.style().port_fan {
            return Fan::None;
        }
        if let Gesture::DrawWire { from, at, .. } = &self.gesture {
            let (from, at) = (from.clone(), *at);
            return self.accepting(geo, from, Some(at));
        }
        self.wire_box = None;
        // A compact box fans all its ports; an expanded one only its "+"
        // buttons, which show while the pointer is over it (NG-115).
        let compact = |id: &BoxId| {
            let m = geo.model();
            m.index_of(id).is_some_and(|i| {
                let b = &m.boxes[i];
                match b.display {
                    super::model::Display::Compact => true,
                    super::model::Display::Expanded => b.ports.iter().any(|p| p.button),
                    _ => false,
                }
            })
        };
        let under = pointer.and_then(|p| geo.box_at(p)).filter(|id| compact(id));
        // The buttons keep their screen size and distance at any zoom, so
        // the reach never shrinks below what crosses over to them.
        let reach = (FAN_REACH * geo.transform().zoom).max(PLUS_REACH);
        let kept = self.fan_box.take().filter(|id| {
            // Near the box, or on one of its pills or ✕ marks.
            let near = |p: Pos2| {
                geo.rect(id).is_some_and(|r| r.expand(reach).contains(p)) || self.marks.holds(id, p)
            };
            compact(id) && pointer.is_some_and(near)
        });
        self.fan_box = if self.is_idle() { under.or(kept) } else { None };
        match &self.fan_box {
            Some(id) => Fan::Box(id.clone()),
            None => Fan::None,
        }
    }

    /// The fans while a wire is drawn from `from`, the pointer at `at`.
    pub(super) fn accepting(
        &mut self,
        geo: &ScreenGeometry,
        from: PortRef,
        at: Option<Pos2>,
    ) -> Fan {
        self.wire_box = at.and_then(|p| self.wire_near(geo, &from.node, p));
        Fan::Accepting {
            from,
            near: self.wire_box.clone(),
        }
    }

    /// The box whose "+" buttons stay up for a wire dragged to `p`
    /// (NG-178d): the smallest one `p` is inside, else the nearest within
    /// `WIRE_REACH`. The one chosen before stays while `p` is near it or on
    /// its buttons, unless `p` goes inside another box that doesn't hold it.
    fn wire_near(&mut self, geo: &ScreenGeometry, source: &BoxId, p: Pos2) -> Option<BoxId> {
        let boxes: Vec<(&BoxId, Rect)> = geo
            .model()
            .boxes
            .iter()
            .filter(|b| !b.hidden && b.id != *source && b.ports.iter().any(|q| q.button))
            .filter_map(|b| Some((&b.id, geo.rect(&b.id)?)))
            .collect();
        let inside = boxes
            .iter()
            .filter(|(_, r)| r.contains(p))
            .min_by(|a, b| a.1.area().total_cmp(&b.1.area()));
        let kept = self.wire_box.take().and_then(|id| {
            let (_, r) = boxes.iter().find(|(b, _)| **b == id)?;
            let on_button = self.marks.holds(&id, p);
            let taken_over = inside.is_some_and(|(b, i)| **b != id && !i.contains_rect(*r));
            let near = r.expand(WIRE_REACH).contains(p) && !taken_over;
            (on_button || near).then_some(id)
        });
        kept.or_else(|| {
            let nearest = || {
                boxes
                    .iter()
                    .filter(|(_, r)| r.expand(WIRE_REACH).contains(p))
                    .min_by(|a, b| a.1.distance_to_pos(p).total_cmp(&b.1.distance_to_pos(p)))
            };
            inside.or_else(nearest).map(|(id, _)| (*id).clone())
        })
    }

    pub(crate) fn preview(&self) -> Preview {
        match &self.gesture {
            Gesture::MoveBox { id, now, .. } => Preview::Move {
                id: id.clone(),
                to: *now,
            },
            Gesture::DrawWire { from, at, .. } => Preview::Wire {
                from: from.clone(),
                at: *at,
            },
            Gesture::Navigate {
                kind: NavKind::BoxZoom,
                anchor,
                at,
                ..
            } => Preview::BoxZoom(Rect::from_two_pos(*anchor, *at)),
            Gesture::Mark { lasso, points, .. } => Preview::Mark {
                lasso: *lasso,
                points: points.clone(),
            },
            Gesture::Cut { from, at } => Preview::Cut {
                from: *from,
                at: *at,
            },
            Gesture::Resize { id, now, .. } => Preview::Resize {
                id: id.clone(),
                size: *now,
            },
            Gesture::MoveElbow {
                wire, index, now, ..
            } => Preview::Elbow {
                wire: wire.clone(),
                index: *index,
                at: *now,
            },
            _ => Preview::None,
        }
    }

    /// The box being dragged, if one is.
    pub(super) fn dragged_box(&self) -> Option<BoxId> {
        match &self.gesture {
            Gesture::MoveBox { id, .. } => Some(id.clone()),
            _ => None,
        }
    }

    /// Where the boxes moving along with a dragged one are now (style
    /// `group_moves`), for the preview; empty otherwise.
    pub(crate) fn followers(&self) -> Vec<(BoxId, [f32; 2])> {
        match &self.gesture {
            Gesture::MoveBox {
                from, now, others, ..
            } => others
                .iter()
                .map(|(id, start)| (id.clone(), shifted(*start, *from, *now)))
                .collect(),
            _ => vec![],
        }
    }

    /// Ends the gesture in progress, if any, without finishing it. Calling
    /// it again does nothing. Escape also puts a navigation's view back.
    pub(crate) fn cancel(
        &mut self,
        view: &mut CanvasView,
        reason: CancelReason,
    ) -> Vec<CanvasEvent> {
        match std::mem::take(&mut self.gesture) {
            Gesture::Idle => vec![],
            Gesture::Navigate { start, .. } | Gesture::Pan { start } => {
                if reason == CancelReason::Escape {
                    *view = start;
                }
                vec![]
            }
            Gesture::MoveBox {
                id,
                from,
                now,
                others,
                ..
            } => move_ended(id, from, now, &others, MoveEnd::Cancelled(reason)),
            Gesture::DrawWire { from, lifted, .. } => vec![CanvasEvent::WireDropped {
                from,
                lifted,
                drop: WireDrop::Cancelled(reason),
            }],
            // A selection or cut drag let go of without finishing changes
            // nothing (a cut still reports, so the level's tool resets).
            Gesture::Mark { .. } => vec![],
            Gesture::Cut { .. } => vec![CanvasEvent::Cut { wires: vec![] }],
            Gesture::Hold | Gesture::Resize { .. } | Gesture::MoveElbow { .. } => vec![],
        }
    }

    /// One frame: the view changes in place; everything else is events.
    pub(crate) fn step(
        &mut self,
        view: &mut CanvasView,
        cx: &StepInput,
        f: &PointerFrame,
    ) -> Vec<CanvasEvent> {
        let mut events = self.check(view, cx, f);
        if f.escape && cx.style.escape_cancels {
            events.extend(self.cancel(view, CancelReason::Escape));
        }
        if !cx.style.wheel_zoom_after_drag {
            wheel_zoom(view, cx, f);
        }
        let origin = match cx.style.drag_hit {
            DragHit::Press => f.press_origin,
            DragHit::Started => f.pos,
        };
        if let (Some(button), Some(origin), true) = (f.drag_started, origin, self.is_idle()) {
            events.extend(self.start(view, cx, f, button, origin));
        }
        if f.dragging || f.drag_stopped {
            events.extend(self.update(view, cx, f));
        }
        if cx.style.wheel_zoom_after_drag {
            wheel_zoom(view, cx, f);
        }
        if f.drag_stopped {
            events.extend(self.finish(view, cx));
        }
        events.extend(clicks(view, cx, f));
        events
    }

    /// Cancels a gesture whose box or port left the model, or whose drag
    /// the canvas no longer holds.
    fn check(
        &mut self,
        view: &mut CanvasView,
        cx: &StepInput,
        f: &PointerFrame,
    ) -> Vec<CanvasEvent> {
        let gone = match &self.gesture {
            Gesture::MoveBox { id, .. } => cx
                .model
                .index_of(id)
                .is_none_or(|i| !cx.model.boxes[i].movable || cx.model.boxes[i].hidden),
            Gesture::DrawWire { from, .. } => !port_exists(cx.model, from),
            _ => false,
        };
        let held = f.drag_started.is_some() || f.dragging || f.drag_stopped;
        if gone {
            self.cancel(view, CancelReason::ModelChanged)
        } else if !self.is_idle() && !held {
            self.cancel(view, CancelReason::LostCapture)
        } else {
            vec![]
        }
    }

    /// Picks what a new drag does (rules in order): the level's
    /// navigation; middle or secondary pans (unless the style's
    /// `edit_any_button`); in Edit, a drag on a port follows the port's
    /// rule and one on a movable box moves it; anything else pans.
    fn start(
        &mut self,
        view: &CanvasView,
        cx: &StepInput,
        f: &PointerFrame,
        button: PointerButton,
        origin: Pos2,
    ) -> Vec<CanvasEvent> {
        let pan = Gesture::Pan { start: *view };
        if let Some(kind) = cx.nav.drag_kind(button, f.mods) {
            self.gesture = Gesture::Navigate {
                kind,
                anchor: origin,
                at: origin,
                start: *view,
            };
            return vec![];
        }
        let edit = cx.model.interaction == Interaction::Edit;
        let cuts = (button == PointerButton::Middle && cx.style.middle_cuts)
            || (button == PointerButton::Primary && cx.tool == Some(CanvasTool::Cut));
        if cuts && edit {
            self.gesture = Gesture::Cut {
                from: origin,
                at: origin,
            };
            return vec![];
        }
        let editing_button = button == PointerButton::Primary || cx.style.edit_any_button;
        if !editing_button || !edit {
            self.gesture = pan;
            return vec![];
        }
        let t = view.transform(cx.panel, cx.style.anchor);
        let geo = cx.geometry(&t);
        let hits = geo.hits(origin);
        // An elbow under the press moves (NG-184b).
        if let (Some(wire), Some(index)) = (&hits.wire, hits.elbow)
            && let Some(w) = cx.model.wires.iter().find(|w| &w.id == wire)
        {
            let from = w.elbows[index];
            self.gesture = Gesture::MoveElbow {
                wire: wire.clone(),
                index,
                from,
                now: from,
            };
            return vec![];
        }
        if let Some(port) = &hits.port {
            match port_drag(cx.model, port) {
                PortDrag::None => {}
                PortDrag::StartWire => {
                    self.gesture = Gesture::DrawWire {
                        from: port.clone(),
                        lifted: None,
                        at: origin,
                    };
                    return vec![];
                }
                PortDrag::LiftWire { from } => {
                    self.gesture = Gesture::DrawWire {
                        from,
                        lifted: Some(port.clone()),
                        at: origin,
                    };
                    return vec![];
                }
                PortDrag::Refuse(message) => {
                    self.gesture = Gesture::Hold;
                    return vec![CanvasEvent::Refused(message)];
                }
                PortDrag::Pan => {
                    self.gesture = pan;
                    return vec![];
                }
                PortDrag::Hold => {
                    self.gesture = Gesture::Hold;
                    return vec![];
                }
            }
        }
        if let Some(resize) = resize_start(cx, &t, origin, hits.node.as_ref()) {
            self.gesture = resize;
            return vec![];
        }
        let movable = hits
            .node
            .as_ref()
            .and_then(|id| cx.model.index_of(id))
            .map(|i| &cx.model.boxes[i])
            .filter(|b| b.movable);
        let Some(b) = movable else {
            if let Some(why) = cx.style.locked_drag
                && hits.node.is_some()
                && button == PointerButton::Primary
            {
                self.gesture = Gesture::Hold;
                return vec![CanvasEvent::Refused(why.to_owned())];
            }
            self.gesture = match (cx.tool, hits.node.is_some(), button) {
                (Some(tool), false, PointerButton::Primary) => Gesture::Mark {
                    lasso: tool == CanvasTool::Lasso,
                    op: SelectOp::from_mods(f.mods),
                    points: vec![origin, origin],
                },
                _ => pan,
            };
            return vec![];
        };
        let from = [b.rect[0], b.rect[1]];
        self.gesture = Gesture::MoveBox {
            id: b.id.clone(),
            from,
            grab: t.to_page(origin) - pos2(from[0], from[1]),
            now: from,
            others: movers(cx, &b.id, f.mods),
        };
        vec![CanvasEvent::MoveStarted {
            id: b.id.clone(),
            from,
        }]
    }

    /// Follows the pointer while the drag is held.
    fn update(
        &mut self,
        view: &mut CanvasView,
        cx: &StepInput,
        f: &PointerFrame,
    ) -> Vec<CanvasEvent> {
        let t = view.transform(cx.panel, cx.style.anchor);
        match &mut self.gesture {
            Gesture::Idle => {}
            Gesture::Pan { .. } => view.pan += f.delta,
            Gesture::Navigate {
                kind, anchor, at, ..
            } => match kind {
                NavKind::Pan => view.pan += f.delta,
                NavKind::PanVertical => view.pan.y += f.delta.y,
                NavKind::Zoom => {
                    let factor = cx.nav.drag_zoom_factor(f.delta);
                    view.zoom_about(cx.panel, cx.style.anchor, *anchor, factor, cx.style.zoom);
                }
                NavKind::BoxZoom => *at = f.pos.unwrap_or(*at),
                NavKind::Claim => {}
            },
            Gesture::MoveBox { id, grab, now, .. } => {
                let Some(p) = f.pos else {
                    return vec![];
                };
                let corner = t.to_page(p) - *grab;
                let to = [corner.x, corner.y];
                if to != *now {
                    *now = to;
                    return vec![CanvasEvent::BoxMoved { id: id.clone(), to }];
                }
            }
            Gesture::DrawWire { at, .. } => *at = f.pos.unwrap_or(*at),
            Gesture::Mark { lasso, points, .. } => {
                if let Some(p) = f.pos {
                    mark_to(points, *lasso, p);
                }
            }
            Gesture::Cut { at, .. } => *at = f.pos.unwrap_or(*at),
            Gesture::MoveElbow { now, .. } => {
                if let Some(p) = f.pos {
                    let at = t.to_page(p);
                    *now = [at.x, at.y];
                }
            }
            Gesture::Resize {
                from,
                anchor,
                now,
                min,
                ..
            } => {
                if let Some(p) = f.pos {
                    let d = t.to_page(p) - *anchor;
                    *now = [(from[0] + d.x).max(min[0]), (from[1] + d.y).max(min[1])];
                }
            }
            Gesture::Hold => {}
        }
        vec![]
    }

    /// The button was released: the gesture finishes.
    fn finish(&mut self, view: &mut CanvasView, cx: &StepInput) -> Vec<CanvasEvent> {
        match std::mem::take(&mut self.gesture) {
            Gesture::Navigate {
                kind: NavKind::BoxZoom,
                anchor,
                at,
                ..
            } => {
                box_zoom(view, cx, Rect::from_two_pos(anchor, at));
                vec![]
            }
            Gesture::MoveBox {
                id,
                from,
                now,
                others,
                ..
            } => move_ended(id, from, now, &others, MoveEnd::Finished),
            Gesture::Mark { lasso, op, points } => {
                let t = view.transform(cx.panel, cx.style.anchor);
                let geo = cx.geometry(&t);
                let boxes = marking::marked_boxes(&geo, lasso, &points);
                let wires = marking::wires_between(cx.model, &boxes);
                vec![CanvasEvent::Marked { boxes, wires, op }]
            }
            Gesture::Cut { from, at } => {
                let t = view.transform(cx.panel, cx.style.anchor);
                let geo = cx.geometry(&t);
                let wires = marking::crossed_wires(&geo, from, at);
                vec![CanvasEvent::Cut { wires }]
            }
            Gesture::DrawWire { from, lifted, at } => {
                let t = view.transform(cx.panel, cx.style.anchor);
                let target = cx.geometry(&t).drop_port_at(at, &from);
                let drop = wire_drop(cx, &from, lifted.as_ref(), target);
                vec![CanvasEvent::WireDropped { from, lifted, drop }]
            }
            Gesture::Resize { id, from, now, .. } if now != from => {
                vec![CanvasEvent::Resized { id, size: now }]
            }
            Gesture::MoveElbow {
                wire,
                index,
                from,
                now,
            } if now != from => vec![CanvasEvent::ElbowMoved {
                wire,
                index,
                to: now,
            }],
            _ => vec![],
        }
    }
}

/// A press on a resizable box's grip starts a resize (NG-184c).
fn resize_start(
    cx: &StepInput,
    t: &super::view::Transform,
    origin: Pos2,
    hit: Option<&BoxId>,
) -> Option<Gesture> {
    let b = &cx.model.boxes[cx.model.index_of(hit?)?];
    let min = b.resize_min?;
    let [x, y, w, h] = b.rect;
    let r = t.rect_to_screen(Rect::from_min_size(pos2(x, y), vec2(w, h)));
    super::paint_note::grip_rect(r)
        .contains(origin)
        .then(|| Gesture::Resize {
            id: b.id.clone(),
            from: [w, h],
            anchor: t.to_page(origin),
            now: [w, h],
            min,
        })
}

/// Wheel and pinch zoom about the pointer while it is over the canvas.
fn wheel_zoom(view: &mut CanvasView, cx: &StepInput, f: &PointerFrame) {
    let Some(p) = f.pos.filter(|_| f.hovered) else {
        return;
    };
    // NG-150: a trackpad swipe pans the page, as dragging it would; with
    // Cmd or Ctrl held it zooms, as egui makes it a pinch then.
    let scroll = if cx.style.swipe_pans {
        if !f.mods.command && !f.mods.ctrl {
            view.pan += f.swipe;
        }
        f.wheel_y
    } else {
        f.scroll_y
    };
    let factor = cx.nav.wheel_factor(scroll, f.pinch);
    if factor != 1. {
        view.zoom_about(cx.panel, cx.style.anchor, p, factor, cx.style.zoom);
    }
}

/// Clicks, the context menu and the Delete keys. A read-only canvas
/// reports clicks only.
fn clicks(view: &CanvasView, cx: &StepInput, f: &PointerFrame) -> Vec<CanvasEvent> {
    let t = view.transform(cx.panel, cx.style.anchor);
    let geo = cx.geometry(&t);
    let edit = cx.model.interaction == Interaction::Edit;
    let mut events = vec![];
    if let Some(p) = f.pos {
        // One click on a go-in mark opens its level (NG-153); a second one
        // in a row opens nothing more, and no double-click comes from it.
        let go_in = geo.go_in_at(p).filter(|_| f.clicked || f.double_clicked);
        match go_in {
            Some(id) if !f.double_clicked => events.push(CanvasEvent::OpenLevel(id)),
            Some(_) => {}
            None => {
                if f.clicked {
                    events.push(CanvasEvent::Clicked(geo.hits(p)));
                }
                if f.double_clicked {
                    events.push(CanvasEvent::DoubleClicked(geo.hits(p)));
                }
            }
        }
        if f.secondary_clicked && edit {
            events.push(CanvasEvent::ContextMenu {
                hits: geo.hits(p),
                page: t.to_page(p),
                screen: p,
            });
        }
    }
    if edit && cx.style.keys.applies(f.hovered, f.focused, f.over_area) {
        if f.delete {
            events.push(CanvasEvent::DeleteKey { backspace: false });
        }
        if f.backspace {
            events.push(CanvasEvent::DeleteKey { backspace: true });
        }
    }
    events
}

/// Fills the panel with the screen rectangle `r`, unless it is a slip.
fn box_zoom(view: &mut CanvasView, cx: &StepInput, r: Rect) {
    if r.width() < BOX_ZOOM_MIN || r.height() < BOX_ZOOM_MIN {
        return;
    }
    let t = view.transform(cx.panel, cx.style.anchor);
    let page = Rect::from_two_pos(t.to_page(r.min), t.to_page(r.max));
    let fit = FitStyle {
        margin: FitMargin::ShrinkPanel(0.),
        zoom: cx.style.zoom,
    };
    view.fit(cx.panel, cx.style.anchor, page, fit);
}

/// What letting go of a wire over `target` (never a port that ignores
/// drops, D2: `drop_port_at`) means.
fn wire_drop(
    cx: &StepInput,
    from: &PortRef,
    lifted: Option<&PortRef>,
    target: Option<PortRef>,
) -> WireDrop {
    match target {
        None => WireDrop::Empty,
        Some(to) if Some(&to) == lifted || &to == from => WireDrop::Unchanged,
        Some(to) if (cx.accepts)(from, &to) => WireDrop::Compatible { to },
        Some(to) => WireDrop::Incompatible { to },
    }
}

fn port_drag(model: &CanvasModel, r: &PortRef) -> PortDrag {
    model
        .index_of(&r.node)
        .and_then(|i| model.boxes[i].port(&r.port, r.side))
        .map(|p| p.drag.clone())
        .unwrap_or_default()
}

fn port_exists(model: &CanvasModel, r: &PortRef) -> bool {
    model
        .index_of(&r.node)
        .is_some_and(|i| !model.boxes[i].hidden && model.boxes[i].port(&r.port, r.side).is_some())
}

/// The lasso gains a point once the pointer has gone this many screen
/// points from the last one; a box drag keeps only its two corners.
const LASSO_STEP: f32 = 3.;

/// Follows the pointer with a selection drag's shape.
fn mark_to(points: &mut Vec<Pos2>, lasso: bool, p: Pos2) {
    if !lasso {
        points.truncate(1);
        points.push(p);
    } else if points.last().is_none_or(|q| q.distance(p) >= LASSO_STEP) {
        points.push(p);
    }
}

/// `start` moved by the dragged box's offset from `from` to `now`.
fn shifted(start: [f32; 2], from: [f32; 2], now: [f32; 2]) -> [f32; 2] {
    [start[0] + now[0] - from[0], start[1] + now[1] - from[1]]
}

/// The end of a box move: the boxes that moved along (if any), then the
/// dragged box's own `MoveEnded`.
fn move_ended(
    id: BoxId,
    from: [f32; 2],
    now: [f32; 2],
    others: &[(BoxId, [f32; 2])],
    end: MoveEnd,
) -> Vec<CanvasEvent> {
    let mut events = vec![];
    if !others.is_empty() {
        let boxes = others
            .iter()
            .map(|(o, start)| (o.clone(), *start, shifted(*start, from, now)))
            .collect();
        events.push(CanvasEvent::MovedWith { boxes, end });
    }
    events.push(CanvasEvent::MoveEnded {
        id,
        from,
        to: now,
        end,
    });
    events
}

/// The other movable boxes a drag on `id` takes along (NG-210, NG-210a):
/// Shift the boxes it feeds, Cmd+Shift those that feed it, otherwise the
/// rest of the selection when `id` is selected. None without the style's
/// `group_moves`.
fn movers(cx: &StepInput, id: &BoxId, mods: Modifiers) -> Vec<(BoxId, [f32; 2])> {
    if !cx.style.group_moves || cx.model.moves_alone.contains(id) {
        return vec![];
    }
    let ids: Vec<BoxId> = if mods.shift {
        marking::chain(cx.model, id, !mods.command)
    } else if cx
        .model
        .index_of(id)
        .is_some_and(|i| cx.model.boxes[i].selected)
    {
        cx.model
            .boxes
            .iter()
            .filter(|b| b.selected)
            .map(|b| b.id.clone())
            .collect()
    } else {
        vec![]
    };
    // A box that carries others brings them too (a group's frame, NG-127).
    let mut ids = ids;
    let mut i = 0;
    let mut todo: Vec<BoxId> = std::iter::once(id.clone()).chain(ids.clone()).collect();
    while i < todo.len() {
        for c in cx.model.carries.get(&todo[i]).into_iter().flatten() {
            if !todo.contains(c) {
                todo.push(c.clone());
                ids.push(c.clone());
            }
        }
        i += 1;
    }
    ids.sort();
    ids.dedup();
    ids.iter()
        .filter(|o| *o != id)
        .filter_map(|o| cx.model.index_of(o).map(|i| &cx.model.boxes[i]))
        .filter(|b| b.movable && !b.hidden)
        .map(|b| (b.id.clone(), [b.rect[0], b.rect[1]]))
        .collect()
}
