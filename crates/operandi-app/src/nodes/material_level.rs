//! One level of a Node Material's graph as the Schematic draws it,
//! `mtlx:<id>` and inside its groups `mtlxgroup:<id>-<step>…` (node graph
//! plan 3.6 step 2, #2548; NG-311). Core reads the graph
//! (`mtlx_graph::build`, never a copy: UIC-244); this keeps the panel's
//! state on it and turns it into boxes and wires; `material_rows.rs` has a
//! box's rows and their values. Drawing and gestures:
//! `rigging/material_canvas.rs` and `rigging/material_values.rs`.
//!
//! A node lists its wired inputs and those the graph sets (Sylvain,
//! 2026-12-28); the side panel lists the others with their defaults. A
//! group's card shows the group's own port names (NG-311).
//!
//! The view's pan and zoom stay in `GraphWindow`, as for the other
//! material views, so the panel remembers them per level (NG-82).
use crate::Operandi;
use crate::node_canvas::model::{
    BoxId, BoxLook, CanvasBox, CanvasModel, Interaction, Port, PortDrag, PortRef as CanvasPort,
    Side, Wire,
};
use crate::node_canvas::{port_icons, schematic_look};
use crate::nodes::material_columns;
use crate::nodes::material_look;
use crate::nodes::material_places::places;
use crate::nodes::material_rows::{self, Fields, Row, Shown, rows};
use crate::nodes::node_material_ui::GraphWindow;
use crate::nodes::schematic_level::LevelShell;
use crate::nodes::state_banner::Refusal;
use crate::theme;
use eframe::egui::{self, Color32, Pos2, Vec2};
use operandi_core::node_graph::StoredGraph;
use operandi_core::node_view::Kind;
use operandi_core::nodes::graph_layer_check::WireCheck;
use operandi_core::nodes::graph_layer_edit::GraphEdit;
use operandi_core::nodes::graph_model::{
    self, Direction, Node, NodeKey, NodeRole, PortRef, PortType,
};
use operandi_core::nodes::mtlx_graph::{self, Address, GROUP, GraphLevel, Step};
use operandi_core::rigging::node_rows::ARROW_W;
use operandi_core::schematic_layout::ADD;
use operandi_core::shader_tree::ShaderTree;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};

/// A node box's least width, in page units.
pub(crate) const NODE_W: f32 = 176.;
/// The header's height and a row's: the rig's (NG-75).
pub(crate) const HEADER_H: f32 = 24.;
pub(crate) const ROW_H: f32 = 20.75;
/// Why nothing is wired or moved on a graph that can't be edited.
pub(crate) const VIEW_ONLY: &str = "This graph can only be looked at: the line above it says why";

/// One panel's Node Material level, kept in its `GraphWindow`.
#[derive(Default)]
pub(crate) struct MaterialLevel {
    pub(crate) shell: LevelShell,
    /// The level the selection belongs to; another one starts afresh.
    address: String,
    /// The level as last read, and the graph it was read from. Ids and the
    /// editor's revision both restart with a scene, so neither can tell
    /// that another scene's graph is shown now.
    read: Option<(StoredGraph, Arc<GraphLevel>)>,
    /// The boxes and wires drawn from that reading, with nothing selected:
    /// a large graph isn't laid out again every frame. The theme's text
    /// colour is live, so another one draws it afresh.
    pub(crate) drawn: Option<Drawn>,
    /// The vectors and colours shown opened into their parts, by address
    /// and input. The panel's own: it isn't saved.
    pub(crate) open: BTreeSet<(String, PortRef)>,
    /// The default a gesture is giving a value (`Shown::held`).
    pub(crate) held: Option<PortRef>,
    /// The value being dragged.
    pub(crate) dragged: Option<ValueDrag>,
    /// The nodes that moved along with the dragged one, until it is let go.
    pub(crate) moved_with: Vec<(String, [f32; 2])>,
    /// The node, or the end a column stands for, under the pointer this
    /// frame, where a wire may be let go.
    pub(crate) over: Option<String>,
    /// What has been asked about wires on the level last read.
    checks: Option<(Arc<GraphLevel>, Arc<Checks>)>,
    /// The Add browser is open, and what it adds to.
    pub(crate) adding: Option<Adding>,
    /// The open list of a node's inputs (its + IN).
    pub(crate) pick: Option<InputPick>,
    /// A node's open right-click menu, and where it is on screen.
    pub(crate) menu: Option<(String, Pos2)>,
    /// A group's name, or one of its ports', being typed in the side panel.
    pub(crate) naming: Option<Naming>,
    /// The read-only line lights up when an edit is refused (NG-83).
    pub(crate) refusal: Refusal,
    /// The problem the state line shows, by its place in the list.
    pub(crate) problem: usize,
    /// A wire waiting for the user's OK to replace another (NG-182).
    pub(crate) replace: Option<ReplaceWire>,
}

/// The answers about wires while one is dragged: every port near it asks
/// each frame, so the graph is read once and each answer kept.
#[derive(Default)]
pub(crate) struct Checks {
    pub(crate) graph: OnceLock<Option<WireCheck>>,
    /// Why an output can't go into an input; `None` when it can.
    pub(crate) known: Mutex<BTreeMap<(CanvasPort, CanvasPort), Option<String>>>,
}

/// Where a node picked in the Add browser goes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum AddTo {
    /// Here on the page, wired to nothing (NG-457).
    At(Pos2),
    /// Here, on the wire dragged from this port (NG-173).
    From(CanvasPort, Pos2),
    /// Into the wire with this id (NG-458).
    Into(String),
}

/// A kind of node the open Add browser offers, with the input and output it
/// takes the wire by.
#[derive(Clone, Debug)]
pub(crate) struct Offer {
    pub(crate) kind: &'static Kind,
    pub(crate) input: Option<&'static str>,
    pub(crate) output: Option<&'static str>,
}

#[derive(Clone, Debug)]
pub(crate) struct Adding {
    pub(crate) to: AddTo,
    pub(crate) offers: Vec<Offer>,
}

/// The list of the inputs a node doesn't show, opened by its + IN.
#[derive(Clone, Debug)]
pub(crate) struct InputPick {
    pub(crate) node: String,
    /// The wire let go on + IN: its output, and the input it was lifted
    /// from.
    pub(crate) wire: Option<(CanvasPort, Option<CanvasPort>)>,
    pub(crate) at: Pos2,
    pub(crate) search: String,
}

/// A group's or a port's name being typed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Naming {
    /// The group, by its name.
    pub(crate) group: String,
    /// The port; `None` for the group itself.
    pub(crate) port: Option<String>,
    /// The name when typing began.
    pub(crate) was: String,
    pub(crate) text: String,
    /// Typing just began: the field takes the keyboard.
    pub(crate) opening: bool,
}

/// A replacement waiting for the user's answer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReplaceWire {
    pub(crate) message: String,
    pub(crate) label: String,
    pub(crate) edits: Vec<GraphEdit>,
}

/// A level laid out: what it was laid out from, and the result.
pub(crate) struct Drawn {
    of: Arc<GraphLevel>,
    text: Color32,
    shown: Shown,
    pub(crate) model: CanvasModel,
    /// Each box's value fields and arrows.
    pub(crate) fields: Arc<Fields>,
}

/// A drag on one value, in a node or in the side panel.
pub(crate) struct ValueDrag {
    pub(crate) input: PortRef,
    /// Its value now, not rounded as the graph's is.
    pub(crate) value: f64,
    /// The colour field's own gesture, for a colour.
    pub(crate) gesture: Option<u64>,
    /// The graph has had its first edit: the next ones continue it.
    pub(crate) sent: bool,
}

impl MaterialLevel {
    /// The level at `address`, not read yet, keeping what a new level
    /// keeps of this one.
    fn fresh(&mut self, address: String) -> Self {
        Self {
            shell: self.shell.fresh(),
            open: std::mem::take(&mut self.open),
            address,
            ..Self::default()
        }
    }

    /// `level` as the canvas shows it, with what is selected.
    pub(crate) fn model(&mut self, level: &Arc<GraphLevel>) -> CanvasModel {
        let text = theme::text();
        let here = self.open.iter().filter(|(at, _)| *at == self.address);
        let shown = Shown {
            open: here.map(|(_, port)| port.clone()).collect(),
            held: self.held.clone(),
        };
        let kept = self.drawn.take();
        let kept = kept.filter(|d| Arc::ptr_eq(&d.of, level) && d.text == text && d.shown == shown);
        let drawn = kept.unwrap_or_else(|| {
            let mut model = material_model(level, &shown);
            let fields = Arc::new(material_rows::fields(level, &shown, &model));
            material_columns::draw(level, &mut model);
            Drawn {
                of: level.clone(),
                text,
                fields,
                shown,
                model,
            }
        });
        let mut model = drawn.model.clone();
        self.drawn = Some(drawn);
        for b in &mut model.boxes {
            b.selected = self.shell.selected.contains(&b.id.0);
        }
        for w in &mut model.wires {
            w.selected = self.shell.selected_wires.contains(&w.id);
        }
        model
    }

    /// What is known about wires on `level`.
    pub(crate) fn checks(&mut self, level: &Arc<GraphLevel>) -> Arc<Checks> {
        let kept = self.checks.take().filter(|(of, _)| Arc::ptr_eq(of, level));
        let (_, checks) = self
            .checks
            .insert(kept.unwrap_or_else(|| (level.clone(), Arc::default())));
        checks.clone()
    }

    /// The value fields of the boxes last drawn.
    pub(crate) fn fields(&self) -> Arc<Fields> {
        let drawn = self.drawn.as_ref();
        drawn.map(|d| d.fields.clone()).unwrap_or_default()
    }

    /// Opens or closes `ports` of this level (NG-120).
    pub(crate) fn split(&mut self, ports: Vec<PortRef>, on: bool) {
        for port in ports {
            let key = (self.address.clone(), port);
            if on {
                self.open.insert(key);
            } else {
                self.open.remove(&key);
            }
        }
    }
}

/// The address of graph `graph` with `inside` gone into.
pub(crate) fn address(graph: u64, inside: &[(Step, String)]) -> Address {
    let path = inside.iter().map(|(step, _)| *step).collect();
    Address { graph, path }
}

/// The groups `address` goes into, each with its name, or `None` when one
/// isn't there.
pub(crate) fn inside(tree: &ShaderTree, address: &Address) -> Option<Vec<(Step, String)>> {
    let mut at = Address {
        graph: address.graph,
        path: Vec::new(),
    };
    let named = address.path.iter().map(|&step| {
        at.path.push(step);
        let level = mtlx_graph::build(tree, &at).ok()?;
        Some((step, level.name))
    });
    named.collect()
}

/// Where the group gone into is after the graph changed from `old` to
/// `now`. Groups are numbered as the graph reads them, so making or
/// removing one renumbers the others: the name says which is meant. One
/// that got another name is still the same. Empty when it's gone.
pub(crate) fn follow_group(
    old: Option<&StoredGraph>,
    now: &StoredGraph,
    inside: &[(Step, String)],
) -> Vec<(Step, String)> {
    let names = |g: &StoredGraph| -> Vec<String> {
        let mx = g.materialx.as_ref();
        let doc = mx.and_then(|mx| Some((mx.document().ok()?, &mx.material)));
        doc.map_or_else(Vec::new, |(doc, m)| mtlx_graph::nodegraphs(&doc, m))
    };
    let [(Step::NodeGraph(_), name)] = inside else {
        return inside.to_vec();
    };
    let here = names(now);
    let at = here.iter().position(|n| n == name).or_else(|| {
        // Renamed: one name went and one came.
        let before = names(old?);
        let mut came = (0..here.len()).filter(|k| !before.contains(&here[*k]));
        let new = came.next()?;
        let went = before.iter().filter(|n| !here.contains(n)).count();
        (went == 1 && came.next().is_none() && before.contains(name)).then_some(new)
    });
    at.map(|k| vec![(Step::NodeGraph(k), here[k].clone())])
        .unwrap_or_default()
}

/// A port's name on the canvas: a part's is `fg.r`.
pub(crate) fn port_name(p: &PortRef) -> String {
    match &p.component {
        Some(part) => format!("{}.{part}", p.port),
        None => p.port.clone(),
    }
}

fn canvas_port(p: &PortRef, side: Side) -> CanvasPort {
    CanvasPort::new(p.node.to_string(), port_name(p), side)
}

fn box_size(level: &GraphLevel, n: &Node, shown: &Shown) -> Vec2 {
    let [ins, outs] = [Direction::Input, Direction::Output].map(|d| rows(level, n, d, shown));
    let most = ins.len().max(outs.len()).max(1);
    let width = material_rows::box_width(level, n, &ins, &outs);
    egui::vec2(width, HEADER_H + ROW_H * most as f32)
}

/// What a drag from port `name` of `n` does: a wired input's wire is picked
/// up (NG-183), any other port starts a new one.
fn port_drag(level: &GraphLevel, n: &Node, name: &str, side: Side) -> PortDrag {
    if let Some(why) = &level.read_only {
        return PortDrag::Refuse(why.clone());
    }
    let into = |w: &&graph_model::Wire| w.to.node == n.key && port_name(&w.to) == name;
    let wire = level.graph.wires.iter().find(into);
    match wire.filter(|_| side == Side::Input) {
        Some(w) => PortDrag::LiftWire {
            from: canvas_port(&w.from, Side::Output),
        },
        None => PortDrag::StartWire,
    }
}

/// The inputs `n` has and doesn't list: its + IN offers them.
pub(crate) fn unlisted<'a>(level: &'a GraphLevel, n: &'a Node) -> impl Iterator<Item = &'a str> {
    let own = n.role != NodeRole::Locked && n.kind != GROUP;
    let inputs = n.ports.iter().filter(move |p| {
        own && p.direction == Direction::Input && !material_rows::used(level, n, &p.name)
    });
    inputs.map(|p| p.name.as_str())
}

/// The + IN button of a node with inputs it doesn't list (NG-115).
fn add_port(level: &GraphLevel, n: &Node) -> Option<Port> {
    let shown = level.read_only.is_none() && unlisted(level, n).next().is_some();
    shown.then(|| Port {
        name: ADD.to_owned(),
        side: Side::Input,
        label: Some("IN".to_owned()),
        drag: PortDrag::Hold,
        button: true,
        ..Port::default()
    })
}

fn ports<'a>(
    level: &'a GraphLevel,
    n: &'a Node,
    rows: Vec<Row>,
    side: Side,
) -> impl Iterator<Item = Port> + 'a {
    rows.into_iter().enumerate().map(move |(k, row)| {
        let (colour, shape) = port_icons::card_look(&row.ty);
        Port {
            drag: port_drag(level, n, &row.name, side),
            name: row.name,
            label: Some(row.label),
            indent: row.arrow.map_or(0., |_| ARROW_W),
            side,
            y: HEADER_H + ROW_H * (k as f32 + 0.5),
            colour,
            shape,
            declared: true,
            ..Port::default()
        }
    })
}

/// Whether the graph stops at `key`: it is broken, or named in a problem.
fn stops_at(level: &GraphLevel, key: &NodeKey) -> bool {
    level.broken.contains_key(key) || level.problems.iter().any(|p| p.node.as_ref() == Some(key))
}

fn node_box(level: &GraphLevel, n: &Node, shown: &Shown, (at, size): (Pos2, Vec2)) -> CanvasBox {
    // Red on a node the graph can't render (NG-90b, NG-311f), and a padlock
    // on every node of a graph that can't be edited (NG-105).
    let stops = n.broken || stops_at(level, &n.key);
    let family = material_look::graph_family(!stops);
    let mut card = material_look::node_look(theme::text(), family, 1.);
    card.locked = level.read_only.is_some();
    if stops {
        card.outline = theme::error();
        card.text = theme::error();
    }
    let group = n.kind == GROUP;
    let look = if group {
        // As a closed rig group (NG-311a): ▸, the double contour and the
        // go-in mark.
        BoxLook {
            lead: Some('▸'),
            contour: Some(schematic_look::STACK_CONTOUR),
            ..card
        }
    } else {
        card
    };
    let ins = rows(level, n, Direction::Input, shown);
    let outs = rows(level, n, Direction::Output, shown);
    let value_w = material_rows::value_width(level, n, &ins);
    let ins = ports(level, n, ins, Side::Input);
    let outs = ports(level, n, outs, Side::Output);
    CanvasBox {
        display: Default::default(),
        raised: false,
        banks: None,
        resize_min: None,
        value_w,
        id: BoxId::new(n.key.to_string()),
        rect: [at.x, at.y, size.x, size.y],
        ports: ins.chain(outs).chain(add_port(level, n)).collect(),
        hidden: false,
        title: n.label.clone(),
        icon: None,
        header_h: HEADER_H,
        look,
        selected: false,
        movable: level.read_only.is_none(),
        opens: group,
    }
}

/// The type at one end of a wire, for its colour.
fn end_type(level: &GraphLevel, p: &PortRef) -> PortType {
    if p.component.is_some() {
        return PortType::Number;
    }
    let node = level.graph.node(&p.node);
    node.and_then(|n| n.port(Direction::Output, &p.port))
        .map_or(PortType::Number, |port| port.ty.clone())
}

/// Each node's size with no vector or colour opened into its parts:
/// opening one never moves the other nodes.
pub(crate) fn closed_sizes(level: &GraphLevel, held: Option<&PortRef>) -> Vec<Vec2> {
    let shown = Shown {
        open: BTreeSet::new(),
        held: held.cloned(),
    };
    let nodes = level.graph.nodes.iter();
    nodes.map(|n| box_size(level, n, &shown)).collect()
}

/// The level as the canvas shows it, nothing selected. A wire's id is its
/// input end (NG-30).
fn material_model(level: &GraphLevel, shown: &Shown) -> CanvasModel {
    let nodes = &level.graph.nodes;
    let sizes: Vec<Vec2> = nodes.iter().map(|n| box_size(level, n, shown)).collect();
    let closed = closed_sizes(level, shown.held.as_ref());
    let boxes: Vec<CanvasBox> = (nodes
        .iter()
        .zip(places(level, &sizes, &closed).into_iter().zip(sizes)))
    .map(|(n, place)| node_box(level, n, shown, place))
    .collect();
    let there = |p: &PortRef| level.graph.node(&p.node).is_some();
    let wires = (level.graph.wires.iter())
        .filter(|w| there(&w.from) && there(&w.to))
        .map(|w| Wire {
            id: w.to.to_string(),
            from: canvas_port(&w.from, Side::Output),
            to: canvas_port(&w.to, Side::Input),
            colour: port_icons::card_colour(&end_type(level, &w.from)),
            // Locked, as on every read-only level (NG-105).
            dashed: level.read_only.is_some(),
            ..Wire::default()
        })
        .collect();
    CanvasModel {
        interaction: Interaction::Edit,
        boxes,
        wires,
        ..CanvasModel::default()
    }
}

/// The step the group card `key` opens on `address`, if it is one.
pub(crate) fn step_into(g: &StoredGraph, address: &Address, key: &str) -> Option<Step> {
    let (_, name) = key.split_once(':')?;
    if let Some(mx) = &g.materialx {
        let doc = mx.document().ok()?;
        let groups = mtlx_graph::nodegraphs(&doc, &mx.material);
        return groups.iter().position(|n| n == name).map(Step::NodeGraph);
    }
    let shown = blender_scope(g, address);
    let node = shown.material.nodes.iter().find(|n| n.name == name)?;
    let group = node.group_name()?;
    let at = g.groups.iter().position(|x| x.name == group)?;
    Some(Step::Group(at))
}

/// A Blender-style graph with only the nodes `address` shows, for its
/// values.
pub(crate) fn blender_scope(g: &StoredGraph, address: &Address) -> StoredGraph {
    let mut out = g.clone();
    if let Some(Step::Group(k)) = address.path.last()
        && let Some(group) = g.groups.get(*k)
    {
        out.material.name = group.name.clone();
        out.material.nodes = group.nodes.clone();
        out.material.links = group.links.clone();
        out.material.exposed.clear();
    }
    out
}

impl GraphWindow {
    /// Whether this is a Node Material's graph, not a Material Group.
    pub(crate) fn on_graph(&self) -> bool {
        self.group.is_none() && self.graph.is_some()
    }

    /// The shell with the window's view, which another level may have set.
    /// Zoom 0 asks for a fit.
    pub(crate) fn level_view_in(&mut self) {
        let view = &mut self.level.shell.view;
        view.pan = self.pan;
        view.fitted = self.zoom > 0.;
        if view.fitted {
            view.zoom = self.zoom;
        }
    }

    /// The window's view from the shell's; a fit still due stays asked for.
    pub(crate) fn level_view_out(&mut self) {
        let view = &self.level.shell.view;
        self.pan = view.pan;
        self.zoom = if view.fitted { view.zoom } else { 0. };
    }
}

impl Operandi {
    /// Keeps the group gone into open when the graph changed: it may have
    /// another number or another name now. When it's gone, the window goes
    /// back to the graph's top.
    pub(crate) fn material_follow_group(&mut self) {
        let w = &mut self.graph_window;
        let graphs = &self.editor.scene.shader_tree.node_graphs;
        let Some(now) = w.graph.and_then(|id| graphs.get(id)) else {
            return;
        };
        let old = w.level.read.as_ref().map(|(g, _)| g);
        if w.inside.is_empty() || old == Some(now) {
            return;
        }
        let inside = follow_group(old, now, &w.inside);
        if inside == w.inside {
            return;
        }
        if inside.is_empty() {
            w.zoom = 0.;
        } else {
            // The same level under another address: what is selected stays.
            let was = std::mem::take(&mut w.level.address);
            let at = address(now.id, &inside).to_string();
            let open = std::mem::take(&mut w.level.open).into_iter();
            w.level.open = open
                .map(|(a, port)| (if a == was { at.clone() } else { a }, port))
                .collect();
            w.level.address = at;
        }
        w.inside = inside;
    }

    /// The level the graph window shows, read again only when the graph or
    /// the layers using it change. A
    /// group that's gone takes the window back to the graph's top.
    pub(crate) fn material_level(&mut self) -> Result<Arc<GraphLevel>, String> {
        self.material_follow_group();
        let tree = &self.editor.scene.shader_tree;
        let w = &mut self.graph_window;
        let graph = w.graph.ok_or("No graph is shown")?;
        let at = address(graph, &w.inside).to_string();
        if w.level.address != at {
            w.level = w.level.fresh(at);
        }
        let stored = tree.node_graphs.get(graph);
        if let Some((of, level)) = &w.level.read
            && stored == Some(of)
            && level.used_by == mtlx_graph::used_by(tree, graph)
        {
            return Ok(level.clone());
        }
        let level = match mtlx_graph::build(tree, &address(graph, &w.inside)) {
            Err(_) if !w.inside.is_empty() => {
                w.inside.clear();
                w.zoom = 0.;
                let top = address(graph, &[]);
                w.level = w.level.fresh(top.to_string());
                mtlx_graph::build(tree, &top)?
            }
            other => other?,
        };
        let level = Arc::new(level);
        w.level.read = stored.map(|g| (g.clone(), level.clone()));
        Ok(level)
    }
}
