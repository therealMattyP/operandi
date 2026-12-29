//! Draws a frame: background, wires, stubs, boxes with their ports, then
//! whatever the gesture in progress shows. Colours come from the model
//! (each box, port and wire) and from `PaintStyle` (the canvas's own).
use super::dots::{Dot, Edge};
use super::geometry::ScreenGeometry;
use super::model::{CanvasBox, Display, DotShape, PortRef, Side};
use super::port_icons::{ICON_SIDE, PortGlyph, paint_port_icon};
use super::style::{
    CanvasStyle, HeaderCorners, PaintStyle, StubColour, StubRing, StubStyle, TitleAt,
};
use eframe::egui::epaint::{CornerRadius, CubicBezierShape};
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2,
};

/// Space between a box's edge and its title, in page units.
const TEXT_PAD: f32 = 6.;
/// How much wider than its wire a selected wire's accent band is, in points
/// (NG-132).
const BAND_EXTRA: f32 = 2.5;
/// Extra width of a selected box's outline, in points.
const SELECTED_EXTRA: f32 = 1.;
/// How much wider the wire under the pointer is drawn, in points.
const HOVER_EXTRA: f32 = 1.5;
/// How far the wire under the pointer's colour goes toward white.
const HOVER_LIGHTEN: f32 = 0.45;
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
        /// The edge its dot sits on: the wire leaves straight out of it.
        edge: Edge,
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

/// Port links' look (NG-127d): width, dash and gap in page units; how far
/// their colour goes from the background towards white (10%, the same
/// tint; Sylvain, 2026-12-16); and how many straight pieces draw a curve.
const LINK_WIDTH: f32 = 4.;
const LINK_DASH: f32 = 9.;
const LINK_GAP: f32 = 6.;
const LINK_LIGHTER: f32 = 0.1;
const LINK_STEPS: usize = 32;

/// A dashed wire's dash and gap, in page units (NG-467).
const WIRE_DASH: f32 = 6.;
const WIRE_DASH_GAP: f32 = 4.;

/// `c` a fraction `t` of the way to white, keeping its tint.
fn lighter(c: Color32, t: f32) -> Color32 {
    let up = |v: u8| (v as f32 + (255. - v as f32) * t).round() as u8;
    Color32::from_rgb(up(c.r()), up(c.g()), up(c.b()))
}

/// Points along a cubic curve, for a dashed line that follows it.
fn curve_points(c: [Pos2; 4], steps: usize) -> Vec<Pos2> {
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let u = 1. - t;
            let w = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
            pos2(
                c.iter().zip(w).map(|(p, w)| p.x * w).sum(),
                c.iter().zip(w).map(|(p, w)| p.y * w).sum(),
            )
        })
        .collect()
}

/// The port links, under everything else (NG-127d): from the first box's
/// downstream edge to the second's upstream edge, so they follow drags.
fn paint_links(painter: &Painter, geo: &ScreenGeometry, style: &CanvasStyle) {
    let zoom = geo.transform().zoom;
    let vertical = style.orientation == super::dots::Orientation::Vertical;
    let Some(bg) = style.paint.background else {
        return;
    };
    let stroke = Stroke::new(LINK_WIDTH * zoom, lighter(bg, LINK_LIGHTER));
    for (from, to) in &geo.model().links {
        let (Some(a), Some(b)) = (geo.rect(from), geo.rect(to)) else {
            continue;
        };
        // The same curve as a wire between the two (NG-130).
        let curve = if vertical {
            geo.curve_between(a.center_bottom(), Edge::Bottom, b.center_top(), Edge::Top)
        } else {
            geo.curve_between(a.right_center(), Edge::Right, b.left_center(), Edge::Left)
        };
        painter.extend(eframe::egui::Shape::dashed_line(
            &curve_points(curve, LINK_STEPS),
            stroke,
            LINK_DASH * zoom,
            LINK_GAP * zoom,
        ));
    }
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
) -> super::paint_fan::FanMarks {
    let p = &style.paint;
    if let Some(bg) = p.background {
        painter.rect_filled(painter.clip_rect(), 0., bg);
    }
    if let Some(dots) = p.card.and_then(|c| c.grid) {
        super::paint_card::paint_grid(painter, geo.transform(), dots);
    }
    if p.drag_under {
        paint_overlay(painter, geo, p, overlay);
    }
    // Group frames (NG-127) and notes (NG-135b) go under the wires and
    // the nodes.
    let frame = |b: &CanvasBox| matches!(b.display, Display::Frame | Display::Note);
    for (b, r) in geo.boxes().filter(|(b, _)| !b.hidden && frame(b)) {
        paint_box(painter, geo, p, b, r);
        after_box(b, r);
    }
    paint_links(painter, geo, style);
    // The boxes last dragged come after the rest, over their wires
    // (NG-76b).
    let lifted = geo.lifted();
    for up in [false, true] {
        if up && lifted.is_empty() {
            break;
        }
        paint_wires(painter, geo, p, up);
        paint_stubs(painter, geo, style, up);
        let here = |b: &CanvasBox| !b.hidden && !frame(b) && lifted.contains(&b.id) == up;
        for (b, r) in geo.boxes().filter(|(b, _)| here(b)) {
            paint_box(painter, geo, p, b, r);
            after_box(b, r);
        }
    }
    // No ✕ while a wire is drawn (NG-128b).
    let removes = !matches!(overlay, Overlay::Wire { .. });
    let marks = super::paint_fan::paint_fans(painter, geo, p, removes);
    if !p.drag_under {
        paint_overlay(painter, geo, p, overlay);
    }
    marks
}

/// The wires that end on a lifted box (`up`), or the others.
fn paint_wires(painter: &Painter, geo: &ScreenGeometry, p: &PaintStyle, up: bool) {
    let zoom = geo.transform().zoom;
    let width = p.wire_width.at(zoom);
    for (w, pieces) in geo.wire_curves() {
        if super::lift::wire_lifted(w, geo.lifted()) != up {
            continue;
        }
        let stroke = if geo.hovered_wire() == Some(w.id.as_str()) {
            Stroke::new(
                width + HOVER_EXTRA,
                w.colour.lerp_to_gamma(Color32::WHITE, HOVER_LIGHTEN),
            )
        } else {
            Stroke::new(width, w.colour)
        };
        // Selected: an accent band under the wire, which keeps its type
        // colour (NG-132).
        let band = Stroke::new(stroke.width + BAND_EXTRA, p.accent);
        for stroke in w.selected.then_some(band).into_iter().chain([stroke]) {
            for pts in &pieces {
                if w.dashed {
                    painter.extend(eframe::egui::Shape::dashed_line(
                        &curve_points(*pts, LINK_STEPS),
                        stroke,
                        WIRE_DASH * zoom,
                        WIRE_DASH_GAP * zoom,
                    ));
                    continue;
                }
                painter.add(CubicBezierShape::from_points_stroke(
                    *pts,
                    false,
                    Color32::TRANSPARENT,
                    stroke,
                ));
            }
        }
        // One arrow, on the middle piece (NG-130a).
        if p.wire_arrows {
            paint_arrow(painter, pieces[pieces.len() / 2], zoom, stroke.color);
        }
    }
}

/// An elbow's dot radius, in points (NG-135c; doubled after Sylvain's
/// QA, 2026-12-18).
const ELBOW_RADIUS: f32 = 7.;

/// The elbows of the hovered wire and of selected wires, as small dots
/// on them; a selected elbow in the accent (NG-135c, NG-184b).
pub(crate) fn paint_elbows(painter: &Painter, geo: &ScreenGeometry, p: &PaintStyle) {
    for (w, _) in geo.wire_curves() {
        let shown =
            w.selected || w.selected_elbow.is_some() || geo.hovered_wire() == Some(w.id.as_str());
        if !shown || w.elbows.is_empty() {
            continue;
        }
        for (i, at) in geo.elbow_points(w).into_iter().enumerate() {
            let fill = if w.selected_elbow == Some(i) {
                p.accent
            } else {
                w.colour
            };
            painter.circle(at, ELBOW_RADIUS, fill, Stroke::new(OUTLINE, p.pill_border));
        }
    }
}

/// The direction arrow's length and half width at zoom 1, in points
/// (NG-130a), and the smallest and largest it gets.
const ARROW_LEN: f32 = 7.;
const ARROW_HALF: f32 = 3.5;
const ARROW_MIN: f32 = 0.6;
const ARROW_MAX: f32 = 1.4;

/// A small arrowhead at the middle of a wire, pointing from its output to
/// its input (NG-130a).
pub(crate) fn paint_arrow(painter: &Painter, pts: [Pos2; 4], zoom: f32, colour: Color32) {
    let [a, b, c, d] = pts.map(|q| q.to_vec2());
    // The bezier's point and direction at its middle.
    let mid = (a + 3. * b + 3. * c + d) / 8.;
    let dir = ((d + c) - (a + b)).normalized();
    if !dir.is_finite() {
        return;
    }
    let s = zoom.clamp(ARROW_MIN, ARROW_MAX);
    let side = vec2(-dir.y, dir.x) * ARROW_HALF * s;
    let tip = mid + dir * ARROW_LEN * s / 2.;
    let back = mid - dir * ARROW_LEN * s / 2.;
    painter.add(eframe::egui::Shape::convex_polygon(
        vec![
            tip.to_pos2(),
            (back + side).to_pos2(),
            (back - side).to_pos2(),
        ],
        colour,
        Stroke::NONE,
    ));
}

/// The stubs on lifted boxes (`up`), or on the others.
fn paint_stubs(painter: &Painter, geo: &ScreenGeometry, style: &CanvasStyle, up: bool) {
    let zoom = geo.transform().zoom;
    let here = |s: &&super::model::Stub| geo.lifted().contains(&s.at.node) == up;
    for s in geo.model().stubs.iter().filter(here) {
        let colour = match style.paint.stub_colour {
            StubColour::Style => style.paint.stub,
            StubColour::Wire => geo.stub_colour(s).unwrap_or(style.paint.stub),
        };
        let stroke = Stroke::new(STUB_WIDTH, colour);
        let (Some(port), Some(end)) = (geo.port_pos(&s.at), geo.stub_pos(&s.at)) else {
            continue;
        };
        if geo.box_by_id(&s.at.node).is_none_or(|b| b.hidden) {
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
    let s = geo.stub(at)?;
    Some(match style.stub_colour {
        StubColour::Style => style.stub,
        StubColour::Wire => geo.stub_colour(s).unwrap_or(style.stub),
    })
}

fn paint_box(painter: &Painter, geo: &ScreenGeometry, p: &PaintStyle, b: &CanvasBox, r: Rect) {
    let zoom = geo.transform().zoom;
    let corner = CornerRadius::from(p.corner * zoom);
    if b.raised {
        super::paint_fan::paint_shadow(painter, r, corner);
    }
    // The fan labels the box's own dots, so the box no longer dims behind
    // it (Sylvain, 2026-12-15, replacing NG-78, 4).
    let fade = |c: Color32| c;
    if b.display == Display::Note {
        super::paint_note::paint_note(painter, zoom, p, b, r);
        return;
    }
    if b.display == Display::Pin {
        // Only its dot and the level's label; selected, a faint outline.
        if b.selected {
            painter.rect_stroke(
                r,
                corner,
                Stroke::new(OUTLINE, p.accent),
                StrokeKind::Outside,
            );
        }
        return;
    }
    if let Some(card) = p.card {
        paint_card_box(painter, geo, p, &card, b, r);
        return;
    }
    painter.rect_filled(r, corner, fade(b.look.fill));
    if b.display == Display::Compact {
        paint_compact(painter, geo, p, b, r, &fade);
        return;
    }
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
    if b.display == Display::Frame {
        super::paint_banks::paint_bank_fills(painter, geo, b, r, corner);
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
        let galley =
            painter.layout_no_wrap(b.title.clone(), FontId::proportional(size), b.look.text);
        let text = align.anchor_size(at, galley.size());
        // NG-90a: the icon first, at the title's start, the title after it.
        let shift = paint_icon(painter, b, pos2(text.left(), text.center().y), zoom);
        painter.galley(text.min + vec2(shift, 0.), galley, b.look.text);
    }
    if b.opens {
        paint_go_in(
            painter,
            super::geometry::go_in_mark(r, b.header_h * zoom),
            b.look.text,
        );
    }
    if b.look.pinned {
        paint_pin_outline(painter, r, zoom, b.look.text);
    }
    if b.look.locked {
        paint_lock(
            painter,
            pos2(r.right() - TEXT_PAD * zoom, header.center().y),
            b.look.text,
        );
    }
    if let Some(strip) = b.look.strip {
        paint_strip(painter, r, corner, zoom, strip);
    }
    paint_ports(painter, geo, p, b);
    if b.display == Display::Frame {
        super::paint_banks::paint_bank_labels(painter, geo, p, b, r);
    }
}

/// A box in the card look (`PaintStyle::card`): the card or frame from
/// `paint_card`, then the marks and ports every look puts on it.
fn paint_card_box(
    painter: &Painter,
    geo: &ScreenGeometry,
    p: &PaintStyle,
    card: &super::style::CardLook,
    b: &CanvasBox,
    r: Rect,
) {
    let zoom = geo.transform().zoom;
    let frame = b.display == Display::Frame;
    if frame {
        super::paint_card::paint_frame(painter, geo, p, card, b, r);
    } else {
        super::paint_card::paint_node(painter, zoom, p, card, b, r);
    }
    if b.opens {
        // The open-in-its-graph button: the same orange square on every
        // closed group and folded stack as in an open one's title chip
        // (NG-90b; Sylvain, 2026-12-21).
        let mark = super::geometry::go_in_mark(r, b.header_h * zoom);
        paint_go_in(painter, mark, card.mark);
    }
    if b.look.pinned {
        paint_pin_outline(painter, r, zoom, b.look.text);
    }
    if b.look.locked {
        let mid = super::paint_card::header_rect(b, r, zoom).center().y;
        paint_lock(painter, pos2(r.right() - TEXT_PAD * zoom, mid), b.look.text);
    }
    if b.display == Display::Compact {
        paint_compact_dots(painter, geo, p, b, &|c| c);
    } else {
        paint_ports(painter, geo, p, b);
    }
    if frame {
        super::paint_banks::paint_bank_labels(painter, geo, p, b, r);
    }
    if let Some(badge) = b.look.badge {
        super::paint_card::paint_badge(painter, zoom, card.mark, b, r, badge);
    }
}

/// A header icon's side and the space after it, in page units (NG-90a:
/// "at the label's height, 16 points").
const ICON_SIZE: f32 = 16.;
const ICON_GAP: f32 = 4.;

/// How much room box `b`'s icon takes before its title, on screen.
fn icon_room(b: &CanvasBox, zoom: f32) -> f32 {
    if b.icon.is_some() {
        (ICON_SIZE + ICON_GAP) * zoom
    } else {
        0.
    }
}

/// Box `b`'s icon with its left edge's middle at `at` (NG-90a), in the
/// tint its level chose; how far the title moves right for it.
fn paint_icon(painter: &Painter, b: &CanvasBox, at: Pos2, zoom: f32) -> f32 {
    let Some(icon) = b.icon else {
        return 0.;
    };
    let side = ICON_SIZE * zoom;
    let rect = Rect::from_min_size(pos2(at.x, at.y - side / 2.), vec2(side, side));
    let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
    painter.image(icon.texture, rect, uv, icon.tint);
    icon_room(b, zoom)
}

/// The family strip's height at zoom 1, in points (NG-92).
const STRIP_H: f32 = 3.;

/// The node family's strip along a box's top edge (NG-92).
fn paint_strip(painter: &Painter, r: Rect, corner: CornerRadius, zoom: f32, colour: Color32) {
    let band = Rect::from_min_size(r.min, vec2(r.width(), (STRIP_H * zoom).max(1.)));
    let round = CornerRadius {
        sw: 0,
        se: 0,
        ..corner
    };
    painter.rect_filled(band, round, colour);
}

/// A compact box (NG-75): its outline, family strip, its name in the
/// middle, and its dots (each where its wires go, NG-77).
fn paint_compact(
    painter: &Painter,
    geo: &ScreenGeometry,
    p: &PaintStyle,
    b: &CanvasBox,
    r: Rect,
    fade: &dyn Fn(Color32) -> Color32,
) {
    let zoom = geo.transform().zoom;
    let corner = CornerRadius::from(p.corner * zoom);
    if let Some(strip) = b.look.strip {
        paint_strip(painter, r, corner, zoom, fade(strip));
    }
    let outline = if b.selected {
        Stroke::new(OUTLINE + SELECTED_EXTRA, p.accent)
    } else {
        Stroke::new(OUTLINE, fade(b.look.outline))
    };
    painter.rect_stroke(r, corner, outline, StrokeKind::Inside);
    if b.look.pinned {
        paint_pin_outline(painter, r, zoom, b.look.text);
    }
    if let Some(size) = p.title.at(zoom) {
        // One line, cut with "…" when the box is narrower than the name
        // (its size follows the ports, NG-91).
        let mut job = LayoutJob::simple_singleline(
            b.title.clone(),
            FontId::proportional(size),
            fade(b.look.text),
        );
        let icon = icon_room(b, zoom);
        job.wrap =
            TextWrapping::truncate_at_width((r.width() - 2. * TEXT_PAD * zoom - icon).max(1.));
        let galley = painter.layout_job(job);
        // The icon and the name centred together (NG-90a).
        let at = r.center() - (galley.size() + vec2(icon, 0.)) / 2.;
        let shift = paint_icon(painter, b, pos2(at.x, r.center().y), zoom);
        painter.galley(at + vec2(shift, 0.), galley, b.look.text);
    }
    paint_compact_dots(painter, geo, p, b, fade);
}

/// A compact box's dots, each where its wires go (NG-77), with their
/// live values.
fn paint_compact_dots(
    painter: &Painter,
    geo: &ScreenGeometry,
    p: &PaintStyle,
    b: &CanvasBox,
    fade: &dyn Fn(Color32) -> Color32,
) {
    let zoom = geo.transform().zoom;
    let radius = (p.port_radius * zoom).max(p.port_min);
    for dot in geo.own_dots(&b.id) {
        let Some(port) = b.port(&dot.port.port, dot.port.side) else {
            continue;
        };
        // An input takes one wire (Sylvain, 2026-12-17): once it has one
        // it shows as taken, filled in the text colour inside its type's
        // outline.
        if let DotShape::Icon(g) = port.shape {
            paint_icon_dot(painter, dot.pos, zoom, p, g, !dot.wired);
            if let Some(value) = port.value.as_deref().filter(|_| dot.wired && !dot.fan) {
                paint_value(painter, dot, radius, zoom, value, fade(b.look.text));
            }
            continue;
        }
        let taken = dot.wired && dot.port.side == Side::Input;
        let fill = if taken { b.look.text } else { port.colour };
        paint_dot(painter, dot.pos, radius, port.shape, fade(fill), dot.wired);
        if taken {
            paint_dot(
                painter,
                dot.pos,
                radius,
                port.shape,
                fade(port.colour),
                false,
            );
        }
        if let Some(value) = port.value.as_deref().filter(|_| dot.wired && !dot.fan) {
            paint_value(painter, dot, radius, zoom, value, fade(b.look.text));
        }
    }
}

/// Room between a dot and its value label, in page units (NG-137).
const VALUE_GAP: f32 = 3.;
/// A value label's text size, in page units.
const VALUE_SIZE: f32 = 9.;
/// Below this text size on screen, value labels aren't drawn.
const VALUE_MIN: f32 = 6.;

/// A port's live value beside its dot, outside the box and clear of the
/// wire: above it on a side edge, beside it on the top or bottom.
fn paint_value(painter: &Painter, dot: &Dot, radius: f32, zoom: f32, value: &str, colour: Color32) {
    let size = VALUE_SIZE * zoom;
    if size < VALUE_MIN {
        return;
    }
    let gap = radius + VALUE_GAP * zoom;
    let (at, align) = match dot.edge {
        Edge::Left => (dot.pos + vec2(-gap, -gap), Align2::RIGHT_BOTTOM),
        Edge::Right => (dot.pos + vec2(gap, -gap), Align2::LEFT_BOTTOM),
        Edge::Top => (dot.pos + vec2(gap, -gap), Align2::LEFT_BOTTOM),
        Edge::Bottom => (dot.pos + vec2(gap, gap), Align2::LEFT_TOP),
    };
    painter.text(at, align, value, FontId::proportional(size), colour);
}

/// A port's type icon (NG-110) at `at`: 14 page units square, never
/// smaller than a dot; `free` (no wire) draws it faded (NG-111).
fn paint_icon_dot(
    painter: &Painter,
    at: Pos2,
    zoom: f32,
    p: &PaintStyle,
    g: PortGlyph,
    free: bool,
) {
    let side = (ICON_SIDE * zoom).max(2. * p.port_min);
    paint_port_icon(painter, at, side, g, free);
}

/// Outline width of a hollow (unconnected) dot, in points (NG-111).
const HOLLOW_STROKE: f32 = 1.5;

/// One port dot (NG-110): a type's icon, or a plain dot filled when wired
/// and a hollow ring when not (NG-111).
pub(crate) fn paint_dot(
    painter: &Painter,
    at: Pos2,
    radius: f32,
    shape: DotShape,
    colour: Color32,
    filled: bool,
) {
    match shape {
        DotShape::Circle if filled => {
            painter.circle_filled(at, radius, colour);
        }
        DotShape::Circle => {
            painter.circle_stroke(at, radius, Stroke::new(HOLLOW_STROKE, colour));
        }
        DotShape::Icon(g) => paint_port_icon(painter, at, 2. * radius, g, !filled),
    }
}

/// A small padlock ending at `at`: a body and its shackle, drawn in
/// proportion to `LOCK_SIZE`.
/// A pinned box's second, dashed border: how far outside the box it
/// runs, and its dash and gap, in page units (NG-212e; Sylvain,
/// 2026-12-17: a dashed outline rather than a pin icon).
const PIN_OUTSET: f32 = 4.;
const PIN_DASH: f32 = 4.;
const PIN_GAP: f32 = 3.;
const PIN_STROKE: f32 = 1.;

/// A pinned box's dashed border, just outside its own (NG-212e).
fn paint_pin_outline(painter: &Painter, r: Rect, zoom: f32, colour: Color32) {
    let o = r.expand(PIN_OUTSET * zoom);
    let corners = [
        o.left_top(),
        o.right_top(),
        o.right_bottom(),
        o.left_bottom(),
        o.left_top(),
    ];
    painter.extend(eframe::egui::Shape::dashed_line(
        &corners,
        Stroke::new(PIN_STROKE, colour),
        (PIN_DASH * zoom).max(1.),
        (PIN_GAP * zoom).max(1.),
    ));
}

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
    // Buttons are drawn by the fan painter (`paint_fan::paint_button`).
    for port in b.ports.iter().filter(|p| !p.button) {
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
        let wired = geo.port_dot(&r).is_some_and(|d| d.wired);
        if let DotShape::Icon(g) = port.shape {
            paint_icon_dot(painter, at, zoom, p, g, !wired);
        }
        let filled = !p.hollow_unwired || wired;
        // A wired input is drawn taken, as on compact boxes.
        let taken = wired && port.side == Side::Input;
        let fill = if taken { b.look.text } else { port.colour };
        if !matches!(port.shape, DotShape::Icon(_)) {
            paint_dot(painter, at, radius, port.shape, fill, filled);
            if taken {
                paint_dot(painter, at, radius, port.shape, port.colour, false);
            }
        }
        // A frame's names sit in its banks (paint_banks).
        let (Some(label), Some(size), false) =
            (port.label.as_ref(), label_size, b.display == Display::Frame)
        else {
            continue;
        };
        let pad = (p.label_pad + port.indent) * zoom;
        let (offset, align) = match port.side {
            Side::Input => (pad, Align2::LEFT_CENTER),
            Side::Output => (-pad, Align2::RIGHT_CENTER),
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
            edge,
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
                Side::Output => geo.curve_between(from, edge, to, edge.opposite()),
                Side::Input => geo.curve_between(to, edge.opposite(), from, edge),
            };
            painter.add(CubicBezierShape::from_points_stroke(
                pts,
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
            if p.wire_arrows {
                paint_arrow(painter, pts, geo.transform().zoom, colour);
            }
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

/// The go-in mark (NG-81), "open this in its own tab" (Sylvain's icon,
/// 2026-12-21; drawn by the canvas like the port icons, issue #1804): a
/// square with a thick outline and an arrow from its middle out to its
/// top-right corner, with a solid head. Points are shares of the side.
pub(crate) fn paint_go_in(painter: &Painter, mark: Rect, colour: Color32) {
    let side = mark.width();
    let stroke = Stroke::new((side * GO_IN_WEIGHT).max(GO_IN_STROKE), colour);
    // Not snapped to pixels on its own, so the square and its arrow move
    // together while the page zooms.
    painter.add(
        eframe::egui::epaint::RectShape::stroke(
            mark,
            side * GO_IN_ROUND,
            stroke,
            StrokeKind::Inside,
        )
        .with_round_to_pixels(false),
    );
    let at = |[x, y]: [f32; 2]| mark.min + vec2(x, y) * side;
    painter.line_segment([at(GO_IN_TAIL), at(GO_IN_NECK)], stroke);
    painter.add(Shape::convex_polygon(
        GO_IN_HEAD.into_iter().map(at).collect(),
        colour,
        Stroke::NONE,
    ));
}

/// The go-in icon's outline weight and corner, as shares of its side, and
/// its arrow: the tail, where the shaft meets the head, and the head's
/// three corners (Sylvain's drawing).
const GO_IN_WEIGHT: f32 = 0.1;
const GO_IN_ROUND: f32 = 0.06;
const GO_IN_TAIL: [f32; 2] = [0.32, 0.68];
const GO_IN_NECK: [f32; 2] = [0.6, 0.4];
const GO_IN_HEAD: [[f32; 2]; 3] = [[0.45, 0.25], [0.75, 0.25], [0.75, 0.55]];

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
