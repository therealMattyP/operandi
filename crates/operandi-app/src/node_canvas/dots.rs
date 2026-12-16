//! Where each port's dot sits on screen (node graph spec NG-75..NG-79).
//!
//! An expanded box keeps one dot per port on its fixed side, at its row.
//! A compact box draws a port only where it has wires, one dot per edge
//! its wires use, on the edge facing the node at the other end (free
//! sides, NG-77): inputs on the upstream edges (left or top), outputs on
//! the downstream ones (right or bottom), so the flow never reads
//! backwards. The port fan (NG-78) adds hollow dots just outside a
//! hovered compact box for every port, wired or not, and while a wire is
//! dragged, for every port that can take it.
//!
//! Sides are chosen from the boxes' places in the model, not where a drag
//! shows them, so a dot never changes side during a drag (NG-79).
use super::model::{BoxId, CanvasBox, CanvasModel, Display, PortRef, Side};
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use std::collections::{BTreeMap, BTreeSet};

/// Which way data flows on a canvas (NG-44, NG-71).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Orientation {
    /// Left to right.
    #[default]
    Horizontal,
    /// Top to bottom.
    Vertical,
}

/// The edge of a box a dot sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    /// The way out of the box through this edge: a wire leaves (or
    /// arrives) along it (NG-130).
    pub(crate) fn out(self) -> Vec2 {
        match self {
            Edge::Left => vec2(-1., 0.),
            Edge::Right => vec2(1., 0.),
            Edge::Top => vec2(0., -1.),
            Edge::Bottom => vec2(0., 1.),
        }
    }

    pub(crate) fn opposite(self) -> Edge {
        match self {
            Edge::Left => Edge::Right,
            Edge::Right => Edge::Left,
            Edge::Top => Edge::Bottom,
            Edge::Bottom => Edge::Top,
        }
    }

    /// The fixed side's edge on an expanded box, and a stub's on a
    /// compact one: inputs upstream, outputs downstream.
    pub(crate) fn default_for(side: Side, o: Orientation) -> Edge {
        match (side, o) {
            (Side::Input, Orientation::Horizontal) => Edge::Left,
            (Side::Input, Orientation::Vertical) => Edge::Top,
            (Side::Output, Orientation::Horizontal) => Edge::Right,
            (Side::Output, Orientation::Vertical) => Edge::Bottom,
        }
    }
}

/// Which boxes show their port fan this frame (NG-78).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Fan {
    #[default]
    None,
    /// The compact box the pointer is over or near.
    Box(BoxId),
    /// A wire is being drawn from this port: every other compact box
    /// shows the ports that can take it, and its own box shows the port.
    Accepting(PortRef),
}

/// One dot on screen.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Dot {
    pub port: PortRef,
    pub pos: Pos2,
    pub edge: Edge,
    /// A port fan dot, drawn hollow outside its box with its name.
    pub fan: bool,
    /// Some wire or stub ends at the port (NG-111: filled, else hollow).
    pub wired: bool,
}

/// Space between a fan dot and its box's edge, in page units (NG-78).
pub(crate) const FAN_GAP: f32 = 14.;
/// Space between fan dots along the edge, in page units: room for a
/// label pill each.
const FAN_STEP: f32 = 20.;
/// The same across a vertical flow, where labels sit side by side.
const FAN_STEP_ACROSS: f32 = 70.;
/// How far the pointer may leave a compact box and keep its fan up, in
/// page units (NG-78, provisional "about 56").
pub(crate) const FAN_REACH: f32 = 56.;
/// NG-79's margin of about 10° around the diagonal: the orientation's
/// side wins until the other way is past 55° (tan 55° ≈ 1.43).
const SIDE_MARGIN_TAN: f32 = 1.43;

/// The edge a port on `side` uses for a wire to a box centred at `to`
/// from its own box centred at `from` (NG-77, NG-79).
pub(crate) fn facing(side: Side, from: Pos2, to: Pos2, o: Orientation) -> Edge {
    let d = to - from;
    let across = match o {
        Orientation::Horizontal => d.y.abs() > d.x.abs() * SIDE_MARGIN_TAN,
        Orientation::Vertical => d.x.abs() <= d.y.abs() * SIDE_MARGIN_TAN,
    };
    match (side, across) {
        (Side::Input, false) => Edge::Left,
        (Side::Input, true) => Edge::Top,
        (Side::Output, false) => Edge::Right,
        (Side::Output, true) => Edge::Bottom,
    }
}

/// What the dot layout reads besides the model.
pub(crate) struct DotInput<'a> {
    pub model: &'a CanvasModel,
    /// Each box on screen, index-aligned with `model.boxes`.
    pub rects: &'a [Rect],
    pub zoom: f32,
    pub orientation: Orientation,
    /// The boxes whose fan is up, with the ports each shows.
    pub fan: &'a BTreeMap<BoxId, Vec<PortRef>>,
}

/// Every dot of every shown box: the boxes' own dots first, then fan
/// dots, so a fan dot wins a hit over the dot it covers.
pub(crate) fn layout(input: &DotInput) -> Vec<Dot> {
    let wired = wired_ports(input.model);
    let mut dots = Vec::new();
    for (i, b) in input.model.boxes.iter().enumerate() {
        if b.hidden {
            continue;
        }
        let r = input.rects[i];
        match b.display {
            Display::Expanded => expanded_dots(b, r, input.zoom, &wired, &mut dots),
            Display::Compact => compact_dots(input, i, &wired, &mut dots),
        }
    }
    for (i, b) in input.model.boxes.iter().enumerate() {
        if let (false, Some(ports)) = (b.hidden, input.fan.get(&b.id)) {
            fan_dots(input, b, input.rects[i], ports, &wired, &mut dots);
        }
    }
    dots
}

/// Ports with a wire or a stub.
fn wired_ports(model: &CanvasModel) -> BTreeSet<PortRef> {
    let wires = model
        .wires
        .iter()
        .flat_map(|w| [w.from.clone(), w.to.clone()]);
    wires
        .chain(model.stubs.iter().map(|s| s.at.clone()))
        .collect()
}

fn expanded_dots(
    b: &CanvasBox,
    r: Rect,
    zoom: f32,
    wired: &BTreeSet<PortRef>,
    dots: &mut Vec<Dot>,
) {
    for port in &b.ports {
        let (x, edge) = match port.side {
            Side::Input => (r.left(), Edge::Left),
            Side::Output => (r.right(), Edge::Right),
        };
        let at = PortRef::new(b.id.0.clone(), port.name.clone(), port.side);
        dots.push(Dot {
            wired: wired.contains(&at),
            port: at,
            pos: pos2(x, r.top() + port.y * zoom),
            edge,
            fan: false,
        });
    }
}

/// The page centre of box `i` as the model has it.
fn page_centre(model: &CanvasModel, i: usize) -> Pos2 {
    model.boxes[i].page_rect().center()
}

/// The edges compact box `i`'s port `at` has wires (or stubs) on.
fn port_edges(input: &DotInput, i: usize, at: &PortRef) -> BTreeSet<Edge> {
    let m = input.model;
    let mut edges = BTreeSet::new();
    for w in &m.wires {
        let other = if &w.from == at {
            &w.to.node
        } else if &w.to == at {
            &w.from.node
        } else {
            continue;
        };
        let edge = match m.index_of(other).filter(|&j| !m.boxes[j].hidden) {
            Some(j) => facing(
                at.side,
                page_centre(m, i),
                page_centre(m, j),
                input.orientation,
            ),
            // A wire to a hidden box shows as a stub on the default edge.
            None => Edge::default_for(at.side, input.orientation),
        };
        edges.insert(edge);
    }
    if m.stubs.iter().any(|s| &s.at == at) {
        edges.insert(Edge::default_for(at.side, input.orientation));
    }
    edges
}

fn compact_dots(input: &DotInput, i: usize, wired: &BTreeSet<PortRef>, dots: &mut Vec<Dot>) {
    let b = &input.model.boxes[i];
    // Per edge, its ports in the port map's order (NG-78, 1).
    let mut per_edge: BTreeMap<Edge, Vec<PortRef>> = BTreeMap::new();
    for port in &b.ports {
        let at = PortRef::new(b.id.0.clone(), port.name.clone(), port.side);
        for edge in port_edges(input, i, &at) {
            per_edge.entry(edge).or_default().push(at.clone());
        }
    }
    let r = input.rects[i];
    for (edge, ports) in per_edge {
        let n = ports.len();
        for (k, at) in ports.into_iter().enumerate() {
            let t = (k + 1) as f32 / (n + 1) as f32;
            let pos = match edge {
                Edge::Left => pos2(r.left(), r.top() + r.height() * t),
                Edge::Right => pos2(r.right(), r.top() + r.height() * t),
                Edge::Top => pos2(r.left() + r.width() * t, r.top()),
                Edge::Bottom => pos2(r.left() + r.width() * t, r.bottom()),
            };
            dots.push(Dot {
                wired: wired.contains(&at),
                port: at,
                pos,
                edge,
                fan: false,
            });
        }
    }
}

/// The fan's hollow dots just outside box `b`: inputs on its upstream
/// edge, outputs on its downstream edge, centred on the box (NG-78, 4).
fn fan_dots(
    input: &DotInput,
    b: &CanvasBox,
    r: Rect,
    ports: &[PortRef],
    wired: &BTreeSet<PortRef>,
    dots: &mut Vec<Dot>,
) {
    let zoom = input.zoom;
    for side in [Side::Input, Side::Output] {
        let list: Vec<&PortRef> = ports.iter().filter(|p| p.side == side).collect();
        let edge = Edge::default_for(side, input.orientation);
        let n = list.len() as f32;
        for (k, at) in list.into_iter().enumerate() {
            let off = k as f32 - (n - 1.) / 2.;
            let gap = FAN_GAP * zoom;
            let pos = match edge {
                Edge::Left => pos2(r.left() - gap, r.center().y + off * FAN_STEP * zoom),
                Edge::Right => pos2(r.right() + gap, r.center().y + off * FAN_STEP * zoom),
                Edge::Top => pos2(r.center().x + off * FAN_STEP_ACROSS * zoom, r.top() - gap),
                Edge::Bottom => pos2(
                    r.center().x + off * FAN_STEP_ACROSS * zoom,
                    r.bottom() + gap,
                ),
            };
            debug_assert_eq!(at.node, b.id);
            dots.push(Dot {
                wired: wired.contains(at),
                port: at.clone(),
                pos,
                edge,
                fan: true,
            });
        }
    }
}

/// The boxes whose fan is up and the ports each shows: a hovered compact
/// box shows all its ports; while a wire is drawn, every other compact
/// box shows the ports `accepts` lets it end on, and the source box shows
/// the source port, so the wire has somewhere to start from.
pub(crate) fn fan_ports(
    model: &CanvasModel,
    fan: &Fan,
    accepts: &dyn Fn(&PortRef, &PortRef) -> bool,
) -> BTreeMap<BoxId, Vec<PortRef>> {
    let mut out = BTreeMap::new();
    let refs = |b: &CanvasBox| -> Vec<PortRef> {
        b.ports
            .iter()
            .map(|p| PortRef::new(b.id.0.clone(), p.name.clone(), p.side))
            .collect()
    };
    let compact = |b: &&CanvasBox| !b.hidden && b.display == Display::Compact;
    match fan {
        Fan::None => {}
        Fan::Box(id) => {
            if let Some(b) = model.boxes.iter().filter(compact).find(|b| &b.id == id) {
                out.insert(b.id.clone(), refs(b));
            }
        }
        Fan::Accepting(from) => {
            for b in model.boxes.iter().filter(compact) {
                let ports: Vec<PortRef> = if b.id == from.node {
                    vec![from.clone()]
                } else {
                    let takes = |p: &PortRef| p.side != from.side && accepts(from, p);
                    refs(b).into_iter().filter(takes).collect()
                };
                if !ports.is_empty() {
                    out.insert(b.id.clone(), ports);
                }
            }
        }
    }
    out
}
