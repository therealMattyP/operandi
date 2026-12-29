//! Where a frame's boxes, ports, wires and stubs land on screen, and what
//! is under a point. Pure: no egui context, so all of it is unit-tested.
use super::dots::{self, Dot, DotInput, DotLayout, Edge};
use super::model::{
    BoxId, CanvasBox, CanvasModel, Display, ModelIndex, Port, PortRef, Side, Stub, Wire,
};
use super::paint_chip::ChipPart;
use super::style::{CanvasStyle, PortPick, StubStyle, WirePick};
use super::view::Transform;
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use std::collections::BTreeMap;

/// Points sampled along a wire's curve when measuring how far the pointer
/// is from it (the Schematic's wire hover).
const WIRE_SAMPLES: usize = 16;
/// How near an elbow's dot a press grabs it, in points (NG-184b).
pub(crate) const ELBOW_HIT: f32 = 9.;

/// One frame's screen positions, for hit tests now and drawing later.
pub(crate) struct ScreenGeometry<'a> {
    model: &'a CanvasModel,
    index: ModelIndex<'a>,
    style: &'a CanvasStyle,
    t: Transform,
    zoom: f32,
    /// Index-aligned with `model.boxes`.
    rects: Vec<Rect>,
    /// The boxes whose port fan is up, with the ports each shows (NG-78).
    fan: BTreeMap<BoxId, Vec<PortRef>>,
    /// Every dot on screen (`dots::layout`), redone when a box moves or
    /// the fan changes.
    dots: DotLayout,
    /// Each frame's room round what it carries (left, top, right,
    /// bottom, on screen), so it refits round them live while they move
    /// (NG-127, Sylvain's QA 2026-12-16). Stored with its rectangle index.
    insets: Vec<(usize, [f32; 4])>,
    /// Frames stay where the model has them (NG-127b: while a node is
    /// dragged in or out of a group).
    frames_held: bool,
    /// The box held to the panel (`with_pinned`), by its place in the model.
    pinned: Option<usize>,
    /// An elbow being dragged: its wire, index and page point (NG-184b).
    elbow_drag: Option<(String, usize, [f32; 2])>,
    /// The wire under the pointer, drawn highlighted (Sylvain's QA,
    /// 2026-12-18).
    hovered_wire: Option<String>,
    /// The boxes drawn on top, with the wires that end on them (NG-76b).
    lifted: std::collections::BTreeSet<BoxId>,
}

/// Everything under one point. A click reports all of it (the Schematic
/// selects the wire and the node under one click independently);
/// gestures use `primary()`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Hits {
    pub port: Option<PortRef>,
    /// A stub: at the hit port (ring stubs) or at its tail's end.
    pub stub: Option<String>,
    /// The topmost box.
    pub node: Option<BoxId>,
    /// The nearest wire.
    pub wire: Option<String>,
    /// A frame's port name in its bank (NG-127e), and where it's drawn.
    pub label: Option<LabelHit>,
    /// A frame's bank (NG-127e): the frame, and whether it's its input
    /// bank.
    pub bank: Option<(BoxId, bool)>,
    /// An elbow of `wire` (NG-184b): its index.
    pub elbow: Option<usize>,
    /// Which piece of `wire` is nearest: where a new elbow goes in.
    pub segment: Option<usize>,
}

/// A bank name under the pointer (NG-127e): the half that carries it,
/// its row and the middle it's drawn about, on screen, and its text
/// size, so a field typed over it can sit exactly where it is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LabelHit {
    pub port: PortRef,
    pub row: Rect,
    pub centre: Pos2,
    pub size: f32,
}

/// The one thing a gesture acts on, in order of precedence.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Primary {
    Port(PortRef),
    Stub(String),
    Box(BoxId),
    Wire(String),
    Empty,
}

impl Hits {
    /// Port over stub over box over wire.
    pub(crate) fn primary(&self) -> Primary {
        if let Some(p) = &self.port {
            Primary::Port(p.clone())
        } else if let Some(s) = &self.stub {
            Primary::Stub(s.clone())
        } else if let Some(n) = &self.node {
            Primary::Box(n.clone())
        } else if let Some(w) = &self.wire {
            Primary::Wire(w.clone())
        } else {
            Primary::Empty
        }
    }
}

/// The cubic bezier's distance from `p`: the nearest of the straight
/// pieces between `WIRE_SAMPLES + 1` points along it. Measuring to the
/// pieces, not just the points, keeps a press between two samples of a
/// long wire from missing it.
pub(crate) fn wire_distance(pts: [Pos2; 4], p: Pos2) -> f32 {
    let at = |i: usize| {
        let t = i as f32 / WIRE_SAMPLES as f32;
        let u = 1. - t;
        pts[0].to_vec2() * u * u * u
            + pts[1].to_vec2() * 3. * u * u * t
            + pts[2].to_vec2() * 3. * u * t * t
            + pts[3].to_vec2() * t * t * t
    };
    (0..WIRE_SAMPLES)
        .map(|i| segment_distance(at(i), at(i + 1), p.to_vec2()))
        .fold(f32::MAX, f32::min)
}

/// The cubic bezier's distance from `p` measured to its `WIRE_SAMPLES + 1`
/// sample points only, not the pieces between them: the rig Schematic's
/// wire hover before step 4 (`WirePick::Samples`, G8).
pub(crate) fn wire_distance_to_samples(pts: [Pos2; 4], p: Pos2) -> f32 {
    (0..=WIRE_SAMPLES)
        .map(|i| {
            let t = i as f32 / WIRE_SAMPLES as f32;
            let u = 1. - t;
            let q = pts[0].to_vec2() * u * u * u
                + pts[1].to_vec2() * 3. * u * u * t
                + pts[2].to_vec2() * 3. * u * t * t
                + pts[3].to_vec2() * t * t * t;
            (q - p.to_vec2()).length()
        })
        .fold(f32::MAX, f32::min)
}

/// The distance from `p` to the straight piece from `a` to `b`.
fn segment_distance(a: Vec2, b: Vec2, p: Vec2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    let t = if len2 > 0. {
        ((p - a).dot(ab) / len2).clamp(0., 1.)
    } else {
        0.
    };
    (a + ab * t - p).length()
}

impl<'a> ScreenGeometry<'a> {
    pub(crate) fn new(model: &'a CanvasModel, style: &'a CanvasStyle, t: &Transform) -> Self {
        let rects = model
            .boxes
            .iter()
            .map(|b| t.rect_to_screen(b.page_rect()))
            .collect();
        let mut geo = Self {
            model,
            index: ModelIndex::new(model),
            style,
            t: *t,
            zoom: t.zoom,
            rects,
            fan: BTreeMap::new(),
            dots: DotLayout::default(),
            insets: Vec::new(),
            frames_held: false,
            pinned: None,
            elbow_drag: None,
            hovered_wire: None,
            lifted: Default::default(),
        };
        geo.insets = (0..model.boxes.len())
            .filter_map(|i| {
                let (r, c) = (geo.rects[i], geo.carried_rect(i)?);
                Some((
                    i,
                    [
                        c.left() - r.left(),
                        c.top() - r.top(),
                        r.right() - c.right(),
                        r.bottom() - c.bottom(),
                    ],
                ))
            })
            .collect();
        geo.lay_out_dots();
        geo
    }

    /// Shows the port fan of these boxes (`dots::fan_ports`).
    pub(crate) fn with_fan(mut self, fan: BTreeMap<BoxId, Vec<PortRef>>) -> Self {
        if self.fan != fan {
            self.fan = fan;
            self.lay_out_dots();
        }
        self
    }

    fn lay_out_dots(&mut self) {
        self.dots = dots::layout(&DotInput {
            model: self.model,
            index: &self.index,
            rects: &self.rects,
            zoom: self.zoom,
            orientation: self.style.orientation,
            fan: &self.fan,
        });
    }

    /// Every dot, the boxes' own first, then fan dots.
    pub(crate) fn dots(&self) -> &[Dot] {
        self.dots.all()
    }

    pub(super) fn own_dots(&self, id: &BoxId) -> impl Iterator<Item = &Dot> + '_ {
        self.dots.own_for_box(id)
    }

    /// Whether box `id`'s port fan is up.
    pub(crate) fn fan_up(&self, id: &BoxId) -> bool {
        self.fan.contains_key(id)
    }

    /// Places box `id` with its top-left at the page point `to` instead of
    /// where the model has it: a box being dragged (style `preview_move`).
    #[cfg(test)]
    pub(crate) fn with_moved(self, id: &BoxId, to: [f32; 2]) -> Self {
        self.with_moves([(id, to)])
    }

    pub(super) fn with_moves<'b>(
        mut self,
        moves: impl IntoIterator<Item = (&'b BoxId, [f32; 2])>,
    ) -> Self {
        let mut changed = false;
        for (id, to) in moves {
            let Some(i) = self.index.box_index(id) else {
                continue;
            };
            let [_, _, w, h] = self.model.boxes[i].rect;
            let page = Rect::from_min_size(pos2(to[0], to[1]), vec2(w, h));
            self.rects[i] = self.t.rect_to_screen(page);
            self.fit_frames();
            changed = true;
        }
        if changed {
            self.lay_out_dots();
        }
        self
    }

    /// The same, with box `id` drawn at `size` (`[width, height]`, page
    /// units): a resize in progress or just let go (NG-184c).
    pub(super) fn with_size(mut self, id: &BoxId, size: [f32; 2]) -> Self {
        if let Some(i) = self.index.box_index(id) {
            let min = self.rects[i].min;
            let page = self.t.to_page(min);
            let r = Rect::from_min_size(page, vec2(size[0], size[1]));
            self.rects[i] = self.t.rect_to_screen(r);
        }
        self
    }

    /// The same, with box `id` drawn over the page rectangle `page`, its
    /// ports laid out again along it: the inside port bars held to the
    /// panel (`CanvasInput::pinned`, NG-126).
    fn with_rect(mut self, id: &BoxId, page: Rect) -> Self {
        if let Some(i) = self.index.box_index(id) {
            self.rects[i] = self.t.rect_to_screen(page);
            self.lay_out_dots();
        }
        self
    }

    /// With `pinned`'s box on its screen rectangle, whatever the view
    /// (`CanvasInput::pinned`).
    pub(super) fn with_pinned(mut self, pinned: Option<&(BoxId, Rect)>) -> Self {
        let Some((id, screen)) = pinned else {
            return self;
        };
        self.pinned = self.index.box_index(id);
        let t = self.t;
        let page = Rect::from_min_max(t.to_page(screen.min), t.to_page(screen.max));
        self.with_rect(id, page)
    }

    /// The union of what frame `i` carries on screen, when it's a frame
    /// that carries shown boxes.
    fn carried_rect(&self, i: usize) -> Option<Rect> {
        let b = &self.model.boxes[i];
        if b.display != Display::Frame {
            return None;
        }
        let mut u = Rect::NOTHING;
        for c in self.model.carries.get(&b.id)? {
            if let Some(j) = self
                .index
                .box_index(c)
                .filter(|&j| !self.model.boxes[j].hidden)
            {
                u = u.union(self.rects[j]);
            }
        }
        (u != Rect::NOTHING).then_some(u)
    }

    /// Refits every frame round what it carries, inner frames first (they
    /// come after their outer ones in the model).
    fn fit_frames(&mut self) {
        if self.frames_held {
            return;
        }
        for &(i, inset) in self.insets.iter().rev() {
            let Some(c) = self.carried_rect(i) else {
                continue;
            };
            self.rects[i] = Rect::from_min_max(
                pos2(c.left() - inset[0], c.top() - inset[1]),
                pos2(c.right() + inset[2], c.bottom() + inset[3]),
            );
        }
    }

    /// Keeps frames where the model has them while boxes move (NG-127b).
    pub(crate) fn with_frames_held(mut self, held: bool) -> Self {
        self.frames_held = held;
        self
    }

    pub(crate) fn model(&self) -> &'a CanvasModel {
        self.model
    }

    pub(crate) fn style(&self) -> &'a CanvasStyle {
        self.style
    }

    pub(crate) fn transform(&self) -> Transform {
        self.t
    }

    /// Each box with its rectangle on screen, in drawing order.
    pub(crate) fn boxes(&self) -> impl Iterator<Item = (&'a CanvasBox, Rect)> + '_ {
        self.model.boxes.iter().zip(self.rects.iter().copied())
    }

    /// Each shown wire with its curve pieces: one, or one more than it
    /// has elbows (NG-135c).
    pub(crate) fn wire_curves(&self) -> impl Iterator<Item = (&'a Wire, Vec<[Pos2; 4]>)> + '_ {
        self.model
            .wires
            .iter()
            .filter_map(|w| Some((w, self.path_of(w)?)))
    }

    /// With wire `id`'s elbow `index` drawn at `at` (page units): an
    /// elbow being dragged (NG-184b).
    /// Highlights wire `id` (the one under the pointer).
    pub(super) fn with_hovered_wire(mut self, id: Option<String>) -> Self {
        self.hovered_wire = id;
        self
    }

    /// Draws `lifted` above every other box (NG-76b).
    pub(super) fn with_lifted(mut self, lifted: std::collections::BTreeSet<BoxId>) -> Self {
        self.lifted = lifted;
        self
    }

    /// The boxes drawn above the others.
    pub(super) fn lifted(&self) -> &std::collections::BTreeSet<BoxId> {
        &self.lifted
    }

    /// The wire drawn highlighted.
    pub(crate) fn hovered_wire(&self) -> Option<&str> {
        self.hovered_wire.as_deref()
    }

    pub(super) fn with_elbow(mut self, id: &str, index: usize, at: [f32; 2]) -> Self {
        self.elbow_drag = Some((id.to_owned(), index, at));
        self
    }

    /// A wire's elbows on screen. When both its ends are being moved by
    /// the same amount (a dragged selection), its elbows go with them.
    pub(crate) fn elbow_points(&self, w: &Wire) -> Vec<Pos2> {
        let shift = |id: &BoxId| {
            let i = self.index.box_index(id)?;
            let base = self.t.rect_to_screen(self.model.boxes[i].page_rect());
            Some(self.rects[i].min - base.min)
        };
        let d = match (shift(&w.from.node), shift(&w.to.node)) {
            (Some(a), Some(b)) if (a - b).length() < 0.5 => a,
            _ => Vec2::ZERO,
        };
        w.elbows
            .iter()
            .enumerate()
            .map(|(i, e)| match &self.elbow_drag {
                Some((id, k, at)) if *id == w.id && *k == i => self.t.to_screen(pos2(at[0], at[1])),
                _ => self.t.to_screen(pos2(e[0], e[1])) + d,
            })
            .collect()
    }

    /// A wire's curve pieces: straight out of its ports, and along the
    /// flow through each elbow (NG-135c).
    fn path_of(&self, w: &Wire) -> Option<Vec<[Pos2; 4]>> {
        let from_box = self.box_by_id(&w.from.node).filter(|b| !b.hidden)?;
        let to_box = self.box_by_id(&w.to.node).filter(|b| !b.hidden)?;
        let from = self.end_dot(&w.from, from_box, to_box)?;
        let to = self.end_dot(&w.to, to_box, from_box)?;
        let mut points = vec![from.pos];
        points.extend(self.elbow_points(w));
        points.push(to.pos);
        let (out, into) = match self.style.orientation {
            super::dots::Orientation::Horizontal => (Edge::Right, Edge::Left),
            super::dots::Orientation::Vertical => (Edge::Bottom, Edge::Top),
        };
        let last = points.len() - 2;
        Some(
            points
                .windows(2)
                .enumerate()
                .map(|(k, ab)| {
                    let a_edge = if k == 0 { from.edge } else { out };
                    let b_edge = if k == last { to.edge } else { into };
                    self.curve_between(ab[0], a_edge, ab[1], b_edge)
                })
                .collect(),
        )
    }

    /// The elbow of a shown wire under `p` (NG-184b): the wire and index.
    pub(crate) fn elbow_at(&self, p: Pos2) -> Option<(String, usize)> {
        let radius = self.style.wire_hit.max(ELBOW_HIT);
        self.model
            .wires
            .iter()
            .filter(|w| !w.ignores_pointer && !w.elbows.is_empty())
            .find_map(|w| {
                let i = self
                    .elbow_points(w)
                    .iter()
                    .position(|q| q.distance(p) < radius)?;
                Some((w.id.clone(), i))
            })
    }

    /// A box's rectangle on screen.
    pub(crate) fn rect(&self, id: &BoxId) -> Option<Rect> {
        self.index.box_index(id).map(|i| self.rects[i])
    }

    pub(super) fn box_by_id(&self, id: &BoxId) -> Option<&'a CanvasBox> {
        self.index.box_index(id).map(|i| &self.model.boxes[i])
    }

    /// Where a port sits on screen: on an expanded box, its fixed side at
    /// its row; on a compact one, its first dot, else its fan dot.
    /// `None` when the box or the port is missing, or a compact box's
    /// port has no dot this frame.
    pub(crate) fn port_pos(&self, port: &PortRef) -> Option<Pos2> {
        self.port_dot(port).map(|d| d.pos)
    }

    /// A port's dot: its box's own first, else its fan dot.
    pub(crate) fn port_dot(&self, port: &PortRef) -> Option<&Dot> {
        self.dots.first_for_port(port)
    }

    /// The dot a wire from `port` to box `other` ends on: on a compact
    /// box, the one on the edge facing `other` (NG-77).
    fn end_dot(&self, port: &PortRef, from: &CanvasBox, other: &CanvasBox) -> Option<&Dot> {
        let want = dots::facing(
            port.side,
            from.page_rect().center(),
            other.page_rect().center(),
            self.style.orientation,
        );
        self.dots.wire_end(port, want)
    }

    fn visible(&self, id: &BoxId) -> bool {
        self.box_by_id(id).is_some_and(|b| !b.hidden)
    }

    /// The four control points of a wire's curve from `from` to `to`,
    /// leaving each port horizontally (SC-33).
    pub(crate) fn curve(&self, from: Pos2, to: Pos2) -> [Pos2; 4] {
        self.curve_between(from, Edge::Right, to, Edge::Left)
    }

    /// A wire's curve leaving `from` straight out of `from_edge` and
    /// arriving at `to` straight into `to_edge` (NG-130).
    pub(crate) fn curve_between(
        &self,
        from: Pos2,
        from_edge: Edge,
        to: Pos2,
        to_edge: Edge,
    ) -> [Pos2; 4] {
        let d = to - from;
        let along = |e: Edge| {
            let reach = if e.out().x != 0. {
                d.x.abs()
            } else {
                d.y.abs()
            };
            (reach * 0.5).max(self.style.wire_spread * self.zoom)
        };
        [
            from,
            from + from_edge.out() * along(from_edge),
            to + to_edge.out() * along(to_edge),
            to,
        ]
    }

    /// The curve pieces of the wire `id`, when both ends exist and are
    /// shown (a wire to a hidden box is drawn as a stub instead, NE-07).
    pub(crate) fn wire_curve(&self, id: &str) -> Option<Vec<[Pos2; 4]>> {
        self.path_of(self.model.wires.iter().find(|w| w.id == id)?)
    }

    fn piece_distance(&self, pts: [Pos2; 4], p: Pos2) -> f32 {
        match self.style.wire_pick {
            WirePick::Segments => wire_distance(pts, p),
            WirePick::Samples => wire_distance_to_samples(pts, p),
        }
    }

    /// Which curve piece of wire `id` is nearest `p`: a new elbow there
    /// goes in at this index (NG-184b).
    pub(crate) fn segment_at(&self, id: &str, p: Pos2) -> Option<usize> {
        let pieces = self.wire_curve(id)?;
        (0..pieces.len()).min_by(|a, b| {
            self.piece_distance(pieces[*a], p)
                .total_cmp(&self.piece_distance(pieces[*b], p))
        })
    }

    /// Where a stub is drawn and hit.
    pub(crate) fn stub_pos(&self, at: &PortRef) -> Option<Pos2> {
        let p = self.port_pos(at)?;
        Some(match self.style.stub {
            StubStyle::Ring => p,
            StubStyle::Tail { length } => {
                let dir = match at.side {
                    Side::Input => -1.,
                    Side::Output => 1.,
                };
                p + vec2(dir * length * self.zoom, 0.)
            }
        })
    }

    pub(super) fn stub(&self, at: &PortRef) -> Option<&'a Stub> {
        self.index.stub(at)
    }

    pub(super) fn stub_colour(&self, s: &Stub) -> Option<eframe::egui::Color32> {
        self.index.stub_colour(s)
    }

    /// Everything under `p`.
    pub(crate) fn hits(&self, p: Pos2) -> Hits {
        let port = self.port_at(p);
        let elbow = self.elbow_at(p);
        let wire = self.wire_at(p);
        let segment = wire.as_ref().and_then(|id| self.segment_at(id, p));
        Hits {
            stub: self.stub_at(p, port.as_ref()),
            port,
            node: self.box_at(p),
            wire: elbow.as_ref().map(|(w, _)| w.clone()).or(wire),
            label: self.bank_label_at(p),
            bank: self.bank_at(p),
            elbow: elbow.map(|(_, i)| i),
            segment,
        }
    }

    /// The bank name under `p` (NG-127e), on the topmost frame that has
    /// one there.
    pub(crate) fn bank_label_at(&self, p: Pos2) -> Option<LabelHit> {
        // Names aren't drawn (so can't be hit) when too small to read.
        let paint = &self.style.paint;
        let size = paint
            .label
            .at(self.zoom)
            .filter(|_| self.zoom >= paint.label_min_zoom)?;
        self.model
            .boxes
            .iter()
            .zip(&self.rects)
            .rev()
            .filter(|(b, _)| !b.hidden && b.banks.is_some())
            .flat_map(|(b, r)| super::paint_banks::labels(self, b, *r))
            .find(|l| l.hit.contains(p))
            .map(|l| LabelHit {
                port: l.port,
                row: l.hit,
                centre: l.at,
                size,
            })
    }

    /// The pinned box when `p` is on one of its banks: they cover what
    /// passes behind them, so nothing else there can be pointed at.
    fn covering(&self, p: Pos2) -> Option<usize> {
        self.pinned.filter(|&i| {
            let b = &self.model.boxes[i];
            (0..2).any(|k| {
                super::paint_banks::bank_rect(self, b, self.rects[i], k)
                    .is_some_and(|r| r.contains(p))
            })
        })
    }

    /// The bank under `p` (NG-127e), on the innermost frame that has one
    /// there: the frame, and whether it's the input bank.
    pub(crate) fn bank_at(&self, p: Pos2) -> Option<(BoxId, bool)> {
        self.model
            .boxes
            .iter()
            .zip(&self.rects)
            .rev()
            .filter(|(b, _)| !b.hidden && b.banks.is_some())
            .find_map(|(b, r)| {
                (0..2)
                    .find(|&k| {
                        super::paint_banks::bank_rect(self, b, *r, k).is_some_and(|x| x.contains(p))
                    })
                    .map(|k| (b.id.clone(), k == 0))
            })
    }

    /// The box whose go-in mark (NG-81) is under `p`, when the topmost box
    /// there opens a level.
    pub(crate) fn go_in_at(&self, p: Pos2) -> Option<BoxId> {
        let id = self.box_at(p)?;
        let i = self.index.box_index(&id)?;
        let b = &self.model.boxes[i];
        let mark = if b.display == Display::Frame && b.look.chip_open {
            super::paint_chip::chip_part_rect(b, self.rects[i], self.zoom, ChipPart::Open)
        } else {
            Some(go_in_mark(self.rects[i], b.header_h * self.zoom))
        };
        (b.opens && mark.is_some_and(|m| m.contains(p))).then_some(id)
    }

    /// The topmost shown box containing `p`. A frame counts only by its
    /// title band, or its title chip outside it (the card look): its
    /// inside is canvas, so a box or lasso can start there (Sylvain's QA,
    /// 2026-12-16).
    pub(crate) fn box_at(&self, p: Pos2) -> Option<BoxId> {
        let cover = self.covering(p).map(|i| &self.model.boxes[i].id);
        self.model
            .boxes
            .iter()
            .zip(&self.rects)
            .rev()
            .filter(|(b, _)| cover.is_none_or(|c| *c == b.id))
            .find(|(b, r)| !b.hidden && self.hits_box(b, **r, p))
            .map(|(b, _)| b.id.clone())
    }

    /// Whether `p` is on box `b` drawn at `r` (see [`Self::box_at`]).
    fn hits_box(&self, b: &CanvasBox, r: Rect, p: Pos2) -> bool {
        if b.display != Display::Frame {
            return r.contains(p);
        }
        let band = Rect::from_min_size(r.min, vec2(r.width(), b.header_h * self.zoom));
        let chip = (b.look.lead.is_some() || b.look.chip_open)
            .then(|| super::paint_chip::chip_rect(b, r, self.zoom))
            .flatten();
        band.contains(p) || chip.is_some_and(|c| c.contains(p))
    }

    /// The port of a shown box under `p`, within its side's hit radius:
    /// with `PortPick::Nearest` the nearest (the later one on a tie), with
    /// `PortPick::OutputsFirst` the first output, else the first input,
    /// with `PortPick::LastInReach` the last in box and port order.
    pub(crate) fn port_at(&self, p: Pos2) -> Option<PortRef> {
        self.pick_port(p, |_| true)
    }

    /// The port a wire drawn from `from` and let go at `p` lands on:
    /// `port_at` among the ports that don't ignore drops (D2), so an
    /// output beside an input doesn't hide it. With
    /// `CanvasStyle::drops_other_side`, only ports on the other side
    /// than `from` count (the board, NG-180).
    pub(crate) fn drop_port_at(&self, p: Pos2, from: &PortRef) -> Option<PortRef> {
        let other_side = self.style.drops_other_side;
        self.pick_port(p, |port| {
            !port.drops_ignored && !(other_side && port.side == from.side)
        })
    }

    fn pick_port(&self, p: Pos2, keep: impl Fn(&Port) -> bool) -> Option<PortRef> {
        let near = || self.ports_near(p).filter(|(_, _, port)| keep(port));
        match self.style.port_pick {
            PortPick::Nearest => near()
                .map(|(d, r, _)| (d, r))
                .fold(None, |best: Option<(f32, PortRef)>, (d, r)| match best {
                    Some((bd, _)) if d > bd => best,
                    _ => Some((d, r)),
                })
                .map(|(_, r)| r),
            PortPick::OutputsFirst => {
                let first = |side| near().find(|(_, r, _)| r.side == side);
                first(Side::Output)
                    .or_else(|| first(Side::Input))
                    .map(|(_, r, _)| r)
            }
            PortPick::LastInReach => near().last().map(|(_, r, _)| r),
        }
    }

    /// Every dot of a shown box within its side's hit radius of `p`,
    /// with its distance: the boxes' own dots in box and port order, then
    /// fan dots (which win a `LastInReach` pick over a dot they cover).
    fn ports_near(&self, p: Pos2) -> impl Iterator<Item = (f32, PortRef, &'a Port)> + '_ {
        let cover = self.covering(p).map(|i| &self.model.boxes[i].id);
        let dots = self.dots().iter();
        let dots = dots.filter(move |dot| cover.is_none_or(|c| *c == dot.port.node));
        dots.filter_map(move |dot| {
            let radius = match dot.port.side {
                Side::Input => self.style.input_hit,
                Side::Output => self.style.output_hit,
            }
            .at(self.zoom);
            let d = dot.pos.distance(p);
            if d < radius {
                let port = self
                    .box_by_id(&dot.port.node)?
                    .port(&dot.port.port, dot.port.side)?;
                Some((d, dot.port.clone(), port))
            } else {
                None
            }
        })
    }

    /// A ring belongs to the port that won the hit. A tail has its own target.
    fn stub_at(&self, p: Pos2, port: Option<&PortRef>) -> Option<String> {
        if self.style.stub == StubStyle::Ring {
            let port = port?;
            return self.stub(port).map(|stub| stub.id.clone());
        }
        let radius = self.style.stub_hit.at(self.zoom);
        self.model
            .stubs
            .iter()
            .filter(|s| self.visible(&s.at.node))
            .find(|s| self.stub_pos(&s.at).is_some_and(|q| q.distance(p) < radius))
            .map(|s| s.id.clone())
    }

    /// The nearest wire whose curve passes within the style's distance,
    /// among those that don't ignore the pointer.
    pub(crate) fn wire_at(&self, p: Pos2) -> Option<String> {
        let mut best: Option<(f32, &str)> = None;
        for w in self.model.wires.iter().filter(|w| !w.ignores_pointer) {
            let Some(pieces) = self.path_of(w) else {
                continue;
            };
            let d = pieces
                .iter()
                .map(|pts| self.piece_distance(*pts, p))
                .fold(f32::INFINITY, f32::min);
            if d < self.style.wire_hit && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, &w.id));
            }
        }
        best.map(|(_, id)| id.to_owned())
    }
}

/// How big the go-in mark is next to its header's height (NG-81).
pub(crate) const GO_IN_SHARE: f32 = 0.7;

/// The go-in mark's square at the right end of a box's header (screen
/// rect `r`, header `header_h` points high), NG-81.
pub(crate) fn go_in_mark(r: Rect, header_h: f32) -> Rect {
    let side = header_h * GO_IN_SHARE;
    let centre = pos2(r.right() - header_h / 2., r.top() + header_h / 2.);
    Rect::from_center_size(centre, vec2(side, side))
}
