//! Where a frame's boxes, ports, wires and stubs land on screen, and what
//! is under a point. Pure: no egui context, so all of it is unit-tested.
use super::model::{BoxId, CanvasBox, CanvasModel, Port, PortRef, Side, Wire};
use super::style::{CanvasStyle, PortPick, StubStyle, WirePick};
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
    /// Each box id's first index (`CanvasModel::first_indices`), so a
    /// frame's wire and port lookups don't each scan every box.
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
        Self {
            model,
            style,
            t: *t,
            zoom: t.zoom,
            rects,
            index: model.first_indices(),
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

    /// The index of the first box named `id`: `CanvasModel::index_of`
    /// without the scan.
    pub(crate) fn index_of(&self, id: &BoxId) -> Option<usize> {
        self.index.get(id).copied()
    }

    pub(crate) fn model(&self) -> &'a CanvasModel {
        self.model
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

    /// The box whose go-in mark (NG-81) is under `p`, when the topmost box
    /// there opens a level.
    pub(crate) fn go_in_at(&self, p: Pos2) -> Option<BoxId> {
        let id = self.box_at(p)?;
        let i = self.index_of(&id)?;
        let b = &self.model.boxes[i];
        (b.opens && go_in_mark(self.rects[i], b.header_h * self.zoom).contains(p)).then_some(id)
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

    /// The port of a shown box under `p`, within its side's hit radius:
    /// with `PortPick::Nearest` the nearest (the later one on a tie), with
    /// `PortPick::OutputsFirst` the first output, else the first input,
    /// with `PortPick::LastInReach` the last in box and port order.
    pub(crate) fn port_at(&self, p: Pos2) -> Option<PortRef> {
        self.pick_port(p, |_| true)
    }

    /// The port a wire let go at `p` lands on: `port_at` among the ports
    /// that don't ignore drops (D2), so an output beside an input doesn't
    /// hide it.
    pub(crate) fn drop_port_at(&self, p: Pos2) -> Option<PortRef> {
        self.pick_port(p, |port| !port.drops_ignored)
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

    /// Every port of a shown box within its side's hit radius of `p`,
    /// with its distance, in box and port order.
    fn ports_near(&self, p: Pos2) -> impl Iterator<Item = (f32, PortRef, &'a Port)> + '_ {
        let boxes = self.model.boxes.iter().filter(|b| !b.hidden);
        boxes.flat_map(move |b| {
            b.ports.iter().filter_map(move |port| {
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
                let d = self.port_pos(&r)?.distance(p);
                (d < radius).then_some((d, r, port))
            })
        })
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

    /// The nearest wire whose curve passes within the style's distance,
    /// among those that don't ignore the pointer.
    pub(crate) fn wire_at(&self, p: Pos2) -> Option<String> {
        let mut best: Option<(f32, &str)> = None;
        for w in self.model.wires.iter().filter(|w| !w.ignores_pointer) {
            let Some(pts) = self.curve_of(w) else {
                continue;
            };
            let d = match self.style.wire_pick {
                WirePick::Segments => wire_distance(pts, p),
                WirePick::Samples => wire_distance_to_samples(pts, p),
            };
            if d < self.style.wire_hit && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, &w.id));
            }
        }
        best.map(|(_, id)| id.to_owned())
    }
}

/// How big the go-in mark is next to its header's height (NG-81).
const GO_IN_SHARE: f32 = 0.7;

/// The go-in mark's square at the right end of a box's header (screen
/// rect `r`, header `header_h` points high), NG-81.
pub(crate) fn go_in_mark(r: Rect, header_h: f32) -> Rect {
    let side = header_h * GO_IN_SHARE;
    let centre = pos2(r.right() - header_h / 2., r.top() + header_h / 2.);
    Rect::from_center_size(centre, vec2(side, side))
}
