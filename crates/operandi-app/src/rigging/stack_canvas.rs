//! A mesh item's Mesh Stack on the Schematic panel, the level
//! `stack:<item>` (node graph plan 4.1 part B, #1403; spec page 05
//! section 4). The graph is a second view of the stack (UIC-244): each
//! frame it is built from the stack (`operandi_core::stack_level`), and
//! every edit runs a `graph.*` line, which runs the Mesh Stack's own
//! commands, so undo and the Mesh Stack list agree.
//!
//! - Base Mesh → steps → Result, the order the chain's wires give
//!   (NG-460, NG-280), and unplugged steps off the chain (NG-462);
//! - drag a wire to rewire the chain (moves the step) or to link another
//!   mesh into a step's item input; drag a linked wire off to unlink;
//!   pull a step's chain wire off to unplug it, wire an unplugged step to
//!   plug it back in;
//! - click a wire to select it (NG-456); a hovered wire lights up;
//!   Shift / Cmd click, a box or a lasso select several nodes and wires,
//!   which move, are cut and are deleted together, as on the rig
//!   (`schematic_level.rs`, plan 3.6);
//! - click a step to select its row: the 3D view shows the mesh at that
//!   step, as in the list (NG-287), and its mesh becomes the active item
//!   so Properties shows the step (NG-287a); click Base Mesh for its row;
//! - right-click on empty canvas or a wire, Tab, or a chain wire let go
//!   on empty space adds a step from the Add Operator list; any box
//!   moves freely and stays put (plan 4.6, `stack_add.rs`);
//! - Delete deletes the selected steps, or unlinks the selected items,
//!   or takes the selected wire away;
//! - what the stack takes from other items, and gives them, are ports in
//!   two columns at the canvas's edges (NG-467, `stack_columns.rs`);
//! - right-click a step to Freeze it into the Base Mesh (NG-288,
//!   `stack_menu.rs`); a stack frozen or deleted away goes back out.
//!
//! Places are saved with the stack (NG-459); a node without one is laid
//! out from the chain.

use super::schematic_canvas::{PresetNav, rig_style};
use crate::node_canvas::canvas::{BoxFrame, CanvasInput};
use crate::node_canvas::events::{CanvasEvent, MoveEnd, WireDrop};
use crate::node_canvas::model::{
    Badge, BoxId, BoxLook, CanvasBox, CanvasModel, Display, Interaction, Port, PortDrag, PortRef,
    Side, Wire,
};
use crate::nodes::schematic_level::{LevelShell, level_style};
use crate::*;
use eframe::egui::Pos2;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::nodes::graph_model::PortType;
use operandi_core::rigging::node_rows;
use operandi_core::stack_level::{
    self, MESH, RESULT, StackChain, StackGraph, StackNode, StackPort, StackWire,
};
use std::collections::BTreeSet;

use super::stack_add::{AddTo, wire_id};
use super::stack_columns::{COLUMNS, Columns};
use super::stack_feed::FeedPick;

/// The width the places of boxes with no saved place leave for each, in
/// page units; a wider box pushes the next ones along.
pub(super) const BOX_W: f32 = 150.;
/// The header's height, in page units.
pub(super) const HEADER_H: f32 = 24.;
/// A box is never narrower than this, in page units: a header with its
/// marks.
const MIN_W: f32 = 100.;
/// An expanded step's port rows: the rig's (`Metrics::row_h`, NG-75).
const ROW_H: f32 = 20.75;
/// From one chain node's left edge to the next one's.
pub(super) const STEP_X: f32 = 210.;
/// How far above the chain linked items sit, one row each.
const LINK_Y: f32 = 90.;
/// Below the chain: the gap to the first selection or falloff row, and
/// from one row to the next one down (NG-283).
const CHAIN_GAP: f32 = 40.;
const CHAIN_Y: f32 = 70.;
/// The gap between a row's right edge and the input it feeds: each row
/// sits one box plus this further left than the one above it, so every
/// wire runs left to right into the next input.
const CHAIN_X: f32 = 40.;
/// How strongly a step turned off is drawn (NG-286).
const OFF_TINT: f32 = 0.45;

/// One Schematic panel's stack level state (parked with the panel).
#[derive(Default)]
pub(crate) struct StackLevel {
    /// The mesh item whose stack is shown.
    pub(crate) item: Option<u64>,
    /// Canvas, view, selection, elbow and pointer, as every level keeps
    /// them (plan 3.6).
    pub(crate) shell: LevelShell,
    /// The open right-click menu: the node under it (None on the
    /// background) and where it opened, on screen (NG-288).
    pub(super) menu: Option<(Option<String>, Pos2)>,
    /// The box being dragged and its top-left corner, in page units.
    pub(super) drag: Option<(String, Pos2)>,
    /// The chain wire a dragged step is over: lit, and where it goes in
    /// when let go (NG-461).
    pub(super) drop_wire: Option<String>,
    /// The nodes that moved along with the dragged one (NG-210), saved
    /// with it as one undo step.
    moved_with: Vec<(String, Pos2)>,
    /// The open Add browser: where the picked step goes (NG-170, NG-457,
    /// NG-458).
    pub(super) add_to: Option<AddTo>,
    /// The tab's port columns as last drawn (NG-467); none in a frame on
    /// a rig page, whose banks are the rig's.
    pub(super) columns: Option<Columns>,
    /// The open list of what can feed a step from the left column.
    pub(super) feed: Option<FeedPick>,
}

impl StackLevel {
    /// The one selected wire, by `stack_add::wire_id` (NG-456).
    pub(super) fn selected_wire(&self) -> Option<&String> {
        let wires = &self.shell.selected_wires;
        wires.first().filter(|_| wires.len() == 1)
    }

    /// Whether a node is being dragged with nothing following it.
    fn dragged_alone(&self) -> bool {
        let selected = &self.shell.selected;
        let alone = |(key, _): &(String, Pos2)| !selected.contains(key) || selected.len() == 1;
        self.drag.as_ref().is_some_and(alone)
    }

    /// The wires drawn lit: the selected ones and the one a dragged step
    /// would go into.
    pub(super) fn lit(&self) -> Vec<&str> {
        let wires = self.shell.selected_wires.iter().chain(&self.drop_wire);
        wires.map(String::as_str).collect()
    }

    /// Show item `item`'s stack: a fresh view, fitted on first show.
    pub(crate) fn open(&mut self, item: u64) {
        if self.item != Some(item) {
            // The pointer stays: a menu the opening gesture asks for
            // opens where it was.
            *self = Self {
                item: Some(item),
                shell: self.shell.fresh(),
                ..Self::default()
            };
        }
    }
}

/// Where each node sits: chain nodes along a row, linked meshes above the
/// first step that reads them, and each step's selection and falloff
/// chains below it, top row first, each lower row a box further down and
/// left.
pub(super) fn places(g: &StackGraph) -> Vec<Pos2> {
    laid_out(g)
        .into_iter()
        .zip(&g.nodes)
        .map(|(p, n)| g.layout.get(&n.key).map_or(p, |[x, y]| Pos2::new(*x, *y)))
        .collect()
}

/// Where each node sits when it has no saved place.
fn laid_out(g: &StackGraph) -> Vec<Pos2> {
    let on_chain = |n: &&StackNode| matches!(n.role, "base" | "step" | "result") && !n.unplugged;
    // Each chain node's left edge: a step apart, further past a wide box.
    let mut chain: Vec<(&str, f32)> = Vec::new();
    let mut end = 0.;
    for n in g.nodes.iter().filter(on_chain) {
        chain.push((&n.key, end));
        end += STEP_X.max(box_size(n)[0] + STEP_X - BOX_W);
    }
    let chain_x = |key: &str| {
        chain
            .iter()
            .find(|(k, _)| *k == key)
            .map_or(0., |(_, x)| *x)
    };
    // Selections and falloffs feed each other in rows: room for the widest.
    let fed = g
        .nodes
        .iter()
        .filter(|n| matches!(n.role, "selection" | "falloff"));
    let fed_w = fed.map(|n| box_size(n)[0]).fold(BOX_W, f32::max);
    let mut off_chain = 0;
    let below = g
        .nodes
        .iter()
        .filter(|n| matches!(n.role, "base" | "step" | "result"))
        .map(|n| box_size(n)[1])
        .fold(0., f32::max)
        + CHAIN_GAP;
    let mut taken: Vec<String> = Vec::new();
    let mut chained: Vec<(String, Pos2)> = Vec::new();
    // Falloffs sit under the step's selections.
    let mut depth_at: Vec<(String, usize)> = Vec::new();
    for c in &g.chains {
        let start = depth_at
            .iter()
            .find(|(s, _)| *s == c.step)
            .map_or(0, |(_, d)| *d);
        for (k, id) in c.ids.iter().rev().enumerate() {
            let key = stack_level::chain_key(c.port, *id);
            if taken.contains(&key) {
                continue;
            }
            let depth = start + k;
            let at = Pos2::new(
                chain_x(&c.step) - (fed_w + CHAIN_X) * (depth + 1) as f32,
                below + CHAIN_Y * depth as f32,
            );
            taken.push(key.clone());
            chained.push((key, at));
        }
        let end = start + c.ids.len();
        match depth_at.iter_mut().find(|(s, _)| *s == c.step) {
            Some((_, d)) => *d = end,
            None => depth_at.push((c.step.clone(), end)),
        }
    }
    let mut above: Vec<(f32, u32)> = Vec::new();
    g.nodes
        .iter()
        .map(|n| match n.role {
            // Unplugged steps past Result, a row up (NG-462).
            "step" if n.unplugged => {
                off_chain += 1;
                Pos2::new(end + (off_chain - 1) as f32 * STEP_X, -LINK_Y)
            }
            "base" | "step" | "result" => Pos2::new(chain_x(&n.key), 0.),
            "item" => {
                let reader = g
                    .wires
                    .iter()
                    .find(|w| w.from == n.key)
                    .map_or(0., |w| chain_x(&w.to));
                let x = reader - STEP_X * 0.5;
                let row = above.iter().filter(|(ax, _)| (*ax - x).abs() < 1.).count() as u32;
                above.push((x, row));
                Pos2::new(x, -LINK_Y * (row + 1) as f32)
            }
            _ => chained
                .iter()
                .find(|(k, _)| *k == n.key)
                .map_or(Pos2::new(0., below), |(_, p)| *p),
        })
        .collect()
}

fn port(p: &StackPort, side: Side, row: usize, drag: PortDrag) -> Port {
    let (colour, shape) = crate::node_canvas::port_icons::card_look(&p.ty);
    Port {
        name: p.name.clone(),
        side,
        y: HEADER_H + ROW_H * (row as f32 + 0.5),
        label: Some(port_label(p)),
        colour,
        shape,
        drag,
        declared: true,
        ..Port::default()
    }
}

fn port_label(p: &StackPort) -> String {
    if p.array {
        format!("{} []", p.name)
    } else {
        p.name.clone()
    }
}

/// A node's rows: the mesh chain first, a value in and out on one row
/// (NG-90).
fn rows(n: &StackNode) -> Vec<node_rows::PortRow> {
    let names = |list: &[StackPort]| list.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    node_rows::port_rows(&names(&n.inputs), &names(&n.outputs))
}

/// The room a node's widest value needs (NG-91).
fn value_w(n: &StackNode) -> f32 {
    let ports = n.inputs.iter().chain(&n.outputs);
    ports
        .map(|p| node_rows::value_width(&p.ty))
        .fold(0., f32::max)
}

/// A node's expanded `[width, height]`, in page units: its columns or its
/// whole name after its icon (NG-91, NG-75a), and a row per channel.
pub(super) fn box_size(n: &StackNode) -> [f32; 2] {
    let labels = |list: &[StackPort]| list.iter().map(port_label).collect::<Vec<_>>();
    let (ins, outs) = (labels(&n.inputs), labels(&n.outputs));
    let columns = node_rows::columns(
        ins.iter().map(String::as_str),
        value_w(n),
        outs.iter().map(String::as_str),
    );
    let name = operandi_core::schematic_layout::name_room(&n.label, true);
    let width = node_rows::body_width(columns).max(name).max(MIN_W);
    [width, HEADER_H + ROW_H * rows(n).len().max(1) as f32]
}

fn stack_box(ui: &Ui, g: &StackGraph, n: &StackNode, at: Pos2, selected: bool) -> CanvasBox {
    let number = stack_level::chain_steps(g)
        .iter()
        .position(|op| n.key == stack_level::op_key(*op));
    let visuals = ui.visuals();
    let [width, height] = box_size(n);
    let rows = rows(n);
    let row = |i, output| node_rows::row_of(&rows, i, output).unwrap_or(0);
    let mut ports: Vec<Port> = n
        .inputs
        .iter()
        .enumerate()
        .map(|(i, p)| {
            // A wired input lifts its wire (to rewire or unlink it); an
            // array input only while it holds one, else it adds a wire.
            let into: Vec<_> = g
                .wires
                .iter()
                .filter(|w| w.to == n.key && w.to_port == p.name)
                .collect();
            let drag = match into.as_slice() {
                [w] => PortDrag::LiftWire {
                    from: PortRef::new(&w.from, &w.from_port, Side::Output),
                },
                [w, ..] if !p.array => PortDrag::LiftWire {
                    from: PortRef::new(&w.from, &w.from_port, Side::Output),
                },
                _ => PortDrag::StartWire,
            };
            port(p, Side::Input, row(i, false), drag)
        })
        .collect();
    ports.extend(
        n.outputs
            .iter()
            .enumerate()
            .map(|(i, p)| port(p, Side::Output, row(i, true), PortDrag::StartWire)),
    );
    // NG-288c, NG-128b: an unwired value port has its ✕; steps and items
    // take values through their "+".
    for p in &mut ports {
        p.removable = super::stack_ports::removable(g, n, &p.name, p.side);
    }
    ports.extend(super::stack_ports::add_ports(n));
    let mut fill = crate::node_canvas::schematic_look::NODE_FILL;
    let mut text = visuals.text_color();
    if n.broken.is_some() {
        fill = crate::theme::error().gamma_multiply(0.35);
    }
    if !n.enabled || n.unplugged {
        text = text.gamma_multiply(OFF_TINT);
    }
    let mut title = match (&n.broken, n.enabled) {
        (Some(_), _) => format!("{} (failed)", n.label),
        (None, false) => format!("{} (off)", n.label),
        _ => n.label.clone(),
    };
    // What a Symmetry or Work Plane step below sets for it (NG-285).
    for note in &n.notes {
        title.push_str(&format!(" · {note}"));
    }
    // A linked mesh opens its own stack (NG-153).
    let opens = n.role == "item";
    CanvasBox {
        id: BoxId::new(&n.key),
        rect: [at.x, at.y, width, height],
        ports,
        hidden: false,
        title,
        icon: None,
        header_h: HEADER_H,
        look: BoxLook {
            fill,
            locked: n.locked,
            badge: badge(n, number),
            ..role_look(n, text)
        },
        selected,
        // Every node moves freely; where it sits isn't the order (NG-459).
        movable: true,
        opens,
        display: Display::Expanded,
        raised: false,
        banks: None,
        resize_min: None,
        value_w: value_w(n),
    }
}

/// A node's card by its role (mockup `.node.step`, `.selnode`,
/// `.falloff`, `.link`, `.locked`): the role's stripe down the header's
/// left; Base Mesh and Result a plainer header and no stripe.
pub(super) fn role_look(n: &StackNode, text: Color32) -> BoxLook {
    use crate::node_canvas::schematic_look as look;
    let stripe = match n.role {
        "step" => look::STEP_STRIPE,
        "selection" => look::SELECTION_STRIPE,
        "falloff" => look::FALLOFF_STRIPE,
        "item" => look::LINK_STRIPE,
        _ => {
            return BoxLook {
                header: Some(look::LOCKED_HEADER),
                ..look::node_look(text, None)
            };
        }
    };
    look::node_look(text, Some(stripe))
}

/// A step's place in the chain on its corner badge, "–" off it (NG-460,
/// NG-462; mockup `.ord`); none on other nodes.
pub(super) fn badge(n: &StackNode, number: Option<usize>) -> Option<Badge> {
    match number {
        Some(i) => Some(Badge::Number(i as u32 + 1)),
        None if n.role == "step" => Some(Badge::Dash),
        None => None,
    }
}

/// The level as the canvas shows it.
pub(crate) fn stack_model(
    ui: &Ui,
    g: &StackGraph,
    selected: &BTreeSet<String>,
    row: Option<&str>,
    drag: Option<&(String, Pos2)>,
    lit: &[&str],
) -> CanvasModel {
    let mut at = places(g);
    // The dragged step follows the pointer until it's let go.
    if let Some((key, to)) = drag
        && let Some(i) = g.nodes.iter().position(|n| n.key == *key)
    {
        at[i] = *to;
    }
    let boxes = g
        .nodes
        .iter()
        .zip(&at)
        .map(|(n, p)| {
            stack_box(
                ui,
                g,
                n,
                *p,
                selected.contains(&n.key) || row == Some(n.key.as_str()),
            )
        })
        .collect();
    let wires = g
        .wires
        .iter()
        .map(|w| {
            let id = wire_id(w);
            Wire {
                selected: lit.contains(&id.as_str()),
                id,
                from: PortRef::new(&w.from, &w.from_port, Side::Output),
                to: PortRef::new(&w.to, &w.to_port, Side::Input),
                colour: crate::node_canvas::port_icons::card_colour(&wire_type(g, w)),
                ..Wire::default()
            }
        })
        .collect();
    CanvasModel {
        interaction: Interaction::Edit,
        boxes,
        wires,
        ..CanvasModel::default()
    }
}

/// The type a wire carries: its source port's.
fn wire_type(g: &StackGraph, w: &StackWire) -> PortType {
    g.node(&w.from)
        .and_then(|n| n.output(&w.from_port))
        .map_or(PortType::Mesh, |p| p.ty.clone())
}

/// `node.port`.
fn address(p: &PortRef) -> String {
    format!("{}.{}", p.node.0, p.port)
}

impl Operandi {
    /// The stack level's body on the current Schematic panel.
    pub(crate) fn stack_level_body(&mut self, ui: &mut Ui) {
        let Some(item) = self.schematic.stack.item else {
            return;
        };
        let mut g = match stack_level::build(&self.editor, item) {
            Ok(g) => g,
            Err(reason) => {
                ui.weak(reason);
                self.stack_leave_if_gone();
                return;
            }
        };
        let rig = super::stack_ports::RigView::new();
        let mut columns = Columns::new(&self.editor.scene, &rig, &g);
        // The port a wire dragged out of a "+" menu would make (NG-178b).
        if let Some(wire) = &self.schematic.menu_wire {
            super::stack_ports::show_menu_port(&mut g, &self.editor.scene, &wire.from);
        }
        let g = g;
        let level = stack_level::address(item);
        let row = self.stack_selected_row(item);
        let state = &self.schematic.stack;
        let mut model = stack_model(
            ui,
            &g,
            &state.shell.selected,
            row.as_deref(),
            state.drag.as_ref(),
            &state.lit(),
        );
        super::stack_elbows::fill(&g, &state.shell.selected_elbow, &mut model);
        super::stack_ports::keep_wired(&self.editor.scene, &rig, &g, &mut model);
        columns.draw(&g, &state.lit(), &mut model);
        // NG-90a: each node shows the icon of its step or item.
        super::node_icons::add_stack_icons(
            ui,
            &self.editor.scene,
            &g.nodes,
            state.shell.zoom(),
            &mut model,
        );
        let mut style = level_style(rig_style(ui), self.wire_spread_of());
        // A selected node drags the rest of the selection (NG-210).
        style.group_moves = true;
        let accepts = |a: &PortRef, b: &PortRef| columns.accepts(&g, a, b);
        let input = CanvasInput {
            model: &model,
            style: &style,
            nav: &PresetNav(&self.input_preferences),
            accepts: &accepts,
            tool: Some(state.shell.tool(self.ui_preferences.graph_lasso)),
            outside_wire: self.schematic.menu_wire.as_ref().map(|w| w.from.clone()),
            pinned: Some(super::stack_columns::pin(ui.available_rect_before_wrap())),
        };
        let cells = self.value_cells(&model, Some(item));
        let mut edits = Vec::new();
        let mut extras = |ui: &mut Ui, f: BoxFrame| {
            columns.paint_go_in(&f);
            cells.show(ui, &f, &mut edits);
        };
        let out = (self.schematic.stack.shell).show(ui, &input, &mut extras);
        columns.placed(out.response.rect, out.transform.zoom);
        columns.hover(&out);
        self.schematic.stack.columns = Some(columns);
        self.schematic_track_menu_wire(&out);
        self.value_cells_edit(edits);
        if let Some(key) = out.hover.node.as_ref()
            && let Some(n) = g.node(&key.0)
            && let Some(reason) = &n.broken
        {
            out.response
                .clone()
                .on_hover_text(format!("Failed, passed through: {reason}"));
        }
        let over = ui.rect_contains_pointer(out.response.rect);
        // The chain wire under a step dragged alone lights up (NG-461).
        self.schematic.stack.drop_wire = self
            .schematic
            .stack
            .dragged_alone()
            .then(|| out.hover.wire.clone())
            .flatten()
            .filter(|w| super::stack_add::chain_wire(&g, w));
        self.stack_add_pressed(&g, &out);
        let at = places(&g);
        for event in out.events {
            let mut lines = Vec::new();
            self.stack_level_event(&g, &level, item, event, &mut lines);
            self.stack_run(lines);
        }
        // NG-170, NG-456: Tab over the canvas opens the Add browser, into
        // the selected wire or at the pointer. Taken before egui's focus
        // moves with it.
        if over
            && self.schematic.stack.add_to.is_none()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
        {
            let to = self.schematic.stack.tab_target(&g);
            self.stack_add_open(to, self.schematic.stack.shell.pointer);
        }
        let lines = self.stack_menu(ui, &g, &level, item);
        self.stack_run(lines);
        let lines = self.stack_channel_menu(ui);
        self.stack_run(lines);
        let lines = self.stack_feed_menu(ui, &g, &level);
        self.stack_run(lines);
        let lines = self.stack_add_browser(ui.ctx(), &g, &at, &level);
        self.stack_run(lines);
    }

    /// Runs one gesture's lines as one undo step (a linked wire moved to
    /// another input unlinks it there and links it here).
    pub(super) fn stack_run(&mut self, lines: Vec<String>) {
        let aside = self.graph_tool_aside(&lines);
        let mark = self.editor.history_mark();
        for line in &lines {
            self.execute(line);
            if self.last_failure.is_some() {
                break;
            }
        }
        if self.editor.steps_since(mark) > 1 {
            operandi_core::command_exec::fold_steps(&mut self.editor, mark, "Move Mesh Link");
        }
        self.graph_tool_back(aside);
        self.stack_leave_if_gone();
    }

    /// A level whose stack is gone (all of it frozen or deleted, here or
    /// in the list, or the item deleted) goes back out to the page it
    /// came from: there is nothing left to show (Sylvain, 2026-12-19).
    fn stack_leave_if_gone(&mut self) {
        let Some(item) = self.schematic.stack.item else {
            return;
        };
        let current = self.schematics.current();
        let on_level = self
            .schematics
            .get(current)
            .is_some_and(|s| s.domain == crate::nodes::schematic_instances::Domain::Stack);
        if on_level && stack_level::build(&self.editor, item).is_err() {
            self.schematic.stack.menu = None;
            self.execute(crate::nodes::schematic_editor::LEVEL_UP);
        }
    }

    /// A click on a selection or falloff node picks its row in the Mesh
    /// Operations list, so Properties shows its item (NG-287b). One that
    /// several steps read is picked on the step already shown, else on
    /// the first that reads it.
    fn stack_input_clicked(&mut self, g: &StackGraph, item: u64, key: &str) {
        let reads =
            |c: &&StackChain| (c.ids.iter()).any(|id| stack_level::chain_key(c.port, *id) == key);
        let shown = self.editor.meshop_row.and_then(|r| r.op);
        let chains = || g.chains.iter().filter(reads);
        let Some(chain) = chains()
            .find(|c| Some(c.op) == shown)
            .or_else(|| chains().next())
        else {
            return;
        };
        let Some(id) = key.rsplit(':').next().and_then(|i| i.parse::<u64>().ok()) else {
            return;
        };
        if self.editor.stack_owner().map(|i| i.id) != Some(item) {
            self.execute(&format!("select.item {item}"));
        }
        let op = OpRef { item, op: chain.op };
        if chain.port != stack_level::SELECTION {
            self.pick_op_falloff(op, id);
            return;
        }
        // The row's place counts the empty rows the chain leaves out.
        let row = self
            .stack_op(op)
            .and_then(|o| o.selection.iter().position(|l| l.item == id));
        if let Some(n) = row {
            self.pick_op_selection(op, n);
        }
    }

    /// An event of the level's own canvas: selecting first, as every
    /// level does (`LevelShell`), then what the stack does with it.
    pub(super) fn stack_level_event(
        &mut self,
        g: &StackGraph,
        level: &str,
        item: u64,
        event: CanvasEvent,
        lines: &mut Vec<String>,
    ) {
        let event = self.schematic.stack.shell.take_selection(event);
        // The columns are no node: a box round everything leaves them out.
        self.schematic.stack.shell.selected.remove(COLUMNS);
        match event {
            Some(event) => self.stack_event(g, level, item, event, lines),
            // A box or lasso selected: its row shows, as a click's does.
            None => self.stack_show_picked(g, item, None, lines),
        }
    }

    pub(super) fn stack_event(
        &mut self,
        g: &StackGraph,
        level: &str,
        item: u64,
        event: CanvasEvent,
        lines: &mut Vec<String>,
    ) {
        if self.stack_elbow_event(g, &event, lines) {
            return;
        }
        let Some(event) = self.stack_column_event(g, level, event, lines) else {
            return;
        };
        match event {
            CanvasEvent::WireDropped {
                from,
                drop: WireDrop::Compatible { to } | WireDrop::Incompatible { to },
                ..
            } if self.stack_add_dropped(g, level, &from, &to) => {}
            CanvasEvent::WireDropped { from, lifted, drop } => match (drop, lifted) {
                (WireDrop::Compatible { to } | WireDrop::Incompatible { to }, lifted) => {
                    // A linked wire taken off one item input and let go on
                    // another leaves the first (the chain just moves).
                    if let Some(old) = lifted.filter(|l| l.port != MESH && *l != to) {
                        lines.push(format!(
                            "operandi.graph.disconnect level:{level} from:{} to:{}",
                            address(&from),
                            address(&old)
                        ));
                    }
                    // A wire drawn from an input runs the other way.
                    let (a, b) = if from.side == Side::Input {
                        (to, from)
                    } else {
                        (from, to)
                    };
                    lines.push(format!(
                        "operandi.graph.connect level:{level} from:{} to:{}",
                        address(&a),
                        address(&b)
                    ));
                }
                (WireDrop::Empty, Some(at)) => lines.push(format!(
                    "operandi.graph.disconnect level:{level} from:{} to:{}",
                    address(&from),
                    address(&at)
                )),
                // NG-173: a chain wire let go on empty space adds a step
                // there.
                (WireDrop::Empty, None) => {
                    if let Some(after) = super::stack_add::after_for_wire(g, &from) {
                        self.stack_add_open(
                            AddTo::After(after),
                            self.schematic.stack.shell.pointer,
                        );
                    }
                }
                _ => {}
            },
            CanvasEvent::BoxMoved { id, to } => {
                self.schematic.stack.drag = Some((id.0, Pos2::new(to[0], to[1])));
            }
            CanvasEvent::MovedWith { boxes, end } => {
                let boxes = boxes.into_iter().filter(|_| end == MoveEnd::Finished);
                self.schematic.stack.moved_with =
                    boxes.map(|(id, _, to)| (id.0, Pos2::from(to))).collect();
            }
            CanvasEvent::MoveEnded { id, to, end, .. } => {
                self.schematic.stack.drag = None;
                let onto = self.schematic.stack.drop_wire.take();
                let with = std::mem::take(&mut self.schematic.stack.moved_with);
                if end == MoveEnd::Finished && !with.is_empty() {
                    // A selection keeps where it was let go, in one step.
                    let moved = std::iter::once((id.0, Pos2::from(to))).chain(with);
                    lines.push(super::stack_add::place_line(level, moved));
                } else if end == MoveEnd::Finished {
                    lines.extend(super::stack_add::drop_lines(
                        g,
                        level,
                        &id.0,
                        Pos2::new(to[0], to[1]),
                        onto.as_deref(),
                    ));
                }
            }
            CanvasEvent::Clicked(hits)
                if self.stack_add_clicked(g, &hits, self.schematic.stack.shell.pointer) => {}
            // NG-128b: the ✕ beside an unwired value port unmaps it.
            CanvasEvent::RemovePort(port) => lines.push(Self::stack_remove_port(level, &port)),
            CanvasEvent::Clicked(hits) => {
                let shell = &mut self.schematic.stack.shell;
                // A wire alone under the click selects it (NG-456).
                let wire = hits.wire.filter(|_| hits.node.is_none());
                let node = hits.node.map(|n| n.0);
                shell.clicked(node.clone(), wire);
                if let Some(node) = node {
                    self.stack_show_picked(g, item, Some(&node), lines);
                }
            }
            // A cut line (NG-184a, middle-drag) disconnects the wires it
            // crossed, as Delete does a selected one (Sylvain's QA).
            CanvasEvent::Cut { wires } => {
                let columns = self.schematic.stack.columns.as_ref();
                lines.extend(stack_wires_delete(g, level, &wires, columns));
            }
            CanvasEvent::DeleteKey { .. } => self.stack_delete_selected(g, level, lines),
            // A node's menu on a node; on a chain wire or empty canvas the
            // Add browser opens straight away (NG-457, NG-458).
            CanvasEvent::ContextMenu { hits, page, screen } => match (hits.node, hits.wire) {
                (Some(n), _) => self.schematic.stack.menu = Some((Some(n.0), screen)),
                (None, Some(w)) if super::stack_add::chain_wire(g, &w) => {
                    self.stack_add_open(AddTo::Into(w), screen);
                }
                _ => self.stack_add_open(AddTo::At(page), screen),
            },
            _ => {}
        }
    }

    /// Picks the row of what the graph has selected, so the 3D view and
    /// Properties show it (NG-287, NG-287b): `clicked` while it stays
    /// selected, else the row already picked, else the first selected.
    fn stack_show_picked(
        &mut self,
        g: &StackGraph,
        item: u64,
        clicked: Option<&str>,
        lines: &mut Vec<String>,
    ) {
        let selected = &self.schematic.stack.shell.selected;
        let row = self.stack_selected_row(item);
        let key = clicked.filter(|k| selected.contains(*k)).map(str::to_owned);
        let Some(key) = key.or_else(|| {
            let kept = row.is_some_and(|r| selected.contains(&r));
            selected.iter().find(|_| !kept).cloned()
        }) else {
            return;
        };
        let row = match g.node(&key).map(|n| n.role) {
            Some("step") => format!("op:{item}:{}", &key[3..]),
            Some("base") => format!("op:{item}:base"),
            _ => return self.stack_input_clicked(g, item, &key),
        };
        // Node graph 4.12: the step's mesh becomes the active item first,
        // so Properties shows the step (or, for Base Mesh, the mesh), as
        // picking the mesh then its row in the list does; a mesh already
        // active keeps the rest of the selection.
        if self.editor.stack_owner().map(|i| i.id) != Some(item) {
            lines.push(format!("select.item {item}"));
        }
        lines.push(format!("select.item item:{row}"));
    }

    /// Delete: the selected wires and nodes, as one undo step. Base Mesh
    /// and Result stay when others go with them; alone, they refuse.
    fn stack_delete_selected(&mut self, g: &StackGraph, level: &str, lines: &mut Vec<String>) {
        let shell = &mut self.schematic.stack.shell;
        let mut keys: Vec<String> = std::mem::take(&mut shell.selected).into_iter().collect();
        let locked = |k: &String| {
            g.node(k)
                .is_some_and(|n| matches!(n.role, "base" | "result"))
        };
        if !keys.iter().all(locked) {
            keys.retain(|k| !locked(k));
        }
        // A deleted node takes its wires along.
        let gone = |id: &String| {
            let w = super::stack_add::wire(g, id);
            w.is_some_and(|w| keys.contains(&w.from) || keys.contains(&w.to))
        };
        let wires: Vec<String> = std::mem::take(&mut shell.selected_wires)
            .into_iter()
            .filter(|id| !gone(id))
            .collect();
        let columns = self.schematic.stack.columns.as_ref();
        lines.extend(stack_wires_delete(g, level, &wires, columns));
        if !keys.is_empty() {
            lines.push(format!(
                "operandi.graph.delete level:{level} nodes:{{{}}}",
                keys.join(",")
            ));
        }
    }

    /// The Mesh Stack panel's Graph button: the Schematic, showing
    /// `item`'s stack level.
    pub(crate) fn stack_open_graph(&mut self, item: u64) {
        let docked = self.registry_panel_open(crate::panel_registry::PanelKind::Schematic);
        if !docked && !self.schematic.open {
            self.execute("operandi.rig.schematicView");
        }
        self.execute(&format!("operandi.graph.openLevel level:stack:{item}"));
    }

    /// The node of the Mesh Stack row selected on `item`, by key.
    pub(super) fn stack_selected_row(&self, item: u64) -> Option<String> {
        let row = self.editor.meshop_row.filter(|r| r.item == item)?;
        Some(match row.op {
            Some(op) => stack_level::op_key(op),
            None => stack_level::BASE.to_owned(),
        })
    }
}

/// The lines deleting (or cutting) `wires`, elbows and all. The chain's
/// last wire, into Result, stays (NG-462): among others it is left out,
/// so that its refusal doesn't stop them.
fn stack_wires_delete(
    g: &StackGraph,
    level: &str,
    wires: &[String],
    columns: Option<&Columns>,
) -> Vec<String> {
    let last = |id: &String| {
        super::stack_add::wire(g, id).is_some_and(|w| w.to == RESULT && w.to_port == MESH)
    };
    let only_last = wires.iter().all(last);
    let mut lines = Vec::new();
    for id in wires.iter().filter(|id| only_last || !last(id)) {
        if let Some(own) = columns.and_then(|c| c.wire_delete(g, level, id)) {
            lines.extend(own);
            continue;
        }
        lines.extend(super::stack_elbows::clear(g, id));
        lines.extend(stack_wire_delete(g, level, id));
    }
    lines
}

/// The line deleting (or cutting) wire `id` of a stack level runs: a
/// frame's value stretch unmaps the value (`stack_value_wires`), any
/// other wire disconnects.
fn stack_wire_delete(g: &StackGraph, level: &str, id: &str) -> Option<String> {
    if let Some(line) = super::stack_value_wires::bank_unmap(level, id) {
        return Some(line);
    }
    let w = super::stack_add::wire(g, id)?;
    Some(format!(
        "operandi.graph.disconnect level:{level} from:{}.{} to:{}.{}",
        w.from, w.from_port, w.to, w.to_port
    ))
}
