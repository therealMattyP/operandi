//! What the canvas draws over its boxes: the port fan's label pills beside
//! the box's own dots, black, screen-sized and never overlapping, and its
//! "+" buttons on black pills (NG-78, NG-94, NG-115; Sylvain, 2026-12-15
//! and 2026-12-20), the ✕ that removes an unwired mapped
//! port (NG-128b), and the drop shadow under a raised box (NG-76a).
use super::dots::{Dot, Edge, PLUS_HALF, PLUS_PAD_END, PLUS_R};
use super::geometry::ScreenGeometry;
use super::model::{BoxId, Display, PortRef};
use super::style::PaintStyle;
use eframe::egui::epaint::{CornerRadius, Shadow};
use eframe::egui::{
    Align2, Color32, FontId, Galley, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2,
};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The pill around a fan label (NG-94; Sylvain, 2026-12-20; the mockup's
/// `.pill`), in points: its height, the padding either side of the text,
/// and its border width.
pub(crate) const PILL_H: f32 = 18.;
const PILL_PAD_X: f32 = 6.;
const PILL_BORDER: f32 = 1.;
/// Space between a fan dot and its pill, in points.
const PILL_GAP: f32 = 5.;
/// The least space between two pills of one edge on screen: down a side
/// edge (their height plus this is NG-94's 20 points), and along a top or
/// bottom edge (the mean of their widths plus this, NG-94's "6 points").
pub(crate) const PILL_SIDE_GAP: f32 = 2.;
pub(crate) const PILL_SPACE: f32 = 6.;
/// The fan's label size, in points: readable at any zoom (NG-78).
pub(crate) const FAN_TEXT: f32 = 11.;
/// The raised box's shadow: its offset, blur and how dark it is
/// (NG-76a, "a deep drop shadow").
const SHADOW_OFFSET: [i8; 2] = [0, 6];
const SHADOW_BLUR: u8 = 18;
const SHADOW_SPREAD: u8 = 2;
const SHADOW_ALPHA: u8 = 170;
/// The soft shadow under a label pill or a "+" button's pill, so it reads
/// over a node it covers (NG-94, NG-115; the mockup's `0 2px 6px`).
const PILL_SHADOW_OFFSET: [i8; 2] = [0, 2];
const PILL_SHADOW_BLUR: u8 = 6;
const PILL_SHADOW_ALPHA: u8 = 128;
/// A fan button's circled "+": its line width, and the space between it
/// and its word, in points (its radius is `dots::PLUS_R`).
const BUTTON_STROKE: f32 = 1.5;
const BUTTON_TEXT_GAP: f32 = 4.;
/// The remove mark's radius and the space before it, in points (NG-128b:
/// "a small round ✕").
const REMOVE_RADIUS: f32 = 6.;
const REMOVE_GAP: f32 = 4.;
/// The ✕'s line width, in points.
const REMOVE_STROKE: f32 = 1.4;

/// Where this frame's fan pills and remove marks landed on screen, for
/// the next frame: a click on a mark removes its port, and the pointer on
/// a pill keeps its fan up.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FanMarks {
    /// Per fanned box, the screen area of each dot, pill and mark.
    pub hulls: Vec<(BoxId, Rect)>,
    pub removes: Vec<(PortRef, Rect)>,
}

impl FanMarks {
    /// The port whose remove mark is at `p`.
    pub(crate) fn remove_at(&self, p: Pos2) -> Option<&PortRef> {
        self.removes
            .iter()
            .find(|(_, r)| r.contains(p))
            .map(|(port, _)| port)
    }

    /// Whether `p` is on one of `id`'s pills or marks.
    pub(crate) fn holds(&self, id: &BoxId, p: Pos2) -> bool {
        self.hulls.iter().any(|(b, r)| b == id && r.contains(p))
    }
}

/// One fan label waiting to be drawn: its dot, where its pill is anchored
/// and how, its text laid out, and whether a ✕ follows it.
struct Label<'a> {
    dot: &'a Dot,
    anchor: Pos2,
    align: Align2,
    galley: Arc<Galley>,
    mark: bool,
}

impl Label<'_> {
    /// The pill's size along its dot's edge: its height down a side edge,
    /// its width along a top or bottom one.
    fn extent(&self) -> f32 {
        match self.dot.edge {
            Edge::Left | Edge::Right => PILL_H,
            Edge::Top | Edge::Bottom => self.galley.size().x + 2. * PILL_PAD_X,
        }
    }
}

/// Every port fan that's up: each of the box's own dots gets its port's
/// name in a pill beside it, away from the box; a port with no dot (a
/// "+") is a button.
/// An unwired removable port gets a ✕ past its pill, or past its dot on
/// an expanded box (NG-128b), unless `removes` is off (a wire is drawn).
pub(crate) fn paint_fans(
    painter: &Painter,
    geo: &ScreenGeometry,
    p: &PaintStyle,
    removes: bool,
) -> FanMarks {
    let zoom = geo.transform().zoom;
    let radius = (p.port_radius * zoom).max(p.port_min);
    let mut marks = FanMarks::default();
    let mut labels = Vec::new();
    for dot in geo.dots().iter() {
        if !dot.fan && (!removes || dot.wired) {
            continue;
        }
        let Some(b) = geo.box_by_id(&dot.port.node) else {
            continue;
        };
        let Some(port) = b.port(&dot.port.port, dot.port.side) else {
            continue;
        };
        let away = dot.edge.out();
        let mark = removes && port.removable && !dot.wired;
        if !dot.fan {
            // An expanded box's names sit inside it, and a frame's fill
            // its bank, so the ✕ goes past the dot, inward (NG-128a).
            if mark && matches!(b.display, Display::Expanded | Display::Frame) {
                let c = dot.pos + away * (radius + REMOVE_GAP + REMOVE_RADIUS);
                marks
                    .removes
                    .push((dot.port.clone(), paint_remove(painter, p, c)));
            }
            continue;
        }
        let label = port.label.as_deref().unwrap_or(&port.name);
        if dot.button {
            // IN reads after its "+", OUT before it, so both face inward;
            // a frame's IN is its members' half, an output (NG-127e).
            // Flowing down both sit on the right, words after.
            let after = dot.edge == Edge::Right
                || if b.display == Display::Frame {
                    dot.port.port.starts_with("in:")
                } else {
                    dot.port.side == super::model::Side::Input
                };
            let r = paint_button(painter, p, dot.pos, after, label);
            marks
                .hulls
                .push((dot.port.node.clone(), r.expand(REMOVE_GAP)));
            continue;
        }
        let align = match (away.x, away.y) {
            (x, _) if x < 0. => Align2::RIGHT_CENTER,
            (x, _) if x > 0. => Align2::LEFT_CENTER,
            (_, y) if y < 0. => Align2::CENTER_BOTTOM,
            _ => Align2::CENTER_TOP,
        };
        labels.push(Label {
            dot,
            anchor: dot.pos + away * (radius + PILL_GAP),
            align,
            galley: pill_galley(painter, p, label),
            mark,
        });
    }
    spread_labels(&mut labels);
    for l in labels {
        paint_label(painter, p, radius, l, &mut marks);
    }
    marks
}

/// One label's pill, its ✕ when it has one, and their hull.
fn paint_label(painter: &Painter, p: &PaintStyle, radius: f32, l: Label, marks: &mut FanMarks) {
    let away = l.dot.edge.out();
    let pill = paint_pill_galley(painter, p, l.anchor, l.align, l.galley);
    let mut hull = pill.union(Rect::from_center_size(l.dot.pos, vec2(radius, radius) * 2.));
    if l.mark {
        // Past the pill's far edge, along the same way out.
        let edge = pill.center() + away * (pill.size() / 2.).dot(away.abs());
        let c = edge + away * (REMOVE_GAP + REMOVE_RADIUS);
        let r = paint_remove(painter, p, c);
        hull = hull.union(r);
        marks.removes.push((l.dot.port.clone(), r));
    }
    marks
        .hulls
        .push((l.dot.port.node.clone(), hull.expand(REMOVE_GAP)));
}

/// Labels never overlap (NG-94): the pills of one edge of one box that
/// come closer on screen than they are big (zoomed out) spread from
/// their middle to the least gaps, keeping their order.
fn spread_labels(labels: &mut [Label]) {
    let mut groups: BTreeMap<(&BoxId, Edge), Vec<usize>> = BTreeMap::new();
    for (i, l) in labels.iter().enumerate() {
        groups
            .entry((&l.dot.port.node, l.dot.edge))
            .or_default()
            .push(i);
    }
    let mut moves = Vec::new();
    for ((_, edge), group) in groups {
        let side = matches!(edge, Edge::Left | Edge::Right);
        let along = |p: Pos2| if side { p.y } else { p.x };
        let gap = if side { PILL_SIDE_GAP } else { PILL_SPACE };
        let mut items: Vec<(usize, f32, f32)> = group
            .into_iter()
            .map(|i| (i, along(labels[i].anchor), labels[i].extent()))
            .collect();
        items.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut spots: Vec<(f32, f32)> = items.iter().map(|&(_, at, e)| (at, e)).collect();
        spread(&mut spots, gap);
        for ((i, _, _), (at, _)) in items.into_iter().zip(spots) {
            moves.push((i, side, at));
        }
    }
    for (i, side, at) in moves {
        let a = &mut labels[i].anchor;
        if side {
            a.y = at;
        } else {
            a.x = at;
        }
    }
}

/// `spots`, sorted, are pills' centres along one edge and their sizes
/// along it. When any two neighbours are closer than the mean of their
/// sizes plus `gap`, they all spread from the middle of the first and
/// last to exactly those distances (NG-94; the mockup's `addPills`);
/// otherwise they stay.
pub(crate) fn spread(spots: &mut [(f32, f32)], gap: f32) {
    let need = |a: (f32, f32), b: (f32, f32)| (a.1 + b.1) / 2. + gap;
    let tight = spots.windows(2).any(|w| w[1].0 - w[0].0 < need(w[0], w[1]));
    let (Some(first), Some(last), true) = (spots.first(), spots.last(), tight) else {
        return;
    };
    let mid = (first.0 + last.0) / 2.;
    let mut offs = vec![0.];
    for w in spots.windows(2) {
        let prev = offs.last().copied().unwrap_or(0.);
        offs.push(prev + need(w[0], w[1]));
    }
    let total = offs.last().copied().unwrap_or(0.);
    for (s, off) in spots.iter_mut().zip(offs) {
        s.0 = mid - total / 2. + off;
    }
}

/// A "+" button (NG-115): a circled plus centred at `c`, its word after it
/// or before it, on a black pill with a soft shadow; the pill's screen
/// rect (the mockup's `.plus`).
fn paint_button(painter: &Painter, p: &PaintStyle, c: Pos2, after: bool, word: &str) -> Rect {
    let galley =
        painter.layout_no_wrap(word.to_owned(), FontId::proportional(FAN_TEXT), p.pill_text);
    let long = PLUS_R + BUTTON_TEXT_GAP + galley.size().x + PLUS_PAD_END;
    let (left, right) = if after {
        (c.x - PLUS_HALF, c.x + long)
    } else {
        (c.x - long, c.x + PLUS_HALF)
    };
    let pill = Rect::from_min_max(pos2(left, c.y - PLUS_HALF), pos2(right, c.y + PLUS_HALF));
    let round = CornerRadius::from(PLUS_HALF);
    paint_pill_shadow(painter, pill, round);
    painter.rect_filled(pill, round, p.pill_fill);
    let stroke = Stroke::new(BUTTON_STROKE, p.pill_border.gamma_multiply(2.));
    painter.circle(c, PLUS_R, p.pill_fill, stroke);
    let arm = PLUS_R * 0.55;
    let cross = Stroke::new(BUTTON_STROKE, p.pill_text);
    painter.line_segment([c - vec2(arm, 0.), c + vec2(arm, 0.)], cross);
    painter.line_segment([c - vec2(0., arm), c + vec2(0., arm)], cross);
    let gap = PLUS_R + BUTTON_TEXT_GAP;
    let (at, align) = if after {
        (c + vec2(gap, 0.), Align2::LEFT_CENTER)
    } else {
        (c - vec2(gap, 0.), Align2::RIGHT_CENTER)
    };
    let text = align.anchor_size(at, galley.size());
    painter.galley(text.min, galley, p.pill_text);
    pill
}

/// The small round ✕ centred at `c`; its screen rect.
fn paint_remove(painter: &Painter, p: &PaintStyle, c: Pos2) -> Rect {
    painter.circle(
        c,
        REMOVE_RADIUS,
        p.pill_fill,
        Stroke::new(PILL_BORDER, p.pill_border),
    );
    let arm = REMOVE_RADIUS * 0.45;
    let stroke = Stroke::new(REMOVE_STROKE, p.pill_border.gamma_multiply(2.));
    for d in [vec2(arm, arm), vec2(arm, -arm)] {
        painter.line_segment([c - d, c + d], stroke);
    }
    Rect::from_center_size(c, vec2(REMOVE_RADIUS, REMOVE_RADIUS) * 2.)
}

/// A fan label's text, laid out at the fan's size.
fn pill_galley(painter: &Painter, p: &PaintStyle, text: &str) -> Arc<Galley> {
    painter.layout_no_wrap(text.to_owned(), FontId::proportional(FAN_TEXT), p.pill_text)
}

/// A laid-out label in its pill: the style's (black) fill, a thin border
/// and a soft shadow, `PILL_H` tall whatever the zoom (NG-94).
fn paint_pill_galley(
    painter: &Painter,
    p: &PaintStyle,
    at: Pos2,
    align: Align2,
    galley: Arc<Galley>,
) -> Rect {
    let size = vec2(galley.size().x + 2. * PILL_PAD_X, PILL_H);
    let pill = align.anchor_size(at, size);
    let round = CornerRadius::from(size.y / 2.);
    paint_pill_shadow(painter, pill, round);
    painter.rect(
        pill,
        round,
        p.pill_fill,
        Stroke::new(PILL_BORDER, p.pill_border),
        StrokeKind::Inside,
    );
    let text = Align2::CENTER_CENTER.anchor_size(pill.center(), galley.size());
    painter.galley(text.min, galley, p.pill_text);
    pill
}

/// The soft shadow under a pill.
fn paint_pill_shadow(painter: &Painter, r: Rect, round: CornerRadius) {
    let shadow = Shadow {
        offset: PILL_SHADOW_OFFSET,
        blur: PILL_SHADOW_BLUR,
        spread: 0,
        color: Color32::from_black_alpha(PILL_SHADOW_ALPHA),
    };
    painter.add(shadow.as_shape(r, round));
}

/// The deep drop shadow under a raised box (NG-76a).
pub(crate) fn paint_shadow(painter: &Painter, r: Rect, corner: CornerRadius) {
    let shadow = Shadow {
        offset: SHADOW_OFFSET,
        blur: SHADOW_BLUR,
        spread: SHADOW_SPREAD,
        color: Color32::from_black_alpha(SHADOW_ALPHA),
    };
    painter.add(shadow.as_shape(r, corner));
}

/// How much bigger than its dot the hover ring around a port is, in
/// points, and its stroke (Sylvain, 2026-12-15: ports light up under the
/// pointer, so it is clear what a press will grab).
const HOVER_RING_GROW: f32 = 3.;
const HOVER_RING_STROKE: f32 = 1.6;
/// The hover glow's opacity inside the ring.
const HOVER_GLOW: f32 = 0.35;

/// The port under the pointer lights up: a soft accent glow and ring
/// around its dot, drawn over everything else.
pub(crate) fn paint_port_hover(
    painter: &Painter,
    geo: &ScreenGeometry,
    p: &PaintStyle,
    port: &PortRef,
) {
    let Some(at) = geo.port_pos(port) else {
        return;
    };
    let zoom = geo.transform().zoom;
    let r = (p.port_radius * zoom).max(p.port_min) + HOVER_RING_GROW;
    painter.circle_filled(at, r, p.accent.gamma_multiply(HOVER_GLOW));
    painter.circle_stroke(at, r, Stroke::new(HOVER_RING_STROKE, p.accent));
}
