//! Draws a frame: background, wires, stubs, boxes with their ports, then
//! whatever the gesture in progress shows. Colours come from the model
//! (each box, port and wire) and from `PaintStyle` (the canvas's own).
use super::geometry::ScreenGeometry;
use super::model::{BoxId, CanvasBox, PortRef, Side, Stub};
use super::style::{
    CanvasStyle, HeaderCorners, PaintStyle, StubColour, StubRing, StubStyle, TitleAt,
};
use eframe::egui::epaint::{CornerRadius, CubicBezierShape};
use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};

/// Space between a box's edge and its title, in page units.
const TEXT_PAD: f32 = 6.;
/// Extra width of a selected wire and a selected box's outline, in points.
const SELECTED_EXTRA: f32 = 1.;
/// A box's outline width, in points.
const OUTLINE: f32 = 1.;
/// Stub stroke width, in points.
const STUB_WIDTH: f32 = 1.5;
/// The go-in mark's line width, in points (NG-81).
const GO_IN_STROKE: f32 = 1.2;
/// The padlock badge's body, in points (NE-05).
const LOCK_SIZE: f32 = 8.;
/// The padlock's shackle width and corner rounding, in points.
const LOCK_STROKE: f32 = 1.5;
const LOCK_ROUND: f32 = 2.;
/// Box-zoom rectangle outline width, in points.
const BOX_ZOOM_WIDTH: f32 = 1.;

/// What the gesture in progress adds on top.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Overlay {
    None,
    /// A wire being drawn from a port on `side` at `from` to the pointer at
    /// `to`; `refused` when it is over a port that won't take it.
    Wire {
        from: Pos2,
        side: Side,
        to: Pos2,
        refused: bool,
    },
    BoxZoom(Rect),
    /// A selection drag: the rectangle between two corners, or the lasso
    /// through its points (NG-162).
    Mark {
        lasso: bool,
        points: Vec<Pos2>,
    },
    /// The cut line (NG-184a).
    Cut {
        from: Pos2,
        to: Pos2,
    },
}

/// `after_box` runs right after each shown box is drawn, so what a level
/// adds on a box (the board's value cells and padlocks) is covered by the
/// boxes above it, like the box's own text.
pub(crate) fn paint(
    painter: &Painter,
    geo: &ScreenGeometry,
    style: &CanvasStyle,
    overlay: &Overlay,
    after_box: &mut dyn FnMut(&CanvasBox, Rect),
) {
    let p = &style.paint;
    if let Some(bg) = p.background {
        painter.rect_filled(painter.clip_rect(), 0., bg);
    }
    if p.drag_under {
        paint_overlay(painter, geo, p, overlay);
    }
    paint_wires(painter, geo, p);
    paint_stubs(painter, geo, style);
    for (b, r) in geo.boxes().filter(|(b, _)| !b.hidden) {
        paint_box(painter, geo, p, b, r);
        after_box(b, r);
    }
    if !p.drag_under {
        paint_overlay(painter, geo, p, overlay);
    }
}

fn paint_wires(painter: &Painter, geo: &ScreenGeometry, p: &PaintStyle) {
    let width = p.wire_width.at(geo.transform().zoom);
    for (w, pts) in geo.wire_curves() {
        let stroke = if w.selected {
            Stroke::new(width + SELECTED_EXTRA, p.accent)
        } else {
            Stroke::new(width, w.colour)
        };
        painter.add(CubicBezierShape::from_points_stroke(
            pts,
            false,
            Color32::TRANSPARENT,
            stroke,
        ));
    }
}

fn paint_stubs(painter: &Painter, geo: &ScreenGeometry, style: &CanvasStyle) {
    let zoom = geo.transform().zoom;
    for s in &geo.model().stubs {
        let colour = match style.paint.stub_colour {
            StubColour::Style => style.paint.stub,
            StubColour::Wire => stub_wire_colour(geo, s).unwrap_or(style.paint.stub),
        };
        let stroke = Stroke::new(STUB_WIDTH, colour);
        let (Some(port), Some(end)) = (geo.port_pos(&s.at), geo.stub_pos(&s.at)) else {
            continue;
        };
        if hidden(geo, &s.at.node) {
            continue;
        }
        if let StubStyle::Tail { .. } = style.stub {
            painter.line_segment([port, end], stroke);
        }
        match style.paint.stub_ring {
            StubRing::Fixed(radius) => {
                painter.circle_stroke(end, radius, stroke);
            }
            StubRing::Scaled { radius, dot } => {
                painter.circle_stroke(end, radius * zoom, stroke);
                painter.circle_filled(end, dot * zoom, colour);
            }
            // Drawn with its port, in `paint_ports`.
            StubRing::AroundPort { .. } => {}
        }
    }
}

/// The colour of the stub at `at`, when the style draws rings with their
/// ports (`StubRing::AroundPort`) and the port has one.
fn ring_at(geo: &ScreenGeometry, style: &PaintStyle, at: &PortRef) -> Option<Color32> {
    let StubRing::AroundPort { .. } = style.stub_ring else {
        return None;
    };
    let s = geo.model().stubs.iter().find(|s| &s.at == at)?;
    Some(match style.stub_colour {
        StubColour::Style => style.stub,
        StubColour::Wire => stub_wire_colour(geo, s).unwrap_or(style.stub),
    })
}

/// The colour of the wire stub `s` stands for: the first wire between
/// its port and the box it names.
fn stub_wire_colour(geo: &ScreenGeometry, s: &Stub) -> Option<Color32> {
    geo.model()
        .wires
        .iter()
        .find(|w| {
            (w.from == s.at && w.to.node.0 == s.id) || (w.to == s.at && w.from.node.0 == s.id)
        })
        .map(|w| w.colour)
}

fn hidden(geo: &ScreenGeometry, id: &BoxId) -> bool {
    geo.index_of(id).is_none_or(|i| geo.model().boxes[i].hidden)
}

fn paint_box(painter: &Painter, geo: &ScreenGeometry, p: &PaintStyle, b: &CanvasBox, r: Rect) {
    let zoom = geo.transform().zoom;
    let corner = CornerRadius::from(p.corner * zoom);
    painter.rect_filled(r, corner, b.look.fill);
    let header = Rect::from_min_size(r.min, vec2(r.width(), b.header_h * zoom));
    if let Some(band) = b.look.header {
        let round = match p.header_corners {
            HeaderCorners::Top => CornerRadius {
                sw: 0,
                se: 0,
                ..corner
            },
            HeaderCorners::All => corner,
        };
        painter.rect_filled(header, round, band);
    }
    let outline = if b.selected {
        Stroke::new(OUTLINE + SELECTED_EXTRA, p.accent)
    } else {
        Stroke::new(OUTLINE, b.look.outline)
    };
    painter.rect_stroke(r, corner, outline, StrokeKind::Inside);
    if let Some(size) = p.title.at(zoom) {
        let (at, align) = match p.title_at {
            TitleAt::HeaderCentre => (
                pos2(r.left() + TEXT_PAD * zoom, header.center().y),
                Align2::LEFT_CENTER,
            ),
            TitleAt::TopLeft { inset } => {
                (r.min + vec2(inset[0], inset[1]) * zoom, Align2::LEFT_TOP)
            }
        };
        painter.text(at, align, &b.title, FontId::proportional(size), b.look.text);
    }
    if b.opens {
        paint_go_in(
            painter,
            super::geometry::go_in_mark(r, b.header_h * zoom),
            b.look.text,
        );
    }
    if b.look.locked {
        paint_lock(
            painter,
            pos2(r.right() - TEXT_PAD * zoom, header.center().y),
            b.look.text,
        );
    }
    paint_ports(painter, geo, p, b);
}

/// A small padlock ending at `at`: a body and its shackle, drawn in
/// proportion to `LOCK_SIZE`.
fn paint_lock(painter: &Painter, at: Pos2, colour: Color32) {
    let body = Rect::from_center_size(
        at - vec2(LOCK_SIZE / 2., -LOCK_SIZE / 4.),
        vec2(LOCK_SIZE, LOCK_SIZE * 0.6),
    );
    painter.rect_filled(body, LOCK_ROUND / 2., colour);
    let shackle = Rect::from_min_max(
        pos2(body.left() + LOCK_SIZE * 0.2, body.top() - LOCK_SIZE * 0.45),
        pos2(body.right() - LOCK_SIZE * 0.2, body.top()),
    );
    painter.rect_stroke(
        shackle,
        LOCK_ROUND,
        Stroke::new(LOCK_STROKE, colour),
        StrokeKind::Middle,
    );
}

fn paint_ports(painter: &Painter, geo: &ScreenGeometry, p: &PaintStyle, b: &CanvasBox) {
    let zoom = geo.transform().zoom;
    let label_size = p.label.at(zoom).filter(|_| zoom >= p.label_min_zoom);
    let box_label_colour = p.label_colour.unwrap_or(b.look.text);
    for port in &b.ports {
        let base = match port.side {
            Side::Output => p.output_radius.unwrap_or(p.port_radius),
            Side::Input => p.port_radius,
        };
        let radius = (base * zoom).max(p.port_min);
        let label_colour = port.label_colour.unwrap_or(box_label_colour);
        let r = PortRef {
            node: b.id.clone(),
            port: port.name.clone(),
            side: port.side,
        };
        let Some(at) = geo.port_pos(&r) else {
            continue;
        };
        if let (Some(colour), StubRing::AroundPort { extra }) = (ring_at(geo, p, &r), p.stub_ring) {
            painter.circle_stroke(at, radius + extra, Stroke::new(STUB_WIDTH, colour));
        }
        painter.circle_filled(at, radius, port.colour);
        let (Some(label), Some(size)) = (port.label.as_ref(), label_size) else {
            continue;
        };
        let (offset, align) = match port.side {
            Side::Input => (p.label_pad * zoom, Align2::LEFT_CENTER),
            Side::Output => (-p.label_pad * zoom, Align2::RIGHT_CENTER),
        };
        painter.text(
            at + vec2(offset, 0.),
            align,
            label,
            FontId::proportional(size),
            label_colour,
        );
    }
}

fn paint_overlay(painter: &Painter, geo: &ScreenGeometry, p: &PaintStyle, overlay: &Overlay) {
    match *overlay {
        Overlay::None => {}
        Overlay::Wire {
            from,
            side,
            to,
            refused,
        } => {
            let colour = if refused { p.refused } else { p.accent };
            let width = p.drag_width.unwrap_or(p.wire_width);
            let stroke = Stroke::new(width.at(geo.transform().zoom), colour);
            if !p.drag_curve {
                painter.line_segment([from, to], stroke);
                return;
            }
            let pts = match side {
                Side::Output => geo.curve(from, to),
                Side::Input => geo.curve(to, from),
            };
            painter.add(CubicBezierShape::from_points_stroke(
                pts,
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
        }
        Overlay::BoxZoom(r) => {
            painter.rect_stroke(
                r,
                0.,
                Stroke::new(BOX_ZOOM_WIDTH, p.accent),
                StrokeKind::Middle,
            );
        }
        Overlay::Mark { lasso, ref points } => paint_mark(painter, lasso, points, p.accent),
        Overlay::Cut { from, to } => {
            painter.line_segment([from, to], Stroke::new(CUT_WIDTH, p.refused));
        }
    }
}

/// The go-in mark (NG-81): a small open square with an arrow pointing
/// into it, "this box holds a level".
fn paint_go_in(painter: &Painter, mark: Rect, colour: Color32) {
    let stroke = Stroke::new(GO_IN_STROKE, colour);
    painter.rect_stroke(mark, 1., stroke, StrokeKind::Inside);
    let inner = mark.shrink(mark.width() * 0.25);
    painter.line_segment([inner.left_top(), inner.right_bottom()], stroke);
    painter.line_segment(
        [inner.right_bottom(), pos2(inner.center().x, inner.bottom())],
        stroke,
    );
    painter.line_segment(
        [inner.right_bottom(), pos2(inner.right(), inner.center().y)],
        stroke,
    );
}

/// The cut line's width in screen points (NG-135: drawn like a wire in
/// the refusal colour, so it reads as "these go").
const CUT_WIDTH: f32 = 2.;
/// How see-through a selection drag's fill is.
const MARK_FILL_ALPHA: u8 = 24;

/// A selection rectangle or lasso: a faint fill in the accent colour and
/// an outline (NG-162).
fn paint_mark(painter: &Painter, lasso: bool, points: &[Pos2], accent: Color32) {
    let stroke = Stroke::new(BOX_ZOOM_WIDTH, accent);
    let fill = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), MARK_FILL_ALPHA);
    if !lasso {
        if let (Some(a), Some(b)) = (points.first(), points.last()) {
            let r = Rect::from_two_pos(*a, *b);
            painter.rect_filled(r, 0., fill);
            painter.rect_stroke(r, 0., stroke, StrokeKind::Middle);
        }
    } else if points.len() > 2 {
        painter.add(eframe::egui::Shape::closed_line(points.to_vec(), stroke));
    } else {
        painter.add(eframe::egui::Shape::line(points.to_vec(), stroke));
    }
}
