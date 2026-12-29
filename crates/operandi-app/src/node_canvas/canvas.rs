//! The egui side: `show` takes the rest of the panel, turns this frame's
//! input into a `PointerFrame`, steps the gesture and draws.
use super::dots::fan_ports;
use super::events::{CanvasEvent, MoveEnd};
use super::geometry::{Hits, ScreenGeometry};
use super::gesture::{CanvasState, PointerFrame, Preview, StepInput};
use super::marking::CanvasTool;
use super::model::{BoxId, CanvasBox, CanvasModel, PortRef};
use super::nav::CanvasNav;
use super::paint::{Overlay, paint};
use super::style::{CanvasStyle, KeyFocus};
use super::view::{CanvasView, Transform};
use eframe::egui::{
    self, Event, Key, MouseWheelUnit, Painter, PointerButton, Pos2, Rect, Response, Sense, Ui, Vec2,
};

/// What a level hands the canvas each frame.
pub(crate) struct CanvasInput<'a> {
    pub model: &'a CanvasModel,
    pub style: &'a CanvasStyle,
    pub nav: &'a dyn CanvasNav,
    /// Whether a wire from the first port may end on the second (NE-08).
    pub accepts: &'a dyn Fn(&PortRef, &PortRef) -> bool,
    /// What a primary drag on empty space does: `None` pans; a tool
    /// selects or cuts (NG-162, NG-184a).
    pub tool: Option<CanvasTool>,
    /// A wire the level is drawing from outside the canvas (a channel
    /// dragged out of the "+" menu), from this port: every box fans out
    /// the ports that can take it, and `hover` follows the pointer over
    /// the canvas although the drag isn't the canvas's own.
    pub outside_wire: Option<PortRef>,
    /// A box held to this screen rectangle whatever the view: the port
    /// bars inside a group (NG-126). Placed from this frame's final view,
    /// so they never trail the nodes while the page scrolls or zooms.
    pub pinned: Option<(BoxId, Rect)>,
}

/// What the canvas reports back.
pub(crate) struct CanvasOutput {
    /// Where a wire from outside the canvas (`CanvasInput::outside_wire`)
    /// leaves its port: the dot, and which way it points.
    pub outside_start: Option<(Pos2, eframe::egui::Vec2)>,
    pub response: Response,
    pub events: Vec<CanvasEvent>,
    /// Everything under the pointer, for the level's hover highlight and
    /// tooltips; empty when the pointer is elsewhere.
    pub hover: Hits,
    /// This frame's page-to-screen transform, after the view changed.
    pub transform: Transform,
}

/// Shows the canvas in the rest of `ui`.
pub(crate) fn show(
    ui: &mut Ui,
    state: &mut CanvasState,
    view: &mut CanvasView,
    input: &CanvasInput,
) -> CanvasOutput {
    show_fitting(ui, state, view, input, None)
}

/// `show`, first framing the page bounds `fit` (with the style's `fit`)
/// in the panel, before this frame's input. A level that fits on first
/// show (the Node View) passes its bounds while its view isn't fitted:
/// only the canvas knows the panel's rectangle before it draws.
pub(crate) fn show_fitting(
    ui: &mut Ui,
    state: &mut CanvasState,
    view: &mut CanvasView,
    input: &CanvasInput,
    fit: Option<Rect>,
) -> CanvasOutput {
    show_with_box_extras(ui, state, view, input, fit, &mut |_, _| {})
}

/// Where a shown box landed this frame, for a level's `extras`.
pub(crate) struct BoxFrame<'a> {
    pub canvas_box: &'a CanvasBox,
    /// The box on screen.
    pub rect: Rect,
    /// The canvas's own rectangle; draw inside it.
    pub panel: Rect,
    pub painter: &'a Painter,
    pub transform: &'a Transform,
}

/// `show_fitting`, calling `extras` right after each shown box is drawn.
/// What it draws or adds as widgets then sits under the boxes above, as
/// the box's own text does (the board's value cells and padlocks).
pub(crate) fn show_with_box_extras(
    ui: &mut Ui,
    state: &mut CanvasState,
    view: &mut CanvasView,
    input: &CanvasInput,
    fit: Option<Rect>,
    extras: &mut dyn FnMut(&mut Ui, BoxFrame),
) -> CanvasOutput {
    // The boxes last dragged, or selected, are on top (NG-76b, NG-76c), for
    // drawing and hits.
    let up = state.on_top(input.model);
    let Some(model) = super::lift::lifted_last(input.model, &up) else {
        return show_in_order(ui, state, view, input, fit, extras);
    };
    let input = CanvasInput {
        model: &model,
        outside_wire: input.outside_wire.clone(),
        pinned: input.pinned.clone(),
        ..*input
    };
    show_in_order(ui, state, view, &input, fit, extras)
}

/// `show_with_box_extras`, with the model's boxes already in drawing order.
fn show_in_order(
    ui: &mut Ui,
    state: &mut CanvasState,
    view: &mut CanvasView,
    input: &CanvasInput,
    fit: Option<Rect>,
    extras: &mut dyn FnMut(&mut Ui, BoxFrame),
) -> CanvasOutput {
    let (panel, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    if let Some(bounds) = fit {
        view.fit(panel, input.style.anchor, bounds, input.style.fit);
    }
    let takes_focus = input.style.keys == KeyFocus::HoveredOrFocused;
    if takes_focus && (response.clicked() || response.drag_started()) {
        // Keys follow the canvas the user last touched (the Schematic).
        response.request_focus();
    }
    let frame = pointer_frame(ui, &response);
    // A press that began on the canvas and is still down keeps the fan it
    // was made on, even when the pointer leaves for a menu the press
    // opened (the "+" channel menu), until its drag starts.
    let held = ui.input(|i| i.pointer.primary_down())
        && frame.press_origin.is_some_and(|p| panel.contains(p));
    let fan_pointer = if held {
        frame.press_origin
    } else {
        // Over a value cell too, which takes the canvas's hover: the node
        // keeps its "+" buttons as the pointer crosses its values.
        frame.pos.filter(|_| response.contains_pointer())
    };
    // Drawn with a whole-point offset, so a scroll moves every shape in
    // whole pixels together (`Transform::snapped`).
    let initial_transform = view.transform(panel, input.style.anchor).snapped();
    let base = ScreenGeometry::new(input.model, input.style, &initial_transform)
        .with_pinned(input.pinned.as_ref());
    let fan = fan_now(state, &base, (fan_pointer, frame.pos), input);
    let cx = StepInput {
        model: input.model,
        style: input.style,
        nav: input.nav,
        accepts: input.accepts,
        tool: input.tool,
        panel,
        fan: &fan,
        pinned: input.pinned.as_ref(),
    };
    let mut events = state.step(view, &cx, &frame);
    // A click on a ✕ drawn last frame removes its port (NG-128b).
    if let Some(p) = frame.pos {
        for e in &mut events {
            if let CanvasEvent::Clicked(_) = e
                && let Some(port) = state.marks.remove_at(p)
            {
                *e = CanvasEvent::RemovePort(port.clone());
            }
        }
    }
    let transform = view.transform(panel, input.style.anchor).snapped();
    // A gesture that started this frame takes the fan down (a move) or
    // swaps it for the boxes that can take its wire.
    let base = if transform == initial_transform {
        base
    } else {
        ScreenGeometry::new(input.model, input.style, &transform).with_pinned(input.pinned.as_ref())
    };
    let fan = fan_now(state, &base, (fan_pointer, frame.pos), input);
    // NG-127b: a Cmd (Ctrl) drag moves a node in or out of a group, so
    // the frames stay put for it to cross their edge (and on the drop).
    let held = input.style.group_moves && ui.input(|i| i.modifiers.command && !i.modifiers.shift);
    state.lift_dragged(input.model);
    let mut geo = base
        .with_fan(fan)
        .with_frames_held(held)
        .with_lifted(state.on_top(input.model));
    let preview = state.preview();
    if let (Preview::Move { id, to }, true) = (&preview, input.style.preview_move) {
        let followers = state.followers();
        let moves = std::iter::once((id, *to)).chain(followers.iter().map(|(id, to)| (id, *to)));
        geo = geo.with_moves(moves);
    }
    if let Preview::Resize { id, size } = &preview {
        geo = geo.with_size(id, *size);
    }
    if let Preview::Elbow { wire, index, at } = &preview {
        geo = geo.with_elbow(wire, *index, *at);
    }
    if input.style.preview_move {
        geo = with_dropped(geo, &events);
    }
    // The size just let go stays drawn until the level saves it.
    for e in &events {
        if let CanvasEvent::Resized { id, size } = e {
            geo = geo.with_size(id, *size);
        }
        if let CanvasEvent::ElbowMoved { wire, index, to } = e {
            geo = geo.with_elbow(wire, *index, *to);
        }
    }
    let over = |p: &Pos2| frame.hovered || (input.outside_wire.is_some() && panel.contains(*p));
    let hover = frame
        .pos
        .filter(over)
        .map(|p| geo.hits(p))
        .unwrap_or_default();
    // A note's resize grip shows the resize pointer (NG-184c).
    let on_grip = |p: Pos2| {
        geo.boxes().any(|(b, r)| {
            !b.hidden && b.resize_min.is_some() && super::paint_note::grip_rect(r).contains(p)
        })
    };
    if matches!(preview, Preview::Resize { .. }) || frame.pos.filter(over).is_some_and(on_grip) {
        ui.ctx()
            .set_cursor_icon(eframe::egui::CursorIcon::ResizeNwSe);
    }
    // The wire under the pointer is drawn highlighted, unless a node or
    // port is there or a gesture is under way.
    let free = hover.node.is_none() && hover.port.is_none() && matches!(preview, Preview::None);
    let geo = geo.with_hovered_wire(hover.wire.clone().filter(|_| free));
    let overlay = overlay(&geo, input, &preview, &hover);
    let painter = ui.painter_at(panel);
    state.marks = paint(&painter, &geo, input.style, &overlay, &mut |b, r| {
        let frame = BoxFrame {
            canvas_box: b,
            rect: r,
            panel,
            painter: &painter,
            transform: &transform,
        };
        extras(ui, frame);
    });
    if let Some(port) = &hover.port {
        super::paint_fan::paint_port_hover(&painter, &geo, &input.style.paint, port);
    }
    super::paint::paint_elbows(&painter, &geo, &input.style.paint);
    let outside_start = input
        .outside_wire
        .as_ref()
        .and_then(|p| geo.port_dot(p))
        .map(|d| (d.pos, d.edge.out()));
    CanvasOutput {
        outside_start,
        response,
        events,
        hover,
        transform,
    }
}

/// The fans up this frame: the boxes that can take a wire drawn from
/// outside the canvas (the pointer really `at`), else what the gesture
/// state says for the fan's `pointer`.
fn fan_now(
    state: &mut CanvasState,
    base: &ScreenGeometry,
    (pointer, at): (Option<Pos2>, Option<Pos2>),
    input: &CanvasInput,
) -> std::collections::BTreeMap<super::model::BoxId, Vec<PortRef>> {
    let fan = match &input.outside_wire {
        Some(from) => state.accepting(base, from.clone(), at),
        None => state.next_fan(base, pointer),
    };
    fan_ports(input.model, &fan, input.accepts)
}

/// This frame's input as the gesture sees it. egui ends a drag as
/// stopped both on release and on its own Escape; today's editors treat
/// both as letting go, and so does the canvas (Escape cancelling instead
/// waits for the maintainer: style `escape_cancels`). egui keeps a drag
/// while its widget is missing for a few frames; a drag that stopped
/// while the canvas wasn't drawn is cancelled as lost capture.
fn pointer_frame(ui: &Ui, response: &Response) -> PointerFrame {
    let button = [
        PointerButton::Primary,
        PointerButton::Secondary,
        PointerButton::Middle,
    ]
    .into_iter()
    .find(|b| response.drag_started_by(*b));
    // Read the response first: its methods lock the context, which
    // `ui.input` already holds inside its closure.
    let frame = PointerFrame {
        drag_started: button,
        dragging: response.dragged(),
        delta: response.drag_delta(),
        drag_stopped: response.drag_stopped(),
        clicked: response.clicked(),
        double_clicked: response.double_clicked(),
        secondary_clicked: response.secondary_clicked(),
        hovered: response.hovered(),
        focused: response.has_focus(),
        over_area: ui.ctx().is_pointer_over_area(),
        ..PointerFrame::default()
    };
    ui.input(|i| PointerFrame {
        pos: i.pointer.latest_pos(),
        press_origin: i.pointer.press_origin(),
        mods: i.modifiers,
        scroll_y: i.smooth_scroll_delta.y,
        wheel_y: wheel_y(i),
        swipe: swipe(i),
        pinch: i.zoom_delta(),
        delete: i.key_pressed(Key::Delete),
        backspace: i.key_pressed(Key::Backspace),
        escape: i.key_pressed(Key::Escape),
        ..frame
    })
}

/// Points per wheel line: egui's own line scroll speed on the desktop.
const LINE_POINTS: f32 = 40.;

/// This frame's mouse-wheel scroll, up/down, in points.
fn wheel_y(i: &egui::InputState) -> f32 {
    i.raw
        .events
        .iter()
        .map(|e| match e {
            Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta,
                ..
            } => delta.y * LINE_POINTS,
            Event::MouseWheel {
                unit: MouseWheelUnit::Page,
                delta,
                ..
            } => delta.y * i.content_rect().height(),
            _ => 0.,
        })
        .sum()
}

/// This frame's trackpad swipe, in points: which way the content moves.
fn swipe(i: &egui::InputState) -> Vec2 {
    i.raw
        .events
        .iter()
        .map(|e| match e {
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta,
                ..
            } => *delta,
            _ => Vec2::ZERO,
        })
        .fold(Vec2::ZERO, |a, b| a + b)
}

/// What the gesture in progress draws on top, in screen terms.
fn overlay(geo: &ScreenGeometry, input: &CanvasInput, preview: &Preview, hover: &Hits) -> Overlay {
    match preview {
        Preview::Wire { from, at } => {
            let Some(start) = geo.port_dot(from) else {
                return Overlay::None;
            };
            // Only while the pointer is over the canvas (`hover` is empty
            // otherwise), and never over a port that ignores drops (D2).
            let refused = hover.port.is_some()
                && geo
                    .drop_port_at(*at, from)
                    .is_some_and(|to| &to != from && !(input.accepts)(from, &to));
            Overlay::Wire {
                from: start.pos,
                side: from.side,
                edge: start.edge,
                to: *at,
                refused,
            }
        }
        Preview::BoxZoom(r) => Overlay::BoxZoom(*r),
        Preview::Mark { lasso, points } => Overlay::Mark {
            lasso: *lasso,
            points: points.clone(),
        },
        Preview::Cut { from, at } => Overlay::Cut {
            from: *from,
            to: *at,
        },
        Preview::Move { .. } | Preview::Resize { .. } | Preview::Elbow { .. } | Preview::None => {
            Overlay::None
        }
    }
}

/// On the frame a move is let go, its boxes are drawn where they were
/// dropped: the page saves the new places only after this frame is
/// painted, so drawing the model as it is would show them back at their
/// old places for one frame before they jump (Sylvain's QA of #1441).
pub(super) fn with_dropped<'a>(
    geo: ScreenGeometry<'a>,
    events: &[CanvasEvent],
) -> ScreenGeometry<'a> {
    let mut moves = Vec::new();
    for event in events {
        match event {
            CanvasEvent::MoveEnded {
                id,
                to,
                end: MoveEnd::Finished,
                ..
            } => moves.push((id, *to)),
            CanvasEvent::MovedWith {
                boxes,
                end: MoveEnd::Finished,
            } => {
                moves.extend(boxes.iter().map(|(id, _, to)| (id, *to)));
            }
            _ => {}
        }
    }
    geo.with_moves(moves)
}
