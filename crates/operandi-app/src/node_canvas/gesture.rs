//! The canvas's pointer and key handling as a pure state machine: one
//! `PointerFrame` in, the view updated and `CanvasEvent`s out. `canvas.rs`
//! fills the frame from egui; tests fill it by hand.
use super::events::{CancelReason, CanvasEvent, MoveEnd, WireDrop};
use super::geometry::ScreenGeometry;
use super::model::{BoxId, CanvasModel, Interaction, PortDrag, PortRef};
use super::nav::{CanvasNav, NavKind};
use super::style::{CanvasStyle, DragHit, FitMargin, FitStyle};
use super::view::CanvasView;
use eframe::egui::{Modifiers, PointerButton, Pos2, Rect, Vec2, pos2};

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
    Move { id: BoxId, to: [f32; 2] },
    Wire { from: PortRef, at: Pos2 },
    BoxZoom(Rect),
}

/// A canvas's gesture between frames; one per canvas, kept by the level
/// next to its `CanvasView`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CanvasState {
    gesture: Gesture,
}

impl CanvasState {
    pub(crate) fn is_idle(&self) -> bool {
        self.gesture == Gesture::Idle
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
            _ => Preview::None,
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
            Gesture::MoveBox { id, from, now, .. } => vec![CanvasEvent::MoveEnded {
                id,
                from,
                to: now,
                end: MoveEnd::Cancelled(reason),
            }],
            Gesture::DrawWire { from, lifted, .. } => vec![CanvasEvent::WireDropped {
                from,
                lifted,
                drop: WireDrop::Cancelled(reason),
            }],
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
        let editing_button = button == PointerButton::Primary || cx.style.edit_any_button;
        if !editing_button || cx.model.interaction == Interaction::ReadOnly {
            self.gesture = pan;
            return vec![];
        }
        let t = view.transform(cx.panel, cx.style.anchor);
        let geo = ScreenGeometry::new(cx.model, cx.style, &t);
        let hits = geo.hits(origin);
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
                    self.gesture = pan;
                    return vec![CanvasEvent::Refused(message)];
                }
                PortDrag::Pan => {
                    self.gesture = pan;
                    return vec![];
                }
            }
        }
        let movable = hits
            .node
            .as_ref()
            .and_then(|id| cx.model.index_of(id))
            .map(|i| &cx.model.boxes[i])
            .filter(|b| b.movable);
        let Some(b) = movable else {
            self.gesture = pan;
            return vec![];
        };
        let from = [b.rect[0], b.rect[1]];
        self.gesture = Gesture::MoveBox {
            id: b.id.clone(),
            from,
            grab: t.to_page(origin) - pos2(from[0], from[1]),
            now: from,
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
            Gesture::MoveBox { id, from, now, .. } => vec![CanvasEvent::MoveEnded {
                id,
                from,
                to: now,
                end: MoveEnd::Finished,
            }],
            Gesture::DrawWire { from, lifted, at } => {
                let t = view.transform(cx.panel, cx.style.anchor);
                let target = ScreenGeometry::new(cx.model, cx.style, &t).drop_port_at(at);
                let drop = wire_drop(cx, &from, lifted.as_ref(), target);
                vec![CanvasEvent::WireDropped { from, lifted, drop }]
            }
            _ => vec![],
        }
    }
}

/// Wheel and pinch zoom about the pointer while it is over the canvas.
fn wheel_zoom(view: &mut CanvasView, cx: &StepInput, f: &PointerFrame) {
    let Some(p) = f.pos.filter(|_| f.hovered) else {
        return;
    };
    let factor = cx.nav.wheel_factor(f.scroll_y, f.pinch);
    if factor != 1. {
        view.zoom_about(cx.panel, cx.style.anchor, p, factor, cx.style.zoom);
    }
}

/// Clicks, the context menu and the Delete keys. A read-only canvas
/// reports clicks only.
fn clicks(view: &CanvasView, cx: &StepInput, f: &PointerFrame) -> Vec<CanvasEvent> {
    let t = view.transform(cx.panel, cx.style.anchor);
    let geo = ScreenGeometry::new(cx.model, cx.style, &t);
    let edit = cx.model.interaction == Interaction::Edit;
    let mut events = vec![];
    if let Some(p) = f.pos {
        if f.clicked {
            events.push(CanvasEvent::Clicked(geo.hits(p)));
        }
        if f.double_clicked {
            events.push(CanvasEvent::DoubleClicked(geo.hits(p)));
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
