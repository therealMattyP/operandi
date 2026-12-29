//! A Mesh Stack's port columns in its own tab (NG-467; Sylvain,
//! 2026-12-27 and 28): inputs at the canvas's left edge, outputs at its
//! right one, held there while the page pans and zooms, as the bars inside
//! a rig group (NG-126). They take the place of the linked mesh and item
//! nodes:
//!
//! - **left**: each step field that reads another mesh, then each step
//!   value driven from outside the stack, or mapped with nothing driving
//!   it yet (its wire is dashed);
//! - **right**: `mesh`, always wired from Result, then each step value
//!   that drives something outside, or is mapped as an output.
//!
//! The wire from an item keeps the stack wire's own id, so it is picked,
//! cut, deleted and given elbows as any other; the others are named
//! `col/<port>`. A port stands for what feeds it: a drag to or from one is
//! handed on to the stack level as if it came from that item.

use super::stack_canvas::HEADER_H;
use super::stack_feed::FeedPick;
use super::stack_frames::{MESH_OUT, field_port, frame_banks_for, frame_geometry, mesh_port};
use super::stack_ports::RigView;
use crate::node_canvas::canvas::{BoxFrame, CanvasOutput};
use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::node_canvas::model::{
    Banks, BoxId, BoxLook, CanvasBox, CanvasModel, Display, Port, PortDrag, PortRef, Side, Wire,
};
use crate::node_canvas::port_icons::{card_colour, card_look};
use crate::*;
use eframe::egui::{Pos2, Rect, pos2, vec2};
use operandi_core::nodes::graph_model::PortType;
use operandi_core::rigging::rig_node_maps;
use operandi_core::schematic_layout::ADD;
use operandi_core::stack_level::{self, MESH, RESULT, StackGraph};
use operandi_core::stack_values;

/// The columns' box on the canvas: no node of the stack has this key.
pub(super) const COLUMNS: &str = "columns";
/// The wires only the columns have: `col/<port>`.
const COL_WIRE: &str = "col/";
/// A go-in mark's side, and its middle's distance from the column's
/// outer edge, in page units.
const GO_IN: f32 = 11.;
const GO_IN_AT: f32 = 10.;
/// The row a go-in mark keeps free beside a port's name, in characters of
/// the bank's width.
const GO_IN_PAD: &str = "   ";

/// What a value or mesh port of the columns stands for.
#[derive(Clone, Debug)]
pub(super) struct ColumnPort {
    /// The port's name in the column: as in the stack's frame (NG-465).
    pub(super) name: String,
    pub(super) label: String,
    /// The step's key and its port.
    pub(super) step: (String, String),
    pub(super) ty: PortType,
    /// What feeds an input, as ends on the level: `(item:5, pos.X)`.
    pub(super) feeds: Vec<(String, String)>,
    /// The item channels an output drives through links.
    drives: Vec<(u64, String)>,
    /// What a rig piece links here: the piece's names, for the hint.
    pieces: Vec<String>,
    /// What is at the other end, by name.
    ends: Vec<String>,
    /// The mesh item with a stack that feeds it (its go-in mark).
    pub(super) opens: Option<u64>,
}

impl ColumnPort {
    fn input(&self) -> bool {
        self.name.starts_with("in:")
    }

    /// Whether something outside the stack is linked to it.
    pub(super) fn linked(&self) -> bool {
        !(self.feeds.is_empty() && self.drives.is_empty() && self.pieces.is_empty())
    }

    /// The step's end of the wire.
    fn step_end(&self) -> PortRef {
        let side = if self.input() {
            Side::Input
        } else {
            Side::Output
        };
        PortRef::new(&self.step.0, &self.step.1, side)
    }

    /// The column's end of it.
    fn column_end(&self) -> PortRef {
        let side = if self.input() {
            Side::Output
        } else {
            Side::Input
        };
        PortRef::new(COLUMNS, &self.name, side)
    }

    /// What pointing at it says.
    pub(super) fn hint(&self) -> String {
        let ends: Vec<&str> = self
            .ends
            .iter()
            .chain(&self.pieces)
            .map(String::as_str)
            .collect();
        match (self.name == MESH_OUT, self.input(), ends.is_empty()) {
            (true, ..) => "Result, always wired to the stack's mesh output".into(),
            (_, true, true) => {
                "Nothing feeds this yet: right-click it to choose what does".to_owned()
            }
            (_, true, false) => format!("Fed by {}", ends.join(", ")),
            (_, false, true) => "Drives nothing outside the stack yet: wire it on the rig".into(),
            (_, false, false) => format!("Drives {}", ends.join(", ")),
        }
    }
}

/// The tab's two columns, and where they were drawn.
#[derive(Clone, Debug)]
pub(super) struct Columns {
    /// Inputs then outputs, each from top to bottom.
    pub(super) ports: Vec<ColumnPort>,
    banks: Banks,
    /// On screen: the box the columns are the two ends of, and the zoom.
    rect: Rect,
    zoom: f32,
}

/// The columns' box and the screen rectangle it's held to.
pub(super) fn pin(panel: Rect) -> (BoxId, Rect) {
    let inset = super::schematic_group_level::BAR_INSET;
    (BoxId::new(COLUMNS), panel.shrink(inset))
}

/// `Locator pos.X`, for an end `(item, channel)`; a mesh by its name.
fn end_name(scene: &Scene, item: u64, channel: &str) -> String {
    let name = scene.item(item).map_or("(missing)", |i| i.name.as_str());
    match channel {
        MESH | stack_level::CURVE => name.to_owned(),
        _ => format!("{name} {channel}"),
    }
}

/// The item of node key `item:<id>`.
fn item_id(key: &str) -> Option<u64> {
    key.strip_prefix("item:")?.parse().ok()
}

/// The names of the rig pieces wired to channel `channel` of mesh `mesh`.
fn piece_names(
    rig: &operandi_core::rig_schematic::Schematic,
    mesh: u64,
    channel: &str,
    input: bool,
) -> Vec<String> {
    if !rig_node_maps::is_wired(rig, mesh, channel, input) {
        return Vec::new();
    }
    let own = stack_level::item_key(mesh);
    let mut names = Vec::new();
    for w in &rig.wires {
        let (at, port, other) = if input {
            (&w.to, &w.to_port, &w.from)
        } else {
            (&w.from, &w.from_port, &w.to)
        };
        if *at != own || port != channel || *other == own {
            continue;
        }
        let node = rig.nodes.iter().find(|n| n.key == *other);
        names.push(node.map_or_else(|| other.clone(), |n| n.label.clone()));
    }
    names
}

/// The left column's ports: meshes first, then values.
fn inputs(scene: &Scene, rig: &RigView, g: &StackGraph) -> Vec<ColumnPort> {
    let (mut meshes, mut values) = (Vec::new(), Vec::new());
    for n in g.nodes.iter().filter(|n| n.role == "step") {
        let own = n.key.strip_prefix("op:").and_then(|i| i.parse().ok());
        let Some(op) = own else { continue };
        for p in &n.inputs {
            let into = || {
                g.wires
                    .iter()
                    .filter(|w| w.to == n.key && w.to_port == p.name)
            };
            let feeds: Vec<(String, String)> = into()
                .filter(|w| item_id(&w.from).is_some())
                .map(|w| (w.from.clone(), w.from_port.clone()))
                .collect();
            let value = stack_values::is_value(p);
            // The chain, selections and falloffs stay inside; so does a
            // value another step drives, or a mesh field reading nothing.
            if feeds.is_empty() && (!value || into().next().is_some()) {
                continue;
            }
            let channel = stack_values::channel(op, &p.name);
            let pieces = if feeds.is_empty() {
                let rig = rig.get_or_init(|| operandi_core::rig_schematic::build(scene));
                piece_names(rig, g.item, &channel, true)
            } else {
                Vec::new()
            };
            let ends = feeds
                .iter()
                .filter_map(|(k, c)| Some(end_name(scene, item_id(k)?, c)))
                .collect();
            let stacked = |id: &u64| {
                let stack = scene.item(*id).and_then(|i| i.mesh_stack.as_ref());
                stack.is_some_and(|s| !s.ops.is_empty())
            };
            let opens = (!value)
                .then(|| feeds.iter().filter_map(|(k, _)| item_id(k)).find(stacked))
                .flatten();
            let port = ColumnPort {
                name: if value {
                    format!("in:{channel}")
                } else {
                    field_port(&n.key, &p.name)
                },
                label: if value { channel } else { p.name.clone() },
                step: (n.key.clone(), p.name.clone()),
                ty: p.ty.clone(),
                feeds,
                drives: Vec::new(),
                pieces,
                ends,
                opens,
            };
            if value { &mut values } else { &mut meshes }.push(port);
        }
    }
    name_twins(g, &mut meshes);
    meshes.extend(values);
    meshes
}

/// Two steps reading a mesh through a field of the same name: each port
/// says which step.
fn name_twins(g: &StackGraph, meshes: &mut [ColumnPort]) {
    let labels: Vec<String> = meshes.iter().map(|p| p.label.clone()).collect();
    for p in meshes {
        if labels.iter().filter(|l| **l == p.label).count() > 1
            && let Some(n) = g.node(&p.step.0)
        {
            p.label = format!("{} {}", n.label, p.label);
        }
    }
}

/// The right column's ports: Result's mesh, then values.
fn outputs(scene: &Scene, rig: &RigView, g: &StackGraph) -> Vec<ColumnPort> {
    let blank = |name: String, label: String, step: (String, String), ty: PortType| ColumnPort {
        name,
        label,
        step,
        ty,
        feeds: Vec::new(),
        drives: Vec::new(),
        pieces: Vec::new(),
        ends: Vec::new(),
        opens: None,
    };
    let result = (RESULT.to_owned(), MESH.to_owned());
    let mut out = vec![blank(MESH_OUT.into(), MESH.into(), result, PortType::Mesh)];
    let ops: Vec<u64> = g
        .nodes
        .iter()
        .filter_map(|n| n.key.strip_prefix("op:")?.parse().ok())
        .collect();
    let outside = stack_values::outside(scene, g.item, &ops);
    let map = rig_node_maps::map_of(scene, g.item);
    for op in ops {
        let Some(n) = g.node(&stack_level::op_key(op)) else {
            continue;
        };
        for p in n.outputs.iter().filter(|p| stack_values::is_value(p)) {
            let channel = stack_values::channel(op, &p.name);
            let drives: Vec<(u64, String)> = outside
                .iter()
                .filter(|o| o.channel == channel)
                .map(|o| (o.item, o.driven.clone()))
                .collect();
            let mapped = map.is_some_and(|m| m.outputs.contains(&channel));
            if drives.is_empty() && !mapped {
                continue;
            }
            let step = (n.key.clone(), p.name.clone());
            let name = format!("out:{channel}");
            let mut port = blank(name, channel.clone(), step, p.ty.clone());
            if drives.is_empty() {
                let rig = rig.get_or_init(|| operandi_core::rig_schematic::build(scene));
                port.pieces = piece_names(rig, g.item, &channel, false);
            }
            port.ends = drives.iter().map(|(i, c)| end_name(scene, *i, c)).collect();
            port.drives = drives;
            out.push(port);
        }
    }
    out
}

impl Columns {
    /// The columns of stack `g`.
    pub(super) fn new(scene: &Scene, rig: &RigView, g: &StackGraph) -> Self {
        let mut ports = inputs(scene, rig, g);
        ports.extend(outputs(scene, rig, g));
        let names = |input: bool| -> Vec<String> {
            let mine = ports.iter().filter(|p| p.input() == input);
            mine.map(|p| match p.opens {
                Some(_) => format!("{GO_IN_PAD}{}{GO_IN_PAD}", p.label),
                None => p.label.clone(),
            })
            .collect()
        };
        let (banks, _) = frame_banks_for(&[names(true), names(false)], false);
        Self {
            ports,
            banks,
            rect: Rect::NOTHING,
            zoom: 1.,
        }
    }

    /// The canvas showed the columns in `panel` at `zoom`.
    pub(super) fn placed(&mut self, panel: Rect, zoom: f32) {
        self.rect = pin(panel).1;
        self.zoom = zoom;
    }

    pub(super) fn port(&self, name: &str) -> Option<&ColumnPort> {
        self.ports.iter().find(|p| p.name == name)
    }

    fn side(&self, input: bool) -> impl Iterator<Item = &ColumnPort> {
        self.ports.iter().filter(move |p| p.input() == input)
    }

    /// Where port `k` of a column with `n` sits down it, on screen, as
    /// the canvas lays a frame's ports out (`dots::frame_dots`).
    fn row(&self, k: usize, n: usize) -> f32 {
        let off = k as f32 - (n as f32 - 1.) / 2.;
        self.rect.center().y + off * self.banks.step * self.zoom
    }

    /// The column at screen point `p` (true: the left one), and its port
    /// on that row.
    pub(super) fn at(&self, p: Pos2) -> Option<(bool, Option<&ColumnPort>)> {
        if !self.rect.contains(p) {
            return None;
        }
        let [left, right] = self.banks.depth.map(|d| d * self.zoom);
        let input = p.x <= self.rect.left() + left;
        if !input && p.x < self.rect.right() - right {
            return None;
        }
        let n = self.side(input).count();
        let half = self.banks.step * self.zoom / 2.;
        let mut rows = self.side(input).enumerate();
        let on = rows.find(|(k, _)| (self.row(*k, n) - p.y).abs() <= half);
        Some((input, on.map(|(_, port)| port)))
    }

    /// The go-in marks, on screen: each with the mesh item it opens
    /// (NG-153).
    pub(super) fn go_ins(&self) -> Vec<(Rect, u64)> {
        let n = self.side(true).count();
        let x = self.rect.left() + GO_IN_AT * self.zoom;
        self.side(true)
            .enumerate()
            .filter_map(|(k, p)| {
                let size = vec2(GO_IN, GO_IN) * self.zoom;
                Some((
                    Rect::from_center_size(pos2(x, self.row(k, n)), size),
                    p.opens?,
                ))
            })
            .collect()
    }

    /// Draws the go-in marks with the columns' box.
    pub(super) fn paint_go_in(&self, f: &BoxFrame) {
        if f.canvas_box.id.0 != COLUMNS {
            return;
        }
        let here = Self {
            rect: f.rect,
            zoom: f.transform.zoom,
            ..self.clone()
        };
        for (mark, _) in here.go_ins() {
            crate::node_canvas::paint::paint_go_in(
                f.painter,
                mark,
                crate::node_canvas::schematic_look::MARK,
            );
        }
    }

    /// Says what a port under the pointer is linked to.
    pub(super) fn hover(&self, out: &CanvasOutput) {
        let Some(at) = out.response.hover_pos() else {
            return;
        };
        if out.hover.node.is_some() || out.hover.wire.is_some() {
            return;
        }
        let mark = |(r, _): &(Rect, u64)| r.contains(at);
        let hint = if self.go_ins().iter().any(mark) {
            "Open this mesh's stack\noperandi.graph.openLevel".to_owned()
        } else if let Some((_, Some(p))) = self.at(at) {
            p.hint()
        } else {
            return;
        };
        out.response.clone().on_hover_text(hint);
    }

    /// Puts the columns on the tab's model, in place of the item nodes:
    /// their wires come from the left column, and Result and the outputs
    /// are wired to the right one.
    pub(super) fn draw(&self, g: &StackGraph, lit: &[&str], model: &mut CanvasModel) {
        model.boxes.retain(|b| item_id(&b.id.0).is_none());
        for b in &mut model.boxes {
            for p in &mut b.ports {
                self.lift_from_column(&b.id.0, p);
            }
            if b.id.0 == RESULT && b.port(MESH, Side::Output).is_none() {
                let y = b.port(MESH, Side::Input).map_or(HEADER_H / 2., |p| p.y);
                let mut out = mesh_port(MESH, Side::Output, y, None);
                out.drag = PortDrag::Hold;
                b.ports.push(out);
            }
        }
        self.rewire(g, model);
        for p in self.ports.iter().filter(|p| p.feeds.is_empty()) {
            let id = format!("{COL_WIRE}{}", p.name);
            let (step, column) = (p.step_end(), p.column_end());
            let (from, to) = if p.input() {
                (column, step)
            } else {
                (step, column)
            };
            model.wires.push(Wire {
                selected: lit.contains(&id.as_str()),
                id,
                from,
                to,
                colour: card_colour(&p.ty),
                dashed: !p.linked() && p.name != MESH_OUT,
                ..Wire::default()
            });
        }
        let room = self.fit_room(model);
        // First, so it is drawn under everything.
        model.boxes.insert(0, self.canvas_box(room));
    }

    /// The step port `p` of node `key`, lifting its wire off the column
    /// instead of off the item's node.
    fn lift_from_column(&self, key: &str, p: &mut Port) {
        if let PortDrag::LiftWire { from } = &mut p.drag
            && item_id(&from.node.0).is_some()
            && let Some(c) = self.fed(key, &p.name)
        {
            *from = c.column_end();
        }
    }

    /// The input port feeding step `key`'s input `port` from an item.
    fn fed(&self, key: &str, port: &str) -> Option<&ColumnPort> {
        self.side(true)
            .find(|p| p.step.0 == key && p.step.1 == port && !p.feeds.is_empty())
    }

    /// The items' wires, taken to the column. Several meshes into one
    /// field are one port, so one wire.
    fn rewire(&self, g: &StackGraph, model: &mut CanvasModel) {
        let mut seen: Vec<(PortRef, bool)> = Vec::new();
        for w in &model.wires {
            if item_id(&w.from.node.0).is_none() {
                continue;
            }
            match seen.iter_mut().find(|(to, _)| *to == w.to) {
                Some((_, selected)) => *selected |= w.selected,
                None => seen.push((w.to.clone(), w.selected)),
            }
        }
        debug_assert!(seen.iter().all(|(to, _)| g.node(&to.node.0).is_some()));
        let mut drawn: Vec<PortRef> = Vec::new();
        model.wires.retain_mut(|w| {
            if item_id(&w.from.node.0).is_none() {
                return true;
            }
            let Some(p) = self.fed(&w.to.node.0, &w.to.port) else {
                return false;
            };
            if drawn.contains(&w.to) {
                return false;
            }
            drawn.push(w.to.clone());
            w.from = p.column_end();
            w.selected = seen.iter().any(|(to, on)| *to == w.to && *on);
            true
        });
    }

    /// The page area the nodes and the columns need, so Fit leaves the
    /// nodes clear of the columns.
    fn fit_room(&self, model: &CanvasModel) -> Rect {
        let nodes = model.page_bounds(|_| true);
        if nodes.is_negative() {
            return Rect::from_min_size(Pos2::ZERO, eframe::egui::Vec2::ZERO);
        }
        let busiest = self.side(true).count().max(self.side(false).count());
        let (rect, at) = frame_geometry(Pos2::ZERO, nodes.size(), &self.banks, busiest, false);
        rect.translate(nodes.min - at)
    }

    /// The columns as the canvas draws them: a frame with nothing but its
    /// banks (NG-126).
    fn canvas_box(&self, r: Rect) -> CanvasBox {
        let port = |p: &ColumnPort| {
            let (colour, shape) = card_look(&p.ty);
            Port {
                name: p.name.clone(),
                side: p.column_end().side,
                label: Some(p.label.clone()),
                colour,
                shape,
                declared: true,
                // A fed input feeds other steps too; the rest only take.
                drag: if p.feeds.is_empty() {
                    PortDrag::Hold
                } else {
                    PortDrag::StartWire
                },
                ..Port::default()
            }
        };
        CanvasBox {
            id: BoxId::new(COLUMNS),
            rect: [r.min.x, r.min.y, r.width(), r.height()],
            ports: self.ports.iter().map(port).collect(),
            hidden: false,
            title: String::new(),
            icon: None,
            header_h: 0.,
            look: BoxLook {
                fill: Color32::TRANSPARENT,
                outline: Color32::TRANSPARENT,
                ..crate::node_canvas::schematic_look::frame_look(Color32::TRANSPARENT)
            },
            selected: false,
            movable: false,
            opens: false,
            display: Display::Frame,
            raised: false,
            banks: Some(self.banks),
            resize_min: None,
            value_w: 0.,
        }
    }

    /// Whether a wire from `a` may end on `b` in the tab: a column's port
    /// stands for what feeds it.
    pub(super) fn accepts(&self, g: &StackGraph, a: &PortRef, b: &PortRef) -> bool {
        let (column, step) = match (a.node.0 == COLUMNS, b.node.0 == COLUMNS) {
            (false, false) => return super::stack_ports::accepts(g, a, b),
            (true, false) => (a, b),
            (false, true) => (b, a),
            (true, true) => return false,
        };
        let Some(p) = self.port(&column.port).filter(|_| column.side != step.side) else {
            return false;
        };
        match p.feeds.first() {
            Some((item, port)) => {
                super::stack_ports::accepts(g, &PortRef::new(item, port, Side::Output), step)
            }
            None => step_type(g, step).is_some_and(|ty| crosses(&ty)),
        }
    }

    /// The lines deleting (or cutting) wire `id` when it ends on a column:
    /// what is linked outside is unlinked, and a port with nothing linked
    /// is taken off the step. `None`: not a column's wire. Result's wire
    /// to `mesh` always stays.
    pub(super) fn wire_delete(&self, g: &StackGraph, level: &str, id: &str) -> Option<Vec<String>> {
        if let Some(name) = id.strip_prefix(COL_WIRE) {
            let Some(p) = self.port(name).filter(|p| p.name != MESH_OUT) else {
                return Some(Vec::new());
            };
            if p.drives.is_empty() {
                let unmap = super::stack_value_wires::bank_unmap(level, &format!("bank/{name}"));
                return Some(unmap.into_iter().collect());
            }
            let unlink = |(item, channel): &(u64, String)| {
                format!("operandi.rig.linkRemove driven:{item}:{channel}")
            };
            return Some(p.drives.iter().map(unlink).collect());
        }
        let w = super::stack_add::wire(g, id).filter(|w| item_id(&w.from).is_some())?;
        let p = self.fed(&w.to, &w.to_port)?;
        let mut lines = Vec::new();
        for (item, port) in &p.feeds {
            let own = format!("{item}.{port}>{}.{}", w.to, w.to_port);
            lines.extend(super::stack_elbows::clear(g, &own));
        }
        lines.extend(unlink_lines(p, level));
        Some(lines)
    }
}

/// The lines taking everything that feeds port `p` off it.
fn unlink_lines(p: &ColumnPort, level: &str) -> Vec<String> {
    let line = |(item, port): &(String, String)| {
        format!(
            "operandi.graph.disconnect level:{level} from:{item}.{port} to:{}.{}",
            p.step.0, p.step.1
        )
    };
    p.feeds.iter().map(line).collect()
}

/// The type of a step's port.
fn step_type(g: &StackGraph, p: &PortRef) -> Option<PortType> {
    let n = g.node(&p.node.0).filter(|n| n.role == "step")?;
    let port = match p.side {
        Side::Input => n.input(&p.port).filter(|p| p.name != MESH),
        Side::Output => n.output(&p.port).filter(|p| p.name != MESH),
    };
    port.map(|p| p.ty.clone())
}

/// Whether a port of this type goes through the columns: selections and
/// falloffs stay inside the stack.
fn crosses(ty: &PortType) -> bool {
    !matches!(ty, PortType::Selection | PortType::Falloff)
}

const CHAIN_IN: &str = "The chain starts at Base Mesh: another mesh goes into a step's mesh field";
const CHAIN_OUT: &str = "Only Result goes to the stack's mesh output: wire the step into Result";
const RESULT_STAYS: &str = "Result is always wired to the stack's mesh output";
const DROP_ON_STEP: &str = "Drop it on a step's input, or on its + IN to pick the value";
const RIGHT_COLUMN: &str = "What an output drives is chosen on the rig page";

impl Operandi {
    /// Deals with what an event does to the columns; gives back the events
    /// that are the stack's own.
    pub(super) fn stack_column_event(
        &mut self,
        g: &StackGraph,
        level: &str,
        event: CanvasEvent,
        lines: &mut Vec<String>,
    ) -> Option<CanvasEvent> {
        // None in a frame on a rig page: its banks are the rig's.
        let Some(columns) = self.schematic.stack.columns.clone() else {
            return Some(event);
        };
        let pointer = self.schematic.stack.shell.pointer;
        let stays = |wires: &mut dyn Iterator<Item = &String>| {
            let result = format!("{COL_WIRE}{MESH_OUT}");
            let mut wires = wires.peekable();
            wires.peek().is_some() && wires.all(|w| *w == result)
        };
        match event {
            CanvasEvent::Clicked(h) if h.node.is_none() => {
                let marks = columns.go_ins();
                if let Some((_, item)) = marks.iter().find(|(r, _)| r.contains(pointer)) {
                    lines.push(format!("operandi.graph.openLevel level:stack:{item}"));
                    return None;
                }
                Some(CanvasEvent::Clicked(h))
            }
            CanvasEvent::ContextMenu { hits, page, screen } => {
                let Some((input, port)) = columns.at(screen).filter(|_| hits.node.is_none()) else {
                    return Some(CanvasEvent::ContextMenu { hits, page, screen });
                };
                if input {
                    let to = port.map(|p| p.step.clone());
                    self.schematic.stack.feed = Some(FeedPick::new(to, screen));
                } else {
                    self.status = RIGHT_COLUMN.into();
                }
                None
            }
            CanvasEvent::Cut { wires } if stays(&mut wires.iter()) => {
                self.status = RESULT_STAYS.into();
                None
            }
            CanvasEvent::DeleteKey { .. }
                if self.schematic.stack.shell.selected.is_empty()
                    && stays(&mut self.schematic.stack.shell.selected_wires.iter()) =>
            {
                self.status = RESULT_STAYS.into();
                None
            }
            CanvasEvent::WireDropped { from, lifted, drop } => {
                self.stack_column_drop(g, level, &columns, (from, lifted, drop), lines)
            }
            other => Some(other),
        }
    }

    /// A wire let go when a column is one of its ends: from a left port it
    /// is the wire of what feeds that port; onto a column it feeds the
    /// step's input, or makes the step's value an output of the stack.
    fn stack_column_drop(
        &mut self,
        g: &StackGraph,
        level: &str,
        columns: &Columns,
        (from, lifted, drop): (PortRef, Option<PortRef>, WireDrop),
        lines: &mut Vec<String>,
    ) -> Option<CanvasEvent> {
        // The column it was let go on, and its port there.
        let onto = match &drop {
            WireDrop::Compatible { to } | WireDrop::Incompatible { to } => {
                (to.node.0 == COLUMNS).then(|| (to.port.starts_with("in:"), columns.port(&to.port)))
            }
            WireDrop::Empty => columns.at(self.schematic.stack.shell.pointer),
            _ => None,
        };
        if from.node.0 == COLUMNS {
            let p = columns.port(&from.port)?;
            let away = onto.is_some() || matches!(drop, WireDrop::Empty);
            match (away, lifted) {
                (true, Some(_)) => lines.extend(unlink_lines(p, level)),
                (true, None) => self.status = DROP_ON_STEP.into(),
                (false, lifted) => {
                    for (item, port) in &p.feeds {
                        let event = CanvasEvent::WireDropped {
                            from: PortRef::new(item, port, Side::Output),
                            lifted: lifted.clone(),
                            drop: drop.clone(),
                        };
                        self.stack_event(g, level, g.item, event, lines);
                    }
                }
            }
            return None;
        }
        let Some((input, port)) = onto else {
            return Some(CanvasEvent::WireDropped { from, lifted, drop });
        };
        // A wire taken off a step inside the stack and let go here comes
        // off, as on empty space.
        if lifted.is_some() {
            let drop = WireDrop::Empty;
            return Some(CanvasEvent::WireDropped { from, lifted, drop });
        }
        if from.port == ADD {
            return None;
        }
        match self.stack_onto_column(g, level, &from, (input, port)) {
            Ok(more) => lines.extend(more),
            Err(reason) => self.status = reason,
        }
        None
    }

    /// Step port `from` drawn onto the left (`input`) or right column, on
    /// `port` or its empty space: the lines, or why not.
    fn stack_onto_column(
        &mut self,
        g: &StackGraph,
        level: &str,
        from: &PortRef,
        (input, port): (bool, Option<&ColumnPort>),
    ) -> std::result::Result<Vec<String>, String> {
        let end = format!("{}.{}", from.node.0, from.port);
        if from.port == MESH {
            return Err(if input { CHAIN_IN } else { CHAIN_OUT }.into());
        }
        let ty = step_type(g, from).ok_or("Only a step's ports go to the columns")?;
        if !crosses(&ty) {
            return Err(format!("A {} stays inside the stack", ty.name()));
        }
        match (input, from.side) {
            (true, Side::Input) => {
                let feeds = port.map_or(&[][..], |p| &p.feeds);
                if feeds.is_empty() {
                    let to = (from.node.0.clone(), from.port.clone());
                    let at = self.schematic.stack.shell.pointer;
                    self.schematic.stack.feed = Some(FeedPick::new(Some(to), at));
                }
                let line = |(item, port): &(String, String)| {
                    format!("operandi.graph.connect level:{level} from:{item}.{port} to:{end}")
                };
                Ok(feeds.iter().map(line).collect())
            }
            (false, Side::Output) => {
                let own = |p: &&ColumnPort| p.step.0 == from.node.0 && p.step.1 == from.port;
                let columns = self.schematic.stack.columns.as_ref();
                if columns.is_some_and(|c| c.side(false).any(|p| own(&p))) {
                    return Err(format!("{} is already an output of the stack", from.port));
                }
                Ok(vec![format!(
                    "operandi.graph.map level:{level} node:{} channel:{{{}}} as:output",
                    from.node.0, from.port
                )])
            }
            (true, Side::Output) => {
                Err("The left column gives values: drag a step's input to it".into())
            }
            (false, Side::Input) => {
                Err("The right column takes values: drag a step's output to it".into())
            }
        }
    }
}
