//! Draws a frame: background, wires, stubs, boxes with their ports, then
//! whatever the gesture in progress shows. Colours come from the model
//! (each box, port and wire) and from `PaintStyle` (the canvas's own).
use super::geometry::ScreenGeometry;
use super::model::{BoxId, CanvasBox, PortRef, Side};
use super::style::{CanvasStyle, HeaderCorners, PaintStyle, StubStyle};
use eframe::egui::epaint::{CornerRadius, CubicBezierShape};
use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};

/// Space between a box's edge and its title or a port label, in page units.
const TEXT_PAD: f32 = 6.;
/// Extra width of a selected wire and a selected box's outline, in points.
const SELECTED_EXTRA: f32 = 1.;
/// A box's outline width, in points.
const OUTLINE: f32 = 1.;
/// Stub ring radius, in points.
const STUB_RING: f32 = 5.;
/// Stub stroke width, in points.
const STUB_WIDTH: f32 = 1.5;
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
}

pub(crate) fn paint(
    painter: &Painter,
    geo: &ScreenGeometry,
    style: &CanvasStyle,
    overlay: &Overlay,
) {
    let p = &style.paint;
    if let Some(bg) = p.background {
        painter.rect_filled(painter.clip_rect(), 0., bg);
    }
    paint_wires(painter, geo, p);
    paint_stubs(painter, geo, style);
    for (b, r) in geo.boxes().filter(|(b, _)| !b.hidden) {
        paint_box(painter, geo, p, b, r);
    }
    paint_overlay(painter, geo, p, overlay);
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
    let stroke = Stroke::new(STUB_WIDTH, style.paint.stub);
    for s in &geo.model().stubs {
        let (Some(port), Some(end)) = (geo.port_pos(&s.at), geo.stub_pos(&s.at)) else {
            continue;
        };
        if hidden(geo, &s.at.node) {
            continue;
        }
        if let StubStyle::Tail { .. } = style.stub {
            painter.line_segment([port, end], stroke);
        }
        painter.circle_stroke(end, STUB_RING, stroke);
    }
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
        let at = pos2(r.left() + TEXT_PAD * zoom, header.center().y);
        painter.text(
            at,
            Align2::LEFT_CENTER,
            &b.title,
            FontId::proportional(size),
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
    let radius = (p.port_radius * zoom).max(p.port_min);
    let label_size = p.label.at(zoom).filter(|_| zoom >= p.label_min_zoom);
    let label_colour = p.label_colour.unwrap_or(b.look.text);
    for port in &b.ports {
        let r = PortRef {
            node: b.id.clone(),
            port: port.name.clone(),
            side: port.side,
        };
        let Some(at) = geo.port_pos(&r) else {
            continue;
        };
        painter.circle_filled(at, radius, port.colour);
        let (Some(label), Some(size)) = (port.label.as_ref(), label_size) else {
            continue;
        };
        let (offset, align) = match port.side {
            Side::Input => (TEXT_PAD * zoom, Align2::LEFT_CENTER),
            Side::Output => (-TEXT_PAD * zoom, Align2::RIGHT_CENTER),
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
            let stroke = Stroke::new(p.wire_width.at(geo.transform().zoom), colour);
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
    }
}
