//! A Material Group "As rendered" on the shared node canvas (NM-15, One
//! Schematic step 2), read only. A Node Material's own graph is
//! `rigging/material_canvas.rs`. Each frame it builds a
//! `CanvasModel` from the stored graph (UIC-244: the graph is drawn from
//! the scene, never a copy), shows it with the graph's own style preset,
//! and turns a click into the selected node whose values the side panel
//! shows. Pan, zoom and fit are the canvas's.
use crate::node_canvas::canvas::{CanvasInput, show_fitting};
use crate::node_canvas::events::CanvasEvent;
use crate::node_canvas::model::{
    BoxId, CanvasBox, CanvasModel, Interaction, Port, PortDrag, PortRef, Side, Wire,
};
use crate::node_canvas::nav::SimpleNav;
use crate::node_canvas::port_icons;
use crate::node_canvas::style::{
    CanvasStyle, HeaderCorners, PanAnchor, SmallText, TextSize, WireWidth,
};
use crate::node_canvas::view::CanvasView;
use crate::node_material_ui::{GraphWindow, layout};
use crate::nodes::material_look;
use crate::theme;
use eframe::egui::{Pos2, Rect, Ui};
use operandi_core::node_graph::{GraphNode, StoredGraph};

/// A node box's width, in page units.
const NODE_W: f32 = 160.;
/// The header band's height, in page units.
const HEADER_H: f32 = 22.;
/// Where the port rows start below a box's top edge, and each row's
/// height, in page units. A port sits in the middle of its row.
const ROWS_TOP: f32 = 28.;
const ROW_H: f32 = 16.;
/// Port dots' radius, in page units (they shrink with the zoom).
const PORT_RADIUS: f32 = 3.;
/// Box corner rounding, in page units.
const CORNER: f32 = 4.;
/// Links' width, in points whatever the zoom.
const WIRE_WIDTH: f32 = 1.5;
/// Titles: 11 page units, held to 6-16 points.
const TITLE: TextSize = TextSize {
    size: 11.,
    min: 6.,
    max: 16.,
    small: SmallText::Clamp,
};
/// Socket names: 10 page units, held to 5-14 points.
const LABEL: TextSize = TextSize {
    size: 10.,
    min: 5.,
    max: 14.,
    small: SmallText::Clamp,
};

/// The read-only graph view: boxes, socket rows and links; drag to pan,
/// scroll or pinch to zoom, click a node to select it.
pub(crate) fn graph_canvas(ui: &mut Ui, g: &StoredGraph, w: &mut GraphWindow) {
    let model = graph_model(g, w.selected);
    let style = graph_style();
    // `zoom` 0 means "not framed yet" (opening another graph resets it).
    let mut view = CanvasView {
        pan: w.pan,
        zoom: w.zoom,
        fitted: w.zoom > 0.,
    };
    let fit = (!view.fitted).then(|| fit_bounds(&model));
    let input = CanvasInput {
        model: &model,
        style: &style,
        nav: &SimpleNav,
        accepts: &|_, _| false,
        tool: None,
        outside_wire: None,
        pinned: None,
    };
    let out = show_fitting(ui, &mut w.canvas, &mut view, &input, fit);
    w.pan = view.pan;
    w.zoom = view.zoom;
    for event in out.events {
        if let CanvasEvent::Clicked(hits) = event {
            w.selected = hits.node.and_then(|id| node_index(&id));
        }
    }
}

/// The page area Fit frames. An empty graph frames the page origin, so
/// the view gets a zoom and pan as it did before the canvas.
fn fit_bounds(model: &CanvasModel) -> Rect {
    let bounds = model.page_bounds(|_| true);
    if bounds.is_negative() {
        Rect::from_min_max(Pos2::ZERO, Pos2::ZERO)
    } else {
        bounds
    }
}

/// A box's id is its node's index in the material.
fn node_index(id: &BoxId) -> Option<usize> {
    id.0.parse().ok()
}

/// The graph as the canvas shows it: a box per node where `layout` puts
/// it, in the material's order (a later node is drawn over an earlier
/// one), and a wire per link whose ends exist.
pub(crate) fn graph_model(g: &StoredGraph, selected: Option<usize>) -> CanvasModel {
    let places = layout(g);
    let boxes = g
        .material
        .nodes
        .iter()
        .zip(&places)
        .enumerate()
        .map(|(i, (n, at))| graph_box(g, i, n, *at, selected == Some(i)))
        .collect();
    CanvasModel {
        interaction: Interaction::ReadOnly,
        boxes,
        wires: graph_wires(g),
        stubs: vec![],
        links: vec![],
        carries: Default::default(),
        fixed_sides: Default::default(),
        moves_alone: Default::default(),
    }
}

fn graph_box(g: &StoredGraph, i: usize, n: &GraphNode, at: Pos2, selected: bool) -> CanvasBox {
    // A MaterialX node renders through the MaterialX translation.
    let supported = operandi_core::node_graph::is_supported(&n.idname)
        || operandi_core::materialx::view::category(&n.idname).is_some();
    let look = material_look::node_look(theme::text(), material_look::graph_family(supported), 1.);
    let ins = sockets_in(n, g);
    let outs = sockets_out(n, g);
    let rows = ins.len().max(outs.len()).max(1);
    let ports = ports(ins, Side::Input).chain(ports(outs, Side::Output));
    CanvasBox {
        display: Default::default(),
        raised: false,
        banks: None,
        resize_min: None,
        value_w: 0.,
        id: BoxId::new(i.to_string()),
        rect: [at.x, at.y, NODE_W, ROWS_TOP + ROW_H * rows as f32],
        ports: ports.collect(),
        hidden: false,
        title: n.name.clone(),
        icon: None,
        header_h: HEADER_H,
        // The card look (plan 3.5, NG-90b): a red stripe on a node the
        // graph can't render.
        look,
        selected,
        movable: false,
        opens: false,
    }
}

/// One port row per socket, named and labelled by it.
fn ports(sockets: Vec<String>, side: Side) -> impl Iterator<Item = Port> {
    sockets.into_iter().enumerate().map(move |(k, name)| Port {
        // A part (NG-270: an extract or combine read back) is indented
        // under its port, as on the board (NG-121).
        label: Some(match operandi_core::nodes::material_parts::split(&name) {
            (_, Some(part)) => format!("    {part}"),
            _ => name.clone(),
        }),
        name,
        side,
        y: ROWS_TOP + ROW_H * (k as f32 + 0.5),
        // The graph's sockets carry no types: plain value dots (NG-110).
        colour: port_icons::ORANGE,
        drag: PortDrag::None,
        ..Port::default()
    })
}

/// The input sockets a node shows: linked ones and those with values.
fn sockets_in(n: &GraphNode, g: &StoredGraph) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in g.material.links.iter().filter(|l| l.to.node() == n.name) {
        if !out.iter().any(|s| s == l.to.key()) {
            out.push(l.to.key().to_string());
        }
    }
    for k in n.inputs.keys() {
        if !out.contains(k) {
            out.push(k.clone());
        }
    }
    under_their_port(out)
}

/// Part rows (`fg.r`) right under their port's row, in part order.
pub(crate) fn under_their_port(sockets: Vec<String>) -> Vec<String> {
    use operandi_core::nodes::material_parts::split;
    let (parts, whole): (Vec<String>, Vec<String>) =
        sockets.into_iter().partition(|s| split(s).1.is_some());
    let mut out = Vec::new();
    for w in &whole {
        out.push(w.clone());
        out.extend(parts.iter().filter(|p| split(p).0 == w).cloned());
    }
    out.extend(
        parts
            .into_iter()
            .filter(|p| !whole.iter().any(|w| split(p).0 == w)),
    );
    out
}

/// The output sockets a node shows: the linked ones.
fn sockets_out(n: &GraphNode, g: &StoredGraph) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in g.material.links.iter().filter(|l| l.from.node() == n.name) {
        if !out.iter().any(|s| s == l.from.key()) {
            out.push(l.from.key().to_string());
        }
    }
    out
}

/// A wire per link, from the first node with each end's name; a link
/// naming a node that isn't there is left out.
fn graph_wires(g: &StoredGraph) -> Vec<Wire> {
    let nodes = &g.material.nodes;
    let index = |name: &str| nodes.iter().position(|n| n.name == name);
    let colour = port_icons::ORANGE;
    g.material
        .links
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            let (a, b) = (index(l.from.node())?, index(l.to.node())?);
            Some(Wire {
                id: i.to_string(),
                from: PortRef::new(a.to_string(), l.from.key(), Side::Output),
                to: PortRef::new(b.to_string(), l.to.key(), Side::Input),
                colour,
                selected: false,
                dashed: false,
                ignores_pointer: false,
                elbows: vec![],
                selected_elbow: None,
            })
        })
        .collect()
}

/// The graph's look and feel on the canvas. Built each frame, since the
/// theme's colours are live (Preferences > Display > Colors).
pub(crate) fn graph_style() -> CanvasStyle {
    let mut style = CanvasStyle {
        // `screen = page * zoom + pan`: the pan includes the panel's place.
        anchor: PanAnchor::Screen,
        // Preserve NM-15 navigation when the drag and zoom share a frame.
        wheel_zoom_after_drag: true,
        ..CanvasStyle::default()
    };
    let p = &mut style.paint;
    // The card look (plan 3.5, NG-90b), with the wires' direction
    // (NG-130a).
    p.background = Some(crate::node_canvas::schematic_look::CANVAS);
    p.card = Some(crate::node_canvas::schematic_look::card());
    p.wire_arrows = true;
    p.wire_width = WireWidth::Fixed(WIRE_WIDTH);
    p.accent = theme::orange();
    p.port_radius = PORT_RADIUS;
    p.port_min = 0.;
    p.label_min_zoom = 0.;
    p.title = TITLE;
    p.label = LABEL;
    p.label_colour = Some(crate::node_canvas::schematic_look::PORT_TEXT);
    p.corner = CORNER;
    p.header_corners = HeaderCorners::Top;
    style
}
