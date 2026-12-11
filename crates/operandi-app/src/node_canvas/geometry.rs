//! Where a frame's boxes, ports, wires and stubs land on screen, and what
//! is under a point. Pure: no egui context, so all of it is unit-tested.
use super::model::{BoxId, CanvasBox, CanvasModel, PortRef, Side, Wire};
use super::style::{CanvasStyle, StubStyle};
use super::view::Transform;
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use std::collections::HashMap;

/// Points sampled along a wire's curve when measuring how far the pointer
/// is from it (the Schematic's wire hover).
const WIRE_SAMPLES: usize = 16;

/// One frame's screen positions, for hit tests now and drawing later.
pub(crate) struct ScreenGeometry<'a> {
    model: &'a CanvasModel,
    style: &'a CanvasStyle,
    t: Transform,
    zoom: f32,
    /// Index-aligned with `model.boxes`.
    rects: Vec<Rect>,
    /// Each box id's index in `model.boxes`: the first box with that id,
    /// as `CanvasModel::index_of` finds it. Built once per frame so that
    /// looking up a wire's or a port's box doesn't scan every box.
    index: HashMap<&'a BoxId, usize>,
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
        let mut index = HashMap::with_capacity(model.boxes.len());
        for (i, b) in model.boxes.iter().enumerate() {
            index.entry(&b.id).or_insert(i);
        }
        Self {
            model,
            style,
            t: *t,
            zoom: t.zoom,
            rects,
            index,
        }
    }

    /// Places box `id` with its top-left at the page point `to` instead of
    /// where the model has it: a box being dragged (style `preview_move`).
    pub(crate) fn with_moved(mut self, id: &BoxId, to: [f32; 2]) -> Self {
        if let Some(i) = self.index_of(id) {
            let [_, _, w, h] = self.model.boxes[i].rect;
            let page = Rect::from_min_size(pos2(to[0], to[1]), vec2(w, h));
            self.rects[i] = self.t.rect_to_screen(page);
        }
        self
    }

    pub(crate) fn model(&self) -> &'a CanvasModel {
        self.model
    }

    /// The index of the first box named `id`, like
    /// `CanvasModel::index_of` but without a scan.
    pub(crate) fn index_of(&self, id: &BoxId) -> Option<usize> {
        self.index.get(id).copied()
    }

    pub(crate) fn transform(&self) -> Transform {
        self.t
    }

    /// Each box with its rectangle on screen, in drawing order.
    pub(crate) fn boxes(&self) -> impl Iterator<Item = (&'a CanvasBox, Rect)> + '_ {
        self.model.boxes.iter().zip(self.rects.iter().copied())
    }

    /// Each shown wire with its curve.
    pub(crate) fn wire_curves(&self) -> impl Iterator<Item = (&'a Wire, [Pos2; 4])> + '_ {
        self.model
            .wires
            .iter()
            .filter_map(|w| Some((w, self.curve_of(w)?)))
    }

    /// A box's rectangle on screen.
    pub(crate) fn rect(&self, id: &BoxId) -> Option<Rect> {
        self.index_of(id).map(|i| self.rects[i])
    }

    /// Where a port sits on screen: its box's left or right edge, its row's
    /// page offset times the zoom below the top. `None` when the box or
    /// the port is missing.
    pub(crate) fn port_pos(&self, port: &PortRef) -> Option<Pos2> {
        let i = self.index_of(&port.node)?;
        let p = self.model.boxes[i].port(&port.port, port.side)?;
        let r = self.rects[i];
        let x = match port.side {
            Side::Input => r.left(),
            Side::Output => r.right(),
        };
        Some(pos2(x, r.top() + p.y * self.zoom))
    }

    fn visible(&self, id: &BoxId) -> bool {
        self.index_of(id)
            .is_some_and(|i| !self.model.boxes[i].hidden)
    }

    /// The four control points of a wire's curve from `from` to `to`,
    /// leaving each port horizontally (SC-33).
    pub(crate) fn curve(&self, from: Pos2, to: Pos2) -> [Pos2; 4] {
        let dx = ((to.x - from.x).abs() * 0.5).max(self.style.wire_spread * self.zoom);
        [from, from + vec2(dx, 0.), to - vec2(dx, 0.), to]
    }

    /// The curve of the wire `id`, when both ends exist and are shown.
    pub(crate) fn wire_curve(&self, id: &str) -> Option<[Pos2; 4]> {
        self.curve_of(self.model.wires.iter().find(|w| w.id == id)?)
    }

    /// A wire's curve, when both ends exist and are shown (a wire to a
    /// hidden box is drawn as a stub instead, NE-07).
    fn curve_of(&self, w: &Wire) -> Option<[Pos2; 4]> {
        if !self.visible(&w.from.node) || !self.visible(&w.to.node) {
            return None;
        }
        Some(self.curve(self.port_pos(&w.from)?, self.port_pos(&w.to)?))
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

    /// Everything under `p`.
    pub(crate) fn hits(&self, p: Pos2) -> Hits {
        let port = self.port_at(p);
        Hits {
            stub: self.stub_at(p, port.as_ref()),
            port,
            node: self.box_at(p),
            wire: self.wire_at(p),
        }
    }

    /// The topmost shown box containing `p`.
    pub(crate) fn box_at(&self, p: Pos2) -> Option<BoxId> {
        self.model
            .boxes
            .iter()
            .zip(&self.rects)
            .rev()
            .find(|(b, r)| !b.hidden && r.contains(p))
            .map(|(b, _)| b.id.clone())
    }

    /// The nearest port of a shown box within its side's hit radius; the
    /// later one on a tie.
    pub(crate) fn port_at(&self, p: Pos2) -> Option<PortRef> {
        let mut best: Option<(f32, PortRef)> = None;
        for b in self.model.boxes.iter().filter(|b| !b.hidden) {
            for port in &b.ports {
                let r = PortRef {
                    node: b.id.clone(),
                    port: port.name.clone(),
                    side: port.side,
                };
                let radius = match port.side {
                    Side::Input => self.style.input_hit,
                    Side::Output => self.style.output_hit,
                }
                .at(self.zoom);
                let Some(at) = self.port_pos(&r) else {
                    continue;
                };
                let d = at.distance(p);
                if d < radius && best.as_ref().is_none_or(|(bd, _)| d <= *bd) {
                    best = Some((d, r));
                }
            }
        }
        best.map(|(_, r)| r)
    }

    /// A ring belongs to the port that won the hit. A tail has its own target.
    fn stub_at(&self, p: Pos2, port: Option<&PortRef>) -> Option<String> {
        if self.style.stub == StubStyle::Ring {
            let port = port?;
            return self
                .model
                .stubs
                .iter()
                .find(|stub| &stub.at == port)
                .map(|stub| stub.id.clone());
        }
        let radius = self.style.stub_hit.at(self.zoom);
        self.model
            .stubs
            .iter()
            .filter(|s| self.visible(&s.at.node))
            .find(|s| self.stub_pos(&s.at).is_some_and(|q| q.distance(p) < radius))
            .map(|s| s.id.clone())
    }

    /// The nearest wire whose curve passes within the style's distance.
    pub(crate) fn wire_at(&self, p: Pos2) -> Option<String> {
        let mut best: Option<(f32, &str)> = None;
        for w in &self.model.wires {
            let Some(pts) = self.curve_of(w) else {
                continue;
            };
            let d = wire_distance(pts, p);
            if d < self.style.wire_hit && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, &w.id));
            }
        }
        best.map(|(_, id)| id.to_owned())
    }
}
