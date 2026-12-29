//! Mesh Stacks unfolded on a rig page (node graph plan 4.9, spec NG-465).
//! A mesh node with a stack carries a ▸ mark beside its go-in mark; ▸
//! runs `operandi.graph.unfold` and the node opens like a group (page
//! 03, NG-127e): **the node's own box becomes a frame** in its place,
//! keeping its key and its ports in the banks, so the rig's wires stay on
//! it, and the stack's nodes are drawn inside. ▾ folds it back.
//!
//! Inside a frame the stack edits as in its own tab: the stack level's
//! boxes and wires join the rig canvas under keys `stk:<item>/<key>`, and
//! every gesture on them is handed to the stack level's own handler
//! (`stack_canvas.rs`, through `stack_frame_events.rs`) with the keys and
//! places taken back to the stack's. The panel keeps a second stack
//! state for this, [`super::schematic_ui::SchematicView::frame`]: the
//! stack being edited on the page.
//!
//! **Mesh ports** (NG-465, *proposed*): a mesh with a stack has a `mesh`
//! output (its Result) and an input for each step field that reads
//! another mesh (`sources`, `driver`), folded or not. A mesh a stack
//! reads, when its node is on the page, is wired from its `mesh` output
//! into that input, so several stacks show together. On a frame, the
//! input's inner dot is wired to the step that reads it, and Result to
//! the `mesh` output's inner dot; the linked mesh isn't drawn inside.

use super::schematic_canvas::RigModel;
use super::stack_canvas::stack_model;
use super::stack_frame_flow::FrameFlow;
use crate::node_canvas::model::{
    Banks, BoxId, BoxLook, CanvasBox, CanvasModel, Display, Port, PortRef, Side, Wire,
};
use crate::node_canvas::paint_card;
use crate::node_canvas::paint_chip::{CHIP_ROOM, ChipPart, chip_part_rect};
use crate::node_canvas::view::Transform;
use crate::*;
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use operandi_core::nodes::graph_model::PortType;
use operandi_core::rig_schematic::Node;
use operandi_core::rigging::graph_group_arrange::{
    BANK_GAP, BANK_MIN, BANK_PAD, BANK_ROW, CHAR_W, MARGIN, PORT_STEP,
};
use operandi_core::rigging::node_rows;
use operandi_core::rigging::schematic_pages::PageId;
use operandi_core::rigging::schematic_unfold;
use operandi_core::schematic_layout::{self, Metrics};
use operandi_core::stack_level::{self, StackGraph};
use std::collections::{BTreeMap, BTreeSet};

/// The key prefix of a box or wire drawn in a frame: `stk:<item>/<key>`.
const INNER: &str = "stk:";
/// The frame's padding round the stack (NG-212h): along the flow the gap
/// between two columns, across it the safe zone, in page units.
pub(super) const PAD_ALONG: f32 = 64.;
pub(super) const PAD_ACROSS: f32 = 24.;
/// The ▸ mark's text size, in points at 100% (mockup `.hd .k`: 10 px,
/// orange, after the name).
const MARK_SIZE: f32 = 10.;
/// An average character's width in the mark's text, as a share of its
/// size (generous, so the title never runs under the mark).
const MARK_CHAR: f32 = 0.55;
/// The gap kept between the title and the mark, in page units (mockup
/// `.hd`: `gap: 6px`).
const MARK_GAP: f32 = 6.;
/// The fold mark before a frame's icon in its title chip (mockup `.ft`).
const FOLD_MARK: char = '▾';
/// A mesh node's `mesh` output port, and the prefix of its field inputs
/// (`in:<step>.<field>`), named as group frames name their bank ports.
pub(super) const MESH_OUT: &str = "out:mesh";
const FIELD_IN: &str = "in:";

/// One frame shown this frame.
#[derive(Clone)]
pub(crate) struct Frame {
    pub(crate) item: u64,
    /// Stack page point + `offset` = rig page point.
    pub(crate) offset: Vec2,
    /// The frame's rect on the rig page.
    pub(crate) rect: Rect,
    pub(crate) graph: StackGraph,
    /// How the page lays the stack out (along its flow, compact or not).
    pub(crate) flow: FrameFlow,
    /// The names in its two banks, upstream then downstream: what its
    /// size in another flow needs.
    pub(crate) names: [Vec<String>; 2],
    /// Each node it holds (stack key) and its rect on the rig page.
    pub(crate) inner: Vec<(String, Rect)>,
    /// The room across the flow its banks need.
    pub(crate) bank_room: f32,
}

/// A frame held while one of its nodes is dragged (Sylvain's QA,
/// 2026-12-21: "it should act like the groups, resizing in every
/// direction"): its stack-to-page offset, its content's top-left and size
/// and its own rect's top-left on the rig page when the drag began.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FrameHeld {
    pub(crate) item: u64,
    pub(crate) offset: Vec2,
    pub(crate) min: Pos2,
    pub(crate) size: Vec2,
    pub(crate) rect_min: Pos2,
}

impl Frame {
    /// The frame held as it stands: its offset and content's corner.
    pub(crate) fn held(&self) -> FrameHeld {
        let content = self
            .inner
            .iter()
            .fold(Rect::NOTHING, |r, (_, b)| r.union(*b));
        FrameHeld {
            item: self.item,
            offset: self.offset,
            min: content.min,
            size: content.size(),
            rect_min: self.rect.min,
        }
    }

    /// How far content of `size` sits from the frame's edge across the
    /// flow (`frame_geometry`): more than the padding while the banks need
    /// more room than the content.
    pub(super) fn lead(&self, size: Vec2) -> Vec2 {
        if self.flow.vertical {
            vec2(lead_across(size.x, self.bank_room), 0.)
        } else {
            vec2(0., lead_across(size.y, self.bank_room))
        }
    }

    /// A rig page point as a point on the stack's own page.
    pub(crate) fn to_stack(&self, p: Pos2) -> Pos2 {
        self.flow.turn(p - self.offset)
    }
}

/// `stk:<item>/<key>`.
pub(super) fn inner_key(item: u64, key: &str) -> String {
    format!("{INNER}{item}/{key}")
}

/// The stack and its own key of a key drawn in a frame.
pub(super) fn split(key: &str) -> Option<(u64, &str)> {
    let (item, rest) = key.strip_prefix(INNER)?.split_once('/')?;
    Some((item.parse().ok()?, rest))
}

/// Whether a key is drawn inside a frame (a stack's box or wire).
pub(super) fn in_frame(key: &str) -> bool {
    split(key).is_some()
}

/// The mesh item of a rig node key.
pub(super) fn item_of(key: &str) -> Option<u64> {
    key.strip_prefix("item:")?.parse().ok()
}

/// The stack whose frame box (its mesh node, `item:<id>`) this is.
pub(super) fn frame_of(frames: &[Frame], key: &str) -> Option<u64> {
    let id = item_of(key)?;
    frames.iter().any(|f| f.item == id).then_some(id)
}

/// The stack a box or wire key belongs to: a frame's own box or a key in
/// it.
pub(super) fn owner(frames: &[Frame], key: &str) -> Option<u64> {
    split(key).map(|(i, _)| i).or_else(|| frame_of(frames, key))
}

/// The field input port of step `step`'s field `field`.
pub(super) fn field_port(step: &str, field: &str) -> String {
    format!("{FIELD_IN}{step}.{field}")
}

/// A field input's step and field.
pub(super) fn field_of(port: &str) -> Option<(&str, &str)> {
    // A step value's bank port (`in:op5.count`) isn't a mesh field.
    if value_of(port).is_some() {
        return None;
    }
    port.strip_prefix(FIELD_IN)?.rsplit_once('.')
}

/// Whether `p` is the outside end of a mesh port: a node's `mesh` output
/// or a field input, where rig wires end.
pub(super) fn outer_mesh(p: &PortRef) -> bool {
    item_of(&p.node.0).is_some()
        && match p.side {
            Side::Output => p.port == MESH_OUT,
            Side::Input => field_of(&p.port).is_some(),
        }
}

/// Whether `p` is the inside end of a frame's mesh or value port (wired
/// by the frame itself, nothing to drag).
pub(super) fn inner_mesh(p: &PortRef) -> bool {
    item_of(&p.node.0).is_some()
        && match p.side {
            Side::Input => p.port == MESH_OUT || value_of(&p.port) == Some(false),
            Side::Output => field_of(&p.port).is_some() || value_of(&p.port) == Some(true),
        }
}

/// A frame's step value port (NG-288c): `in:op5.count` for a value the
/// rig drives, `out:op5.count` for one that drives the rig. True for the
/// upstream (`in:`) bank.
pub(super) fn value_of(port: &str) -> Option<bool> {
    let (upstream, channel) = match port.split_once(':')? {
        ("in", c) => (true, c),
        ("out", c) => (false, c),
        _ => return None,
    };
    operandi_core::stack_values::split(channel).map(|_| upstream)
}

/// The frame port name of mesh node channel `channel` on side `side`,
/// when it's a step's value (the rig's wires end there).
pub(super) fn value_port(channel: &str, side: Side) -> Option<String> {
    operandi_core::stack_values::split(channel)?;
    Some(match side {
        Side::Input => format!("in:{channel}"),
        Side::Output => format!("out:{channel}"),
    })
}

/// An event as the rig reads it: a frame's value port by its channel
/// name (the frame renames the mesh node's ports, the rig's wires don't
/// know it).
pub(super) fn rig_event(
    event: &crate::node_canvas::events::CanvasEvent,
) -> crate::node_canvas::events::CanvasEvent {
    use crate::node_canvas::events::{CanvasEvent, WireDrop};
    let back = |p: &PortRef| {
        let mut p = p.clone();
        if item_of(&p.node.0).is_some() {
            p.port = rig_port(&p.port).to_owned();
        }
        p
    };
    match event {
        CanvasEvent::WireDropped { from, lifted, drop } => CanvasEvent::WireDropped {
            from: back(from),
            lifted: lifted.as_ref().map(back),
            drop: match drop {
                WireDrop::Compatible { to } => WireDrop::Compatible { to: back(to) },
                WireDrop::Incompatible { to } => WireDrop::Incompatible { to: back(to) },
                other => other.clone(),
            },
        },
        CanvasEvent::RemovePort(p) => CanvasEvent::RemovePort(back(p)),
        other => other.clone(),
    }
}

/// A frame port's rig name: `in:op5.count` is the mesh node's `op5.count`.
pub(super) fn rig_port(port: &str) -> &str {
    match value_of(port) {
        Some(_) => port.split_once(':').map_or(port, |(_, c)| c),
        None => port,
    }
}

/// Each step's fields that read another mesh, in chain order: `(step,
/// field)`.
pub(super) fn mesh_fields(g: &StackGraph) -> Vec<(String, String)> {
    g.nodes
        .iter()
        .filter(|n| n.role == "step")
        .flat_map(|n| {
            n.inputs
                .iter()
                .filter(|p| {
                    p.name != stack_level::MESH && matches!(p.ty, PortType::Mesh | PortType::Curve)
                })
                .map(|p| (n.key.clone(), p.name.clone()))
        })
        .collect()
}

/// The linked meshes a stack reads: `(item, step, field)`.
fn mesh_links(g: &StackGraph) -> Vec<(u64, String, String)> {
    g.wires
        .iter()
        .filter_map(|w| {
            // Only what reads the item's mesh or curve: a value wire from
            // its channels is a rig link, drawn by the rig (NG-288b).
            if operandi_core::stack_values::split(&w.to_port).is_some()
                || !matches!(w.from_port.as_str(), stack_level::MESH | stack_level::CURVE)
            {
                return None;
            }
            let from = g.node(&w.from).filter(|n| n.role == "item")?;
            Some((item_of(&from.key)?, w.to.clone(), w.to_port.clone()))
        })
        .collect()
}

/// Whether a box is a frame of this module (an unfolded mesh node).
fn is_frame(b: &CanvasBox) -> bool {
    b.display == Display::Frame && item_of(&b.id.0).is_some()
}

/// The mark's text: `▸ 3 steps` on a folded mesh node (NG-465), `▾` on
/// a frame.
pub(super) fn mark_text(b: &CanvasBox, steps: &BTreeMap<String, usize>) -> String {
    if is_frame(b) {
        return FOLD_MARK.into();
    }
    // ▸ itself leads the header, before the icon (NG-90b).
    steps_text(steps.get(&b.id.0).copied().unwrap_or(0))
}

/// The mark's text for a stack of `steps` steps.
fn steps_text(steps: usize) -> String {
    match steps {
        0 => "stack".into(),
        1 => "1 step".into(),
        n => format!("{n} steps"),
    }
}

/// The room a node carrying a folded stack of `steps` steps takes past
/// its icon and name, in page units: its ▸ lead, its `N steps` mark and
/// its go-in square (NG-90b, NG-465, NG-75a).
fn stack_node_room(steps: usize) -> f32 {
    paint_card::NODE_LEAD_ROOM + mark_room(&steps_text(steps)) + Metrics::default().head_h
}

/// A rig node's compact `[width, height]` (NG-75, NG-75a): the core size
/// (whole name after its icon, ports), and for an item carrying a Mesh
/// Stack the room its ▸, step count and go-in square take too. Drawing
/// and Arrange (` sizes:`) both use it, so Arrange makes room for what
/// is drawn.
pub(crate) fn rig_compact_size(scene: &Scene, n: &Node, vertical: bool) -> [f32; 2] {
    let mut size = schematic_layout::compact_size(n, vertical);
    size[0] = size[0].max(stack_name_width(scene, n));
    size
}

/// A rig node's expanded `[width, height]` (NG-75a): the usual width,
/// wider for its whole name and, carrying a Mesh Stack, its ▸, step count
/// and go-in square.
pub(crate) fn rig_expanded_size(scene: &Scene, n: &Node, m: &Metrics) -> [f32; 2] {
    let mut size = schematic_layout::expanded_size(n, m);
    size[0] = size[0].max(stack_name_width(scene, n));
    size
}

/// The width an item carrying a Mesh Stack needs for its icon, whole name
/// and stack marks; 0 for any other node.
fn stack_name_width(scene: &Scene, n: &Node) -> f32 {
    let steps = (!n.piece)
        .then(|| scene.item(n.id))
        .flatten()
        .and_then(|i| i.mesh_stack.as_ref())
        .map_or(0, |s| s.ops.len());
    if steps == 0 {
        return 0.;
    }
    schematic_layout::name_room(&n.label, true) + stack_node_room(steps)
}

/// The ▸ mark's width at 100%, in page units, as `text` reads.
fn mark_width(text: &str) -> f32 {
    text.chars().count() as f32 * MARK_SIZE * MARK_CHAR
}

/// The room a folded node keeps for its ▸ mark at its header's right
/// end (`BoxLook::end_room`), in page units: the title stops before it.
pub(super) fn mark_room(text: &str) -> f32 {
    mark_width(text) + MARK_GAP
}

/// The ▸ mark on a mesh node's header (screen rect `r`), ending left of
/// its go-in mark, as wide as `text` reads; a frame's ▾ is the lead of
/// its title chip, drawn by the canvas.
pub(super) fn mark_rect(b: &CanvasBox, r: Rect, zoom: f32, text: &str) -> Rect {
    if is_frame(b) {
        return chip_part_rect(b, r, zoom, ChipPart::Lead).unwrap_or(Rect::NOTHING);
    }
    let header = (b.header_h * zoom).min(r.height());
    let go_in = crate::node_canvas::geometry::go_in_mark(r, header);
    let w = (mark_width(text) * zoom).max(header * 0.8);
    let right = go_in.left() - header * 0.2;
    let mid = go_in.center().y;
    Rect::from_min_max(
        pos2(right - w, mid - header * 0.4),
        pos2(right, mid + header * 0.4),
    )
}

/// Draws `▸ 3 steps` on a mesh node that can unfold, small and orange at
/// its header's right (mockup `.hd .k`). A frame's ▾ is drawn
/// by the canvas in its title chip (`BoxLook::lead`).
pub(super) fn paint_mark(
    f: &crate::node_canvas::canvas::BoxFrame,
    steps: &BTreeMap<String, usize>,
) {
    let b = f.canvas_box;
    if !b.opens || item_of(&b.id.0).is_none() || is_frame(b) {
        return;
    }
    let zoom = f.transform.zoom;
    let text = mark_text(b, steps);
    f.painter.text(
        mark_rect(b, f.rect, zoom, &text).right_center(),
        egui::Align2::RIGHT_CENTER,
        text,
        egui::FontId::proportional(MARK_SIZE * zoom),
        crate::node_canvas::schematic_look::MARK,
    );
}

/// Gives folded mesh node `b` room for its ▸ mark: its title stops
/// before the mark, and in a left-to-right flow the node widens to hold
/// its icon, whole title and mark side by side (Sylvain's QA, 2026-12-21:
/// the mark ran over the name). In a downward flow an expanded node is
/// already wide; a compact one is sized for its whole name
/// (`rig_compact_size`, NG-75a) and checked by `fit_titles`.
fn fold_mark_room(ui: &Ui, b: &mut CanvasBox, text: &str, vertical: bool, title_size: f32) {
    b.look.end_room = mark_room(text);
    if vertical {
        return;
    }
    let font = egui::FontId::proportional(title_size);
    let title_w = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(b.title.clone(), font, egui::Color32::WHITE))
        .size()
        .x;
    b.rect[2] = b.rect[2].max(paint_card::card_width(b, title_w));
}

/// The mesh node or frame whose ▸ / ▾ mark is at screen point `at`.
pub(super) fn on_mark(
    built: &RigModel,
    steps: &BTreeMap<String, usize>,
    node: &BoxId,
    t: Transform,
    at: Pos2,
) -> Option<String> {
    let b = built.model.boxes.iter().find(|b| &b.id == node)?;
    if !b.opens || item_of(&b.id.0).is_none() {
        return None;
    }
    let r = t.rect_to_screen(b.page_rect());
    // The steps text and the ▸ before the icon both unfold it.
    let header = crate::node_canvas::paint_card::header_rect(b, r, t.zoom);
    let lead = !is_frame(b)
        && crate::node_canvas::paint_card::node_lead_rect(header, t.zoom)
            .expand(2.)
            .contains(at);
    (lead || mark_rect(b, r, t.zoom, &mark_text(b, steps)).contains(at)).then(|| b.id.0.clone())
}

/// The item whose frame's go-in mark (in its title chip) is at screen
/// point `at`: it opens the stack in its own tab (mockup `.fo`).
pub(super) fn on_open(built: &RigModel, node: &BoxId, t: Transform, at: Pos2) -> Option<u64> {
    let b = built.model.boxes.iter().find(|b| &b.id == node)?;
    if !is_frame(b) {
        return None;
    }
    let r = t.rect_to_screen(b.page_rect());
    chip_part_rect(b, r, t.zoom, ChipPart::Open)?
        .contains(at)
        .then(|| item_of(&b.id.0))
        .flatten()
}

/// A mesh port, in a mesh's colour and shape.
pub(super) fn mesh_port(name: &str, side: Side, y: f32, label: Option<&str>) -> Port {
    let (colour, shape) = crate::node_canvas::port_icons::card_look(&PortType::Mesh);
    Port {
        shape,
        name: name.into(),
        side,
        y,
        label: label.map(Into::into),
        colour,
        declared: true,
        ..Port::default()
    }
}

/// An expanded node's rows once its mesh ports are in: the mesh first, a
/// channel in and out on one row (NG-90), the box as tall and wide as
/// they need.
fn lay_rows(b: &mut CanvasBox) {
    if b.display != Display::Expanded {
        return;
    }
    let m = Metrics::default();
    // A mesh item's node has no detail line under its header.
    let head = b.header_h;
    let list = |side: Side| -> Vec<String> {
        let ports = b.ports.iter().filter(|p| p.side == side && !p.button);
        ports.map(|p| p.name.clone()).collect()
    };
    let (ins, outs) = (list(Side::Input), list(Side::Output));
    let rows = node_rows::port_rows(&ins, &outs);
    let label = |side: Side| {
        let ports = b.ports.iter().filter(move |p| p.side == side && !p.button);
        ports.map(|p| p.label.as_deref().unwrap_or(&p.name))
    };
    let columns = node_rows::columns(label(Side::Input), b.value_w, label(Side::Output));
    b.rect[2] = b.rect[2].max(node_rows::body_width(columns));
    b.rect[3] = head + rows.len().max(1) as f32 * m.row_h + 6.;
    let mut at = [0, 0];
    for p in b.ports.iter_mut().filter(|p| !p.button) {
        let output = p.side == Side::Output;
        let i = &mut at[usize::from(output)];
        if let Some(row) = node_rows::row_of(&rows, *i, output) {
            p.y = head + (row as f32 + 0.5) * m.row_h;
        }
        *i += 1;
    }
}

/// Adds a mesh port to a folded node (`lay_rows` then gives an expanded
/// node's ports their rows).
fn add_node_port(b: &mut CanvasBox, name: &str, side: Side, label: &str) {
    if b.port(name, side).is_some() {
        return;
    }
    let y = b.header_h / 2.;
    b.ports.push(mesh_port(name, side, y, Some(label)));
}

fn widest(names: &[String]) -> f32 {
    names
        .iter()
        .map(|n| n.chars().count() as f32 * CHAR_W)
        .fold(0., f32::max)
}

/// A bank's depth (NG-127e, as group frames): the widest name with a dot
/// each side, a row in a downward flow, the least depth when empty.
fn bank_depth(names: &[String], vertical: bool) -> f32 {
    match (names.is_empty(), vertical) {
        (true, _) => BANK_MIN,
        (false, false) => widest(names) + 2. * BANK_PAD,
        (false, true) => BANK_ROW,
    }
}

/// Whether a frame port sits in the upstream bank.
pub(super) fn upstream(p: &Port) -> bool {
    if p.name == MESH_OUT {
        false
    } else if field_of(&p.name).is_some() {
        true
    } else if let Some(up) = value_of(&p.name) {
        up
    } else {
        p.side == Side::Input
    }
}

/// The names in a frame's two banks, upstream then downstream.
fn bank_names(b: &CanvasBox) -> [Vec<String>; 2] {
    let mut out = [vec![], vec![]];
    for p in b.ports.iter().filter(|p| !p.button) {
        let name = p.label.clone().unwrap_or_else(|| p.name.clone());
        let list = &mut out[usize::from(!upstream(p))];
        if !list.contains(&name) {
            list.push(name);
        }
    }
    out
}

/// The room across the flow a frame's banks need, its busiest one's.
fn bank_room(banks: &Banks, busiest: usize) -> f32 {
    busiest as f32 * banks.step + 2. * MARGIN
}

/// Where content `size` long across the flow starts from the frame's edge:
/// after the padding, or centred when the banks need more `room`.
fn lead_across(size: f32, room: f32) -> f32 {
    ((size + 2. * PAD_ACROSS).max(room) - size) / 2.
}

/// A frame's rect (its top-left at `corner`) round content of `size`,
/// and where the content's top-left goes: the banks along the flow, the
/// padding round the content, the content centred across when a bank
/// needs more room (NG-465, NG-212h).
pub(super) fn frame_geometry(
    corner: Pos2,
    size: Vec2,
    banks: &Banks,
    busiest: usize,
    vertical: bool,
) -> (Rect, Pos2) {
    let [din, dout] = banks.depth;
    let need = bank_room(banks, busiest);
    let corner = corner + chip_offset(vertical);
    if vertical {
        let w = (size.x + 2. * PAD_ACROSS).max(need);
        let h = din + PAD_ALONG + size.y + PAD_ALONG + dout;
        let rect = Rect::from_min_size(corner, vec2(w, h));
        (
            rect,
            corner + vec2(lead_across(size.x, need), din + PAD_ALONG),
        )
    } else {
        let w = din + PAD_ALONG + size.x + PAD_ALONG + dout;
        let h = (size.y + 2. * PAD_ACROSS).max(need);
        let rect = Rect::from_min_size(corner, vec2(w, h));
        (
            rect,
            corner + vec2(din + PAD_ALONG, lead_across(size.y, need)),
        )
    }
}

/// How far a frame sits from its mesh node's corner: its title chip's
/// room above it, or left of it when the page flows down (mockup
/// `PILLR`). The chip stays at the node's corner, and the frame with it
/// goes as one block in Arrange and the pushes.
pub(super) fn chip_offset(vertical: bool) -> Vec2 {
    if vertical {
        vec2(CHIP_ROOM, 0.)
    } else {
        vec2(0., CHIP_ROOM)
    }
}

/// Turns a mesh node's box into its frame: the card look's dashed frame
/// with ▾ leading its title chip (mockup `.frame`), the node's ports in
/// the banks and its mesh ports in two halves (the outside one for rig
/// wires, the inside one wired to the stack). No title band: its title
/// chip, outside it, is the frame's hit area.
fn into_frame(b: &mut CanvasBox, title: String, fields: &[(String, String)]) {
    b.display = Display::Frame;
    b.header_h = 0.;
    b.title = title;
    b.raised = false;
    b.look = BoxLook {
        lead: Some(FOLD_MARK),
        chip_open: true,
        ..crate::node_canvas::schematic_look::frame_look(b.look.text)
    };
    frame_ports(b, fields);
}

/// The names a mesh node's frame shows in its banks (upstream,
/// downstream), with the stack `g` it holds.
pub(super) fn frame_names(b: &CanvasBox, g: &StackGraph) -> [Vec<String>; 2] {
    let mut b = b.clone();
    frame_ports(&mut b, &mesh_fields(g));
    bank_names(&b)
}

/// A frame's ports: the node's own, and its mesh ports in two halves (the
/// outside one for rig wires, the inside one wired to the stack).
pub(super) fn frame_ports(b: &mut CanvasBox, fields: &[(String, String)]) {
    // The frame places its ports itself (centred on their edge).
    b.ports
        .retain(|p| p.name != MESH_OUT && field_of(&p.name).is_none());
    for p in &mut b.ports {
        p.y = 0.;
    }
    // A step value the rig drives (or that drives it) comes in (or goes
    // out) through the bank too: both halves, the inner one wired to the
    // step (NG-288c, Sylvain's QA, 2026-12-25).
    let mut halves = Vec::new();
    for p in &mut b.ports {
        if p.button {
            continue;
        }
        if let Some(name) = value_port(&p.name, p.side) {
            p.name = name;
            halves.push(Port {
                side: p.side.other(),
                removable: false,
                ..p.clone()
            });
        }
    }
    b.ports.extend(halves);
    for (step, field) in fields {
        let name = field_port(step, field);
        b.ports.push(mesh_port(&name, Side::Input, 0., None));
        b.ports
            .push(mesh_port(&name, Side::Output, 0., Some(field.as_str())));
    }
    b.ports.push(mesh_port(MESH_OUT, Side::Output, 0., None));
    b.ports.push(mesh_port(
        MESH_OUT,
        Side::Input,
        0.,
        Some(stack_level::MESH),
    ));
}

/// The frame's banks for its ports, and the busier bank's port count.
fn frame_banks(b: &CanvasBox, vertical: bool) -> (Banks, usize) {
    frame_banks_for(&bank_names(b), vertical)
}

/// A frame's banks for bank names `names` (upstream, downstream), and how
/// many ports its busier bank holds.
pub(super) fn frame_banks_for(names: &[Vec<String>; 2], vertical: bool) -> (Banks, usize) {
    let [ins, outs] = names;
    let step = if vertical {
        widest(ins).max(widest(outs)) + BANK_GAP
    } else {
        PORT_STEP
    };
    let banks = Banks {
        depth: [bank_depth(ins, vertical), bank_depth(outs, vertical)],
        step,
    };
    (banks, ins.len().max(outs.len()))
}

/// The stack's boxes and wires inside the frame of `item`: keys made
/// `stk:<item>/<key>`, moved by `offset`; the linked meshes left out
/// (they come in through the bank), the bank's inner dots wired to the
/// steps that read them and Result to the `mesh` output.
fn inner_model(
    item: u64,
    g: &StackGraph,
    mut model: CanvasModel,
    offset: Vec2,
    values: &[(String, bool)],
) -> (Vec<CanvasBox>, Vec<Wire>) {
    let linked: BTreeSet<&str> = g
        .nodes
        .iter()
        .filter(|n| n.role == "item")
        .map(|n| n.key.as_str())
        .collect();
    let result = g.nodes.iter().find(|n| n.role == "result").map(|n| &n.key);
    model.boxes.retain(|b| !linked.contains(b.id.0.as_str()));
    model
        .wires
        .retain(|w| !linked.contains(w.from.node.0.as_str()));
    let boxes = model
        .boxes
        .into_iter()
        .map(|mut b| {
            if Some(&b.id.0) == result && b.port(stack_level::MESH, Side::Output).is_none() {
                let y = b.header_h / 2.;
                b.ports
                    .push(mesh_port(stack_level::MESH, Side::Output, y, None));
            }
            b.id = BoxId::new(inner_key(item, &b.id.0));
            b.rect[0] += offset.x;
            b.rect[1] += offset.y;
            b
        })
        .collect();
    let mut wires: Vec<Wire> = model
        .wires
        .into_iter()
        .map(|mut w| {
            w.id = inner_key(item, &w.id);
            w.from.node = BoxId::new(inner_key(item, &w.from.node.0));
            w.to.node = BoxId::new(inner_key(item, &w.to.node.0));
            for p in &mut w.elbows {
                *p = [p[0] + offset.x, p[1] + offset.y];
            }
            w
        })
        .collect();
    let frame = stack_level::item_key(item);
    let colour = crate::node_canvas::port_icons::card_colour(&PortType::Mesh);
    for (step, field) in mesh_fields(g) {
        wires.push(Wire {
            id: inner_key(item, &format!("bank/{step}.{field}")),
            from: PortRef::new(&frame, field_port(&step, &field), Side::Output),
            to: PortRef::new(inner_key(item, &step), &field, Side::Input),
            colour,
            ignores_pointer: true,
            ..Wire::default()
        });
    }
    let value = crate::node_canvas::port_icons::card_colour(&PortType::Number);
    for (name, upstream) in values {
        let Some((op, key)) = operandi_core::stack_values::split(rig_port(name)) else {
            continue;
        };
        let step = PortRef::new(
            inner_key(item, &stack_level::op_key(op)),
            key,
            if *upstream { Side::Input } else { Side::Output },
        );
        let bank = PortRef::new(
            &frame,
            name,
            if *upstream { Side::Output } else { Side::Input },
        );
        let (from, to) = if *upstream {
            (bank, step)
        } else {
            (step, bank)
        };
        // Picked, deleted and cut as the step's value port (Sylvain's QA).
        wires.push(Wire {
            id: inner_key(item, &format!("bank/{name}")),
            from,
            to,
            colour: value,
            ..Wire::default()
        });
    }
    if let Some(result) = result {
        wires.push(Wire {
            id: inner_key(item, "bank/result"),
            from: PortRef::new(inner_key(item, result), stack_level::MESH, Side::Output),
            to: PortRef::new(&frame, MESH_OUT, Side::Input),
            colour,
            ignores_pointer: true,
            ..Wire::default()
        });
    }
    (boxes, wires)
}

impl Operandi {
    /// Stack `item`'s graph for its frame, with the port a wire dragged out
    /// of one of its "+" menus would make (NG-178b).
    fn stack_frame_graph(&self, item: u64) -> Option<StackGraph> {
        let mut g = stack_level::build(&self.editor, item).ok()?;
        if let Some(wire) = &self.schematic.menu_wire
            && let Some((stack, key)) = split(&wire.from.node.0)
            && stack == item
        {
            let from = PortRef::new(key, wire.from.port.clone(), wire.from.side);
            super::stack_ports::show_menu_port(&mut g, &self.editor.scene, &from);
        }
        Some(g)
    }

    /// Adds the page's Mesh Stacks to the rig canvas (NG-465): mesh ports
    /// on every node with a stack and the wires between them; each
    /// unfolded node made a frame with its stack inside.
    pub(super) fn stack_frames_add(&mut self, ui: &Ui, page: PageId, built: &mut RigModel) {
        self.schematic.frames.clear();
        let open = match page {
            PageId::Saved(ws) => schematic_unfold::unfolded(&self.editor.scene, ws),
            _ => BTreeSet::new(),
        };
        // The stack being edited is let go once its frame is gone.
        if let Some(item) = self.schematic.frame.item
            && !open.contains(&stack_level::item_key(item))
        {
            self.schematic.frame = Default::default();
        }
        let stacks: Vec<(u64, StackGraph)> = built
            .model
            .boxes
            .iter()
            .filter(|b| b.opens && !b.hidden)
            .filter_map(|b| item_of(&b.id.0))
            .filter_map(|id| Some((id, self.stack_frame_graph(id)?)))
            .collect();
        self.schematic.steps = stacks
            .iter()
            .map(|(item, g)| {
                let n = g.nodes.iter().filter(|n| n.role == "step").count();
                (stack_level::item_key(*item), n)
            })
            .collect();
        for (item, g) in &stacks {
            stack_mesh_ports(*item, g, built);
        }
        let vertical = self.schematic_vertical();
        let title_size = super::schematic_canvas::rig_style(ui).paint.title.size;
        for b in built.model.boxes.iter_mut() {
            let folded = !open.contains(&b.id.0);
            if folded && stacks.iter().any(|(i, _)| item_of(&b.id.0) == Some(*i)) {
                let text = mark_text(b, &self.schematic.steps);
                // A node carrying a stack (NG-90b, Sylvain's image 2):
                // ▸ before its icon and the double blue contour.
                b.look.lead = Some('▸');
                b.look.contour = Some(crate::node_canvas::schematic_look::STACK_CONTOUR);
                fold_mark_room(ui, b, &text, vertical, title_size);
            }
        }
        for (item, g) in &stacks {
            if open.contains(&stack_level::item_key(*item)) {
                self.stack_frame(ui, *item, g, built);
            }
        }
        self.schematic.unfolded = open;
    }

    /// Makes `item`'s node a frame holding its stack, where the node
    /// stands (its corner stays put).
    fn stack_frame(&mut self, ui: &Ui, item: u64, g: &StackGraph, built: &mut RigModel) {
        let key = stack_level::item_key(item);
        let Some(i) = built.model.boxes.iter().position(|b| b.id.0 == key) else {
            return;
        };
        let model = self.stack_frame_model(ui, item, g);
        let bounds = content_bounds(&model, g);
        let flow = self.frame_flow();
        let vertical = flow.vertical;
        let editing = self.schematic.frame.item == Some(item);
        let title = self.stack_frame_title(item);
        let b = &mut built.model.boxes[i];
        let corner = b.page_rect().min;
        into_frame(b, title, &mesh_fields(g));
        // The frame's value ports (once each, by bank), and the rig's
        // wires on them renamed to match.
        let mut values: Vec<(String, bool)> = Vec::new();
        for p in b
            .ports
            .iter()
            .filter(|p| p.side == Side::Input || p.side == Side::Output)
        {
            if let Some(up) = value_of(&p.name)
                && !values.iter().any(|(n, _)| *n == p.name)
            {
                values.push((p.name.clone(), up));
            }
        }
        let names = bank_names(b);
        let (banks, busiest) = frame_banks(b, vertical);
        let (mut rect, mut at) = frame_geometry(corner, bounds.size(), &banks, busiest, vertical);
        // A node being dragged: the others keep their places on the page
        // and the frame moves its edges round them all, as a group's does
        // (the drop moves the mesh node's corner the same way,
        // `stack_frame_grow`).
        if let Some(held) = self
            .schematic
            .frame_held
            .filter(|h| h.item == item && editing)
        {
            let shift = (bounds.min + held.offset) - at;
            rect = rect.translate(shift);
            at += shift;
        }
        let bank_room = bank_room(&banks, busiest);
        b.banks = Some(banks);
        b.rect = [rect.min.x, rect.min.y, rect.width(), rect.height()];
        // The stack being edited in place shows as such (mockup
        // `.frame.on`): a faint tint, and a fainter accent border while
        // its item isn't selected (selecting a step selects the item, so
        // it usually is).
        b.look.editing = editing;
        b.look.chip_left = vertical;
        // The node's place is its chip's corner, above (or left of) the
        // frame drawn: a frame moved on the canvas saves it from there.
        let d = chip_offset(vertical);
        let off = built.offsets.entry(key.clone()).or_insert([0., 0.]);
        off[0] += d.x;
        off[1] += d.y;
        let offset = at - bounds.min;
        let (boxes, wires) = inner_model(item, g, model, offset, &values);
        let carried: Vec<BoxId> = boxes.iter().map(|b| b.id.clone()).collect();
        let inner = boxes
            .iter()
            .filter_map(|b| Some((split(&b.id.0)?.1.to_owned(), b.page_rect())))
            .collect();
        // A stack's wires all run along its chain: its ports keep the
        // flow's sides (the mockup's Fixed sides on a stack).
        built.model.fixed_sides.extend(carried.iter().cloned());
        built.model.moves_alone.extend(carried.iter().cloned());
        built.model.carries.insert(BoxId::new(&key), carried);
        for w in built.model.wires.iter_mut() {
            for end in [&mut w.from, &mut w.to] {
                if end.node.0 == key
                    && let Some(name) = value_port(&end.port, end.side)
                {
                    end.port = name;
                }
            }
        }
        built.model.boxes.extend(boxes);
        // A value's inside stretch is the stack's: it shows selected
        // when the stack being edited picked it (Sylvain's QA).
        let picked = self.schematic.frame.shell.selected_wires.clone();
        for mut w in wires {
            w.selected |= split(&w.id).is_some_and(|(_, k)| editing && picked.contains(k));
            built.push_display_wire(w);
        }
        self.schematic.frames.push(Frame {
            item,
            offset,
            rect,
            graph: g.clone(),
            flow,
            names,
            inner,
            bank_room,
        });
    }

    /// The stack's canvas model as its tab draws it, with this frame's
    /// selection when it's the stack being edited.
    fn stack_frame_model(&self, ui: &Ui, item: u64, g: &StackGraph) -> CanvasModel {
        let st = &self.schematic.frame;
        let editing = st.item == Some(item);
        let none = BTreeSet::new();
        let lit = if editing { st.lit() } else { vec![] };
        let row = self.stack_selected_row(item);
        let mut model = stack_model(
            ui,
            g,
            if editing { &st.shell.selected } else { &none },
            row.as_deref(),
            st.drag.as_ref().filter(|_| editing),
            &lit,
        );
        let picked = st.shell.selected_elbow.clone().filter(|_| editing);
        super::stack_elbows::fill(g, &picked, &mut model);
        // NG-90a: the stack's nodes show their icons in the frame too, at
        // the rig page's zoom.
        let zoom = self.schematic.page.map_or(1., |p| self.schematic.view(p).1);
        super::node_icons::add_stack_icons(ui, &self.editor.scene, &g.nodes, zoom, &mut model);
        // Along the page's flow, compact when the page is (NG-465).
        super::stack_frame_flow::shape_inner(&mut model, g, self.frame_flow());
        model
    }

    /// `<mesh> Stack`, the frame's title.
    pub(super) fn stack_frame_title(&self, item: u64) -> String {
        let name = self.editor.scene.item(item).map_or("", |i| i.name.as_str());
        format!("{name} Stack")
    }

    /// The breadcrumb's last part on a rig page while a frame's stack is
    /// being edited (NG-465): `editing <mesh> Stack in place`.
    pub(crate) fn stack_frame_crumb(&self) -> Option<(u64, String)> {
        let item = self.schematic.frame.item?;
        let title = self.stack_frame_title(item);
        Some((item, format!("editing {title} in place")))
    }
}

/// What a frame holds: the stack's boxes but its linked meshes.
fn content_bounds(model: &CanvasModel, g: &StackGraph) -> Rect {
    let bounds = model.page_bounds(|b| g.node(&b.id.0).is_none_or(|n| n.role != "item"));
    if bounds.is_negative() {
        Rect::from_min_size(Pos2::ZERO, Vec2::ZERO)
    } else {
        bounds
    }
}

/// A stacked mesh node's mesh ports, and a wire from each mesh it reads
/// whose node is on the page.
fn stack_mesh_ports(item: u64, g: &StackGraph, built: &mut RigModel) {
    let key = stack_level::item_key(item);
    let shown = |b: &CanvasBox, k: &str| b.id.0 == k && !b.hidden;
    if let Some(b) = built.model.boxes.iter_mut().find(|b| shown(b, &key)) {
        for (step, field) in mesh_fields(g) {
            add_node_port(b, &field_port(&step, &field), Side::Input, &field);
        }
        add_node_port(b, MESH_OUT, Side::Output, stack_level::MESH);
        lay_rows(b);
    }
    let colour = crate::node_canvas::port_icons::card_colour(&PortType::Mesh);
    for (linked, step, field) in mesh_links(g) {
        let from = stack_level::item_key(linked);
        let Some(b) = built.model.boxes.iter_mut().find(|b| shown(b, &from)) else {
            continue;
        };
        add_node_port(b, MESH_OUT, Side::Output, stack_level::MESH);
        lay_rows(b);
        built.push_display_wire(Wire {
            id: format!("{INNER}link/{from}/{key}/{step}.{field}"),
            from: PortRef::new(&from, MESH_OUT, Side::Output),
            to: PortRef::new(&key, field_port(&step, &field), Side::Input),
            colour,
            ignores_pointer: true,
            ..Wire::default()
        });
    }
}

#[cfg(test)]
pub(super) fn frame_key(item: u64) -> String {
    stack_level::item_key(item)
}

#[cfg(test)]
pub(super) fn key_in(item: u64, key: &str) -> String {
    inner_key(item, key)
}
