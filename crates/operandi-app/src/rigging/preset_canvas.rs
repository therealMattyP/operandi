//! A tool preset's graph on the Schematic panel, the level
//! `preset:<id>` (node graph plan 5.2, #1732; spec page 05 section 5,
//! NG-289..299). The graph is a second view of the preset's row, as the
//! Tool Presets form is (NG-294): each frame it is built from the row
//! (`operandi_core::tool_preset_graph`), and every edit saves the whole
//! row with `operandi.toolPreset.save`, one undo step (NG-299).
//!
//! - Tool → layers in pipe order → Preset, laid out along a row; a falloff
//!   layer's falloff node sits under it (NG-290, NG-291, NG-296);
//! - each value is a row of its node, its name (orange when exposed) and
//!   its value, which edits in place (NG-95, `preset_values.rs`); click the
//!   row's port to expose it (NG-292, NG-297);
//! - drop a layer on a chain wire to move it there; right-click empty
//!   space (end of the chain) or a chain wire (into it), or Tab, for the
//!   Add menu of the slots not used yet; Delete removes the selected
//!   layer (NG-297);
//! - wires come from the recipe: dragging one from a port is refused with
//!   the reason (NG-293);
//! - a factory preset's graph is read only, with Duplicate (NG-298).
//!
//! A user preset keeps where its nodes sit (`layout`); moving, adding or
//! removing a layer lays the chain out again (NG-296).

use super::schematic_canvas::{PresetNav, rig_style};
use crate::node_canvas::canvas::{BoxFrame, CanvasInput};
use crate::node_canvas::elbow_edit::{ElbowEdit, elbow_edit};
use crate::node_canvas::events::{CanvasEvent, MoveEnd};
use crate::node_canvas::model::{
    Badge, BoxId, BoxLook, CanvasBox, CanvasModel, Display, Interaction, Port, PortDrag, PortRef,
    Side, Wire,
};
use crate::nodes::schematic_level::{FitWords, LevelShell, level_style};
use crate::unavailable::Gate;
use crate::*;
use eframe::egui::Pos2;
use operandi_core::nodes::graph_model::PortType;
use operandi_core::tool_preset_graph::{self as pg, PresetGraph, PresetNode, Role};
use operandi_core::tool_preset_user::{self as user, Table, Value};

/// A box's least width, in page units (mockup `NW`).
pub(super) const BOX_W: f32 = 176.;
/// The header's height, in page units.
const HEADER_H: f32 = 24.;
/// A row's height: the rig's (NG-75).
const ROW_H: f32 = 20.75;
/// From one chain node's right edge to the next one's left.
const GAP_X: f32 = 60.;
/// From a falloff layer's bottom to its falloff node's top.
const FALLOFF_GAP: f32 = 50.;
/// A value row's port name: this, then its key (`v:falloff.shape`).
pub(super) const VALUE: &str = "v:";
/// A chain wire's id: this, then its place.
const CHAIN_WIRE: &str = "chain:";

/// One Schematic panel's preset level state (parked with the panel).
#[derive(Default)]
pub(crate) struct PresetLevel {
    /// The preset shown, by id.
    pub(crate) id: Option<String>,
    /// Canvas, view, selection (one node or one chain wire, NG-456) and
    /// pointer, as every level keeps them.
    pub(crate) shell: LevelShell,
    /// The box being dragged and its top-left corner, in page units.
    drag: Option<(String, Pos2)>,
    /// The chain wire a dragged layer is over: where it goes (NG-297).
    pub(super) drop_wire: Option<usize>,
    /// The open Add menu: the chain wire it adds into (`None`: the end),
    /// and where it opened on screen.
    pub(crate) menu: Option<(Option<usize>, Pos2)>,
    /// The value row being edited, and where its editor opened.
    pub(crate) edit: Option<(String, Pos2)>,
    /// A number being typed or dragged in the value editor, saved when
    /// the drag or the typing ends (one undo step).
    number: Option<f64>,
    /// The nodes that moved along with the dragged one (NG-210), saved
    /// with it as one undo step.
    moved_with: Vec<(String, [f32; 2])>,
    /// A number being dragged in its cell: its key and value now, saved
    /// when the drag ends (one undo step).
    pub(super) dragged: Option<(String, f64)>,
    /// An edit was just refused on a factory preset: its banner lights up.
    pub(super) refused: bool,
    /// Until when the banner stays lit, in egui's time.
    lit_until: f64,
}

/// How long a refused edit keeps the read-only banner lit, in seconds.
const BANNER_LIT: f64 = 3.;

/// The toolbar's Fit group on a preset level, which selects one node.
const FIT_WORDS: FitWords = FitWords {
    select_first: "Select a node first",
    fit_selected: "Fit Selected: frame the selected node (Frame Selection)",
};

impl PresetLevel {
    /// The selected chain wire, by place (NG-456).
    pub(crate) fn selected_wire(&self) -> Option<usize> {
        self.shell
            .selected_wires
            .iter()
            .find_map(|w| chain_place(w))
    }

    /// Show preset `id`: a fresh view, fitted on first show.
    pub(crate) fn open(&mut self, id: &str) {
        if self.id.as_deref() != Some(id) {
            *self = Self {
                id: Some(id.to_owned()),
                ..Self::default()
            };
        }
    }
}

/// A node's box height: its header and a row per port or note.
fn box_height(n: &PresetNode) -> f32 {
    let ports = usize::from(n.chain.0 || n.chain.1) + usize::from(n.falloff);
    let rows = ports + n.rows.len() + n.notes.len();
    HEADER_H + ROW_H * rows.max(1) as f32
}

/// Where each node sits: its saved place, else the chain along a row and
/// the falloff node under its layer (NG-296).
fn places(g: &PresetGraph, table: &Table) -> Vec<Pos2> {
    let mut x = 0.;
    let mut at: Vec<Pos2> = Vec::new();
    for n in &g.nodes {
        let p = if n.role == Role::Falloff {
            let layer = g
                .nodes
                .iter()
                .zip(&at)
                .find(|(m, _)| m.falloff && m.role == Role::Layer);
            layer.map_or(Pos2::new(x, 200.), |(m, p)| {
                Pos2::new(
                    p.x - (BOX_W + GAP_X) / 2.,
                    p.y + box_height(m) + FALLOFF_GAP,
                )
            })
        } else {
            let p = Pos2::new(x, 0.);
            x += super::preset_values::box_width(n) + GAP_X;
            p
        };
        at.push(pg::place(table, &n.key).map_or(p, |[x, y]| Pos2::new(x, y)));
    }
    at
}

/// A value's port type, for its icon: an on/off, a number, else a choice.
fn value_type(table: &Table, key: &str) -> PortType {
    match pg::value(table, key) {
        Some(Value::Boolean(_)) => PortType::Boolean,
        Some(Value::Float(_) | Value::Integer(_)) => PortType::Number,
        _ => PortType::Integer,
    }
}

fn port(name: &str, label: String, side: Side, row: usize, ty: &PortType, why: &str) -> Port {
    let (colour, shape) = crate::node_canvas::port_icons::card_look(ty);
    Port {
        name: name.to_owned(),
        side,
        y: HEADER_H + ROW_H * (row as f32 + 0.5),
        label: Some(label),
        colour,
        shape,
        drag: PortDrag::Refuse(why.to_owned()),
        declared: true,
        ..Port::default()
    }
}

fn preset_box(
    ui: &Ui,
    g: &PresetGraph,
    table: &Table,
    n: &PresetNode,
    at: Pos2,
    selected: bool,
) -> CanvasBox {
    let why = if g.editable {
        pg::STRAIGHT_CHAIN
    } else {
        pg::READ_ONLY
    };
    let mut ports = Vec::new();
    if n.chain.0 {
        ports.push(port(
            pg::CHAIN,
            pg::CHAIN.into(),
            Side::Input,
            0,
            &PortType::Tool,
            why,
        ));
    }
    if n.chain.1 {
        ports.push(port(
            pg::CHAIN,
            pg::CHAIN.into(),
            Side::Output,
            0,
            &PortType::Tool,
            why,
        ));
    }
    let mut row = usize::from(n.chain.0 || n.chain.1);
    if n.falloff {
        let side = if n.role == Role::Falloff {
            Side::Output
        } else {
            Side::Input
        };
        ports.push(port(
            "falloff",
            "falloff".into(),
            side,
            row,
            &PortType::Falloff,
            why,
        ));
        row += 1;
    }
    for (i, r) in n.rows.iter().enumerate() {
        let ty = value_type(table, &r.key);
        let mut p = port(
            &format!("{VALUE}{}", r.key),
            r.label.clone(),
            Side::Input,
            row + i,
            &ty,
            why,
        );
        if r.exposed {
            p.label_colour = Some(crate::node_canvas::schematic_look::MARK);
        }
        ports.push(p);
    }
    let stripe = match n.role {
        Role::Layer => Some(crate::node_canvas::schematic_look::STEP_STRIPE),
        Role::Falloff => Some(crate::node_canvas::schematic_look::FALLOFF_STRIPE),
        Role::Tool => Some(crate::node_canvas::schematic_look::LINK_STRIPE),
        Role::Preset => None,
    };
    let mut look = crate::node_canvas::schematic_look::node_look(ui.visuals().text_color(), stripe);
    if n.role == Role::Preset {
        look.header = Some(crate::node_canvas::schematic_look::LOCKED_HEADER);
    }
    CanvasBox {
        id: BoxId::new(&n.key),
        rect: [
            at.x,
            at.y,
            super::preset_values::box_width(n),
            box_height(n),
        ],
        ports,
        hidden: false,
        title: n.label.clone(),
        icon: None,
        header_h: HEADER_H,
        look: BoxLook {
            fill: crate::node_canvas::schematic_look::NODE_FILL,
            locked: !g.editable,
            badge: n.place.map(|p| Badge::Number(p as u32)),
            ..look
        },
        selected,
        movable: g.editable,
        opens: false,
        display: Display::Expanded,
        raised: false,
        banks: None,
        resize_min: None,
        value_w: super::preset_values::value_width(n),
    }
}

/// The level as the canvas shows it.
pub(crate) fn preset_model(
    ui: &Ui,
    g: &PresetGraph,
    table: &Table,
    state: &PresetLevel,
) -> CanvasModel {
    let mut at = places(g, table);
    if let Some((key, to)) = &state.drag
        && let Some(i) = g.nodes.iter().position(|n| n.key == *key)
    {
        at[i] = *to;
    }
    let boxes = g
        .nodes
        .iter()
        .zip(&at)
        .map(|(n, p)| preset_box(ui, g, table, n, *p, state.shell.selected.contains(&n.key)))
        .collect();
    let lit = [state.selected_wire(), state.drop_wire];
    let wires = g
        .wires
        .iter()
        .map(|w| Wire {
            elbows: pg::elbows(table, &pg::elbow_key(w)),
            selected_elbow: state
                .shell
                .selected_elbow
                .as_ref()
                .filter(|(key, _)| *key == pg::elbow_key(w))
                .map(|(_, i)| *i),
            id: wire_id(w),
            selected: w.chain.is_some() && lit.contains(&w.chain),
            from: PortRef::new(&w.from, w.port, Side::Output),
            to: PortRef::new(&w.to, w.port, Side::Input),
            colour: crate::node_canvas::port_icons::card_colour(&PortType::Tool),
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

fn wire_id(w: &pg::PresetWire) -> String {
    match w.chain {
        Some(n) => format!("{CHAIN_WIRE}{n}"),
        None => "falloff".into(),
    }
}

/// A chain wire's place, from its id.
fn chain_place(id: &str) -> Option<usize> {
    id.strip_prefix(CHAIN_WIRE)?.parse().ok()
}

impl Operandi {
    /// The preset level's body on the current Schematic panel.
    pub(crate) fn preset_level_body(&mut self, ui: &mut Ui) {
        let Some(id) = self.schematic.preset.id.clone() else {
            return;
        };
        let (Some(table), Ok(g)) = (user::source(&id), pg::build(&id)) else {
            ui.weak(format!("No tool preset called {id}"));
            return;
        };
        if !g.editable {
            self.preset_read_only_banner(ui, &id);
        }
        let model = preset_model(ui, &g, &table, &self.schematic.preset);
        let mut style = level_style(rig_style(ui), self.wire_spread_of());
        // A selected node drags the rest of the selection (NG-210).
        style.group_moves = true;
        style.locked_drag = (!g.editable).then_some(pg::READ_ONLY);
        let accepts = |_: &PortRef, _: &PortRef| false;
        let input = CanvasInput {
            model: &model,
            style: &style,
            nav: &PresetNav(&self.input_preferences),
            accepts: &accepts,
            tool: Some(
                self.schematic
                    .preset
                    .shell
                    .tool(self.ui_preferences.graph_lasso),
            ),
            outside_wire: None,
            pinned: None,
        };
        let cells = super::preset_values::cells(&g, &table, &model, &self.schematic.preset);
        let mut edits = Vec::new();
        let mut extras = |ui: &mut Ui, f: BoxFrame| cells.show(ui, &f, &mut edits);
        let state = &mut self.schematic.preset;
        let out = state.shell.show(ui, &input, &mut extras);
        let over = ui.rect_contains_pointer(out.response.rect);
        // The chain wire under a dragged layer lights up (NG-297).
        let dragging_layer = state
            .drag
            .as_ref()
            .is_some_and(|(k, _)| k.starts_with("layer:"));
        state.drop_wire = out
            .hover
            .wire
            .as_deref()
            .filter(|_| dragging_layer)
            .and_then(chain_place);
        paint_notes(ui, &g, &table, &self.schematic.preset, out.transform);
        for event in out.events {
            if let Some(event) = self.schematic.preset.shell.take_selection(event) {
                self.preset_event(&g, &table, event);
            }
        }
        for (key, edit) in edits {
            self.preset_cell_edit(&g, &table, &key, edit);
        }
        // NG-297: Tab opens the Add menu, into the selected wire or at the end.
        if over
            && self.schematic.preset.menu.is_none()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
        {
            let into = self.schematic.preset.selected_wire();
            self.preset_open_menu(&g, into, self.schematic.preset.shell.pointer);
        }
        self.preset_add_menu(ui, &g, &table);
        self.preset_value_editor(ui, &g, &table);
    }

    /// A refused edit on a factory preset: says why, and lights the banner
    /// with its Duplicate button (NG-298).
    pub(super) fn preset_refuse(&mut self) {
        self.status = pg::READ_ONLY.into();
        self.schematic.preset.refused = true;
    }

    /// NG-298: a factory preset's banner, with Duplicate. It lights up for
    /// a moment when an edit is refused, so the refusal is seen where the
    /// person is looking (Sylvain's QA, 2026-12-27).
    fn preset_read_only_banner(&mut self, ui: &mut Ui, id: &str) {
        let now = ui.input(|i| i.time);
        let state = &mut self.schematic.preset;
        if std::mem::take(&mut state.refused) {
            state.lit_until = now + BANNER_LIT;
        }
        let left = state.lit_until - now;
        let lit = left > 0.;
        let mark = crate::node_canvas::schematic_look::MARK;
        let (fill, text) = if lit {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(left));
            (mark, Color32::BLACK)
        } else {
            (Color32::TRANSPARENT, mark)
        };
        egui::Frame::new().fill(fill).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(text, pg::READ_ONLY);
                if ui
                    .button("Duplicate")
                    .on_hover_text("Make your own editable copy\noperandi.toolPreset.duplicate")
                    .clicked()
                {
                    self.execute(&format!("operandi.toolPreset.duplicate preset:{id}"));
                    if let Some(copy) = self.tool_presets.selected.clone() {
                        self.preset_show(&copy);
                    }
                }
                ui.allocate_space(vec2(ui.available_width(), 0.));
            });
        });
    }

    /// Saves `table` as preset `id`'s row: one undo step (NG-299), the
    /// line the form's edits save with (UIC-01).
    pub(super) fn preset_save(&mut self, id: &str, table: &Table) {
        let json = serde_json::to_string(table).unwrap_or_default();
        self.execute(&format!("operandi.toolPreset.save preset:{id} row:{json}"));
        // An edit of the label may rename the row; the level follows it.
        if let Some(new_id) = table.get("id").and_then(|v| v.as_str())
            && new_id != id
            && user::is_user(new_id)
        {
            self.schematic.preset.id = Some(new_id.to_owned());
        }
    }

    /// Changes `table` with `change` and saves it, or says why not.
    pub(super) fn preset_change(
        &mut self,
        g: &PresetGraph,
        table: &Table,
        change: impl FnOnce(&mut Table) -> std::result::Result<(), String>,
    ) {
        if !g.editable {
            self.preset_refuse();
            return;
        }
        let mut t = table.clone();
        match change(&mut t) {
            Ok(()) if t != *table => self.preset_save(&g.id, &t),
            Ok(()) => {}
            Err(e) => self.status = e,
        }
    }

    /// A test's edit of preset `id`, the way a gesture makes one.
    #[cfg(test)]
    pub(super) fn preset_change_for_test(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut Table) -> std::result::Result<(), String>,
    ) {
        let g = pg::build(id).unwrap();
        let table = user::source(id).unwrap();
        self.preset_change(&g, &table, change);
    }

    /// An elbow's gesture (NG-130c); true for an event handled here.
    fn preset_elbow_event(&mut self, g: &PresetGraph, table: &Table, event: &CanvasEvent) -> bool {
        let state = &mut self.schematic.preset;
        let saved = |id: &str| {
            let w = g.wires.iter().find(|w| wire_id(w) == id)?;
            let key = pg::elbow_key(w);
            let points = pg::elbows(table, &key);
            Some((key, points))
        };
        let at = Some(state.shell.pointer_page);
        let named = |key: &str| Some(pg::elbows(table, key));
        let edit = elbow_edit(event, &mut state.shell.selected_elbow, at, saved, named);
        if edit != ElbowEdit::None && matches!(event, CanvasEvent::Clicked(_)) {
            state.shell.select_only(None, None);
        }
        if let ElbowEdit::Set(key, points) = &edit {
            self.preset_change(g, table, |t| {
                pg::set_elbows(t, key, points);
                Ok(())
            });
        }
        edit != ElbowEdit::None
    }

    pub(super) fn preset_event(&mut self, g: &PresetGraph, table: &Table, event: CanvasEvent) {
        if self.preset_elbow_event(g, table, &event) {
            return;
        }
        match event {
            CanvasEvent::BoxMoved { id, to } => {
                self.schematic.preset.drag = Some((id.0, Pos2::new(to[0], to[1])));
            }
            CanvasEvent::MovedWith { boxes, end } => {
                self.schematic.preset.moved_with = if end == MoveEnd::Finished {
                    boxes.into_iter().map(|(id, _, to)| (id.0, to)).collect()
                } else {
                    vec![]
                };
            }
            CanvasEvent::MoveEnded { id, to, end, .. } => {
                self.schematic.preset.drag = None;
                let onto = self.schematic.preset.drop_wire.take();
                let with = std::mem::take(&mut self.schematic.preset.moved_with);
                if end != MoveEnd::Finished {
                    return;
                }
                let key = id.0;
                // A layer dropped alone on a chain wire goes there (NG-297);
                // anything else keeps where it was let go, as one step.
                match (key.strip_prefix("layer:"), onto) {
                    (Some(slot), Some(place)) if with.is_empty() => {
                        let slot = slot.to_owned();
                        self.preset_change(g, table, |t| pg::move_layer(t, &slot, place));
                    }
                    _ => self.preset_change(g, table, |t| {
                        pg::set_place(t, &key, to);
                        for (k, at) in &with {
                            pg::set_place(t, k, *at);
                        }
                        Ok(())
                    }),
                }
            }
            CanvasEvent::Cut { wires } if !wires.is_empty() => {
                // A preset's wires come from its recipe (NG-293).
                if g.editable {
                    self.status = pg::STRAIGHT_CHAIN.into();
                } else {
                    self.preset_refuse();
                }
            }
            CanvasEvent::Clicked(hits) => {
                let state = &mut self.schematic.preset;
                let wire = hits
                    .wire
                    .clone()
                    .filter(|w| hits.node.is_none() && chain_place(w).is_some());
                let node = hits.node.as_ref().map(|n| n.0.clone());
                state.shell.clicked(node, wire);
                state.menu = None;
                state.number = None;
                state.edit = hits
                    .port
                    .and_then(|p| p.port.strip_prefix(VALUE).map(str::to_owned))
                    .map(|key| (key, state.shell.pointer));
            }
            CanvasEvent::ContextMenu { hits, screen, .. } => {
                if !g.editable {
                    self.preset_refuse();
                } else if hits.node.is_none() {
                    let into = hits.wire.as_deref().and_then(chain_place);
                    self.preset_open_menu(g, into, screen);
                }
            }
            CanvasEvent::DeleteKey { .. } => self.preset_delete(g, table),
            CanvasEvent::Refused(_) if !g.editable => self.preset_refuse(),
            CanvasEvent::Refused(why) => self.status = why,
            _ => {}
        }
    }

    /// Delete: the selected layers, a falloff layer's node with it
    /// (NG-297), as one undo step. The Tool and Preset nodes stay.
    fn preset_delete(&mut self, g: &PresetGraph, table: &Table) {
        // Read only: the selection stays as it is.
        if !g.editable {
            self.preset_refuse();
            return;
        }
        let selected = &self.schematic.preset.shell.selected;
        let mut slots: Vec<String> = Vec::new();
        let mut ends = false;
        for key in selected {
            match g.node(key).map(|n| n.role) {
                Some(Role::Layer) => slots.push(key.trim_start_matches("layer:").to_owned()),
                Some(Role::Falloff) => slots.push("falloff".to_owned()),
                Some(_) => ends = true,
                None => {}
            }
        }
        if slots.is_empty() {
            if ends {
                self.status =
                    "The Tool and Preset nodes are the chain's two ends: they stay".into();
            }
            return;
        }
        slots.dedup();
        self.schematic.preset.shell.select_only(None, None);
        self.preset_change(g, table, |t| {
            for slot in &slots {
                // A falloff layer's node may already be gone with it.
                if pg::layers(t)
                    .iter()
                    .any(|l| l.get("slot").and_then(|v| v.as_str()) == Some(slot))
                {
                    pg::remove_layer(t, slot)?;
                }
            }
            Ok(())
        });
    }

    fn preset_open_menu(&mut self, g: &PresetGraph, into: Option<usize>, at: Pos2) {
        if g.editable {
            self.schematic.preset.menu = Some((into, at));
        } else {
            self.preset_refuse();
        }
    }

    /// The Add menu: the slots the recipe doesn't use yet (NG-297).
    fn preset_add_menu(&mut self, ui: &Ui, g: &PresetGraph, table: &Table) {
        let Some((into, at)) = self.schematic.preset.menu else {
            return;
        };
        let used: Vec<String> = pg::layers(table)
            .iter()
            .filter_map(|l| l.get("slot").and_then(|v| v.as_str()).map(str::to_owned))
            .collect();
        let mut picked = None;
        let mut close = false;
        egui::Area::new(egui::Id::new("preset_level_menu"))
            .fixed_pos(at)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.weak(if into.is_some() {
                        "Add a layer into this wire"
                    } else {
                        "Add a layer (end of the chain)"
                    });
                    let mut any = false;
                    for (slot, name) in pg::SLOTS {
                        if used.iter().any(|u| u == slot) {
                            continue;
                        }
                        any = true;
                        if ui.button(name).clicked() {
                            picked = Some(slot);
                        }
                    }
                    if !any {
                        ui.weak("Every slot is used: one layer per slot");
                    }
                    ui.separator();
                    close = ui.button("Cancel").clicked();
                });
            });
        if let Some(slot) = picked {
            self.schematic.preset.menu = None;
            self.preset_change(g, table, |t| pg::add_layer(t, slot, into));
        } else if close || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.schematic.preset.menu = None;
        }
    }

    /// The clicked value's editor: its value and whether it is exposed
    /// (NG-292, NG-297). Each change is one undo step.
    fn preset_value_editor(&mut self, ui: &Ui, g: &PresetGraph, table: &Table) {
        let Some((key, at)) = self.schematic.preset.edit.clone() else {
            return;
        };
        let Some(old) = pg::value(table, &key) else {
            self.schematic.preset.edit = None;
            return;
        };
        let name = key.split_once('.').map_or(key.as_str(), |(_, n)| n);
        let exposed = pg::exposed(table).contains(&key);
        let mut new_value = None;
        let mut expose = false;
        let mut close = false;
        let number = &mut self.schematic.preset.number;
        egui::Area::new(egui::Id::new("preset_value_editor"))
            .fixed_pos(at)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    let why = (!g.editable).then_some(pg::READ_ONLY);
                    ui.gated_ui(why, |ui| {
                        ui.strong(pg::value_name(name));
                        new_value = value_widget(ui, name, &old, number);
                        let mut on = exposed;
                        expose = ui
                            .checkbox(&mut on, "Exposed")
                            .on_hover_text("Shown on the preset's own panel when it runs (NG-292)")
                            .changed();
                    });
                    if !g.editable {
                        ui.weak(pg::READ_ONLY);
                    }
                    close = ui.button("Close").clicked();
                });
            });
        if let Some(v) = new_value {
            self.preset_change(g, table, |t| pg::set_value(t, &key, v));
        }
        if expose {
            self.preset_change(g, table, |t| {
                pg::toggle_exposed(t, &key);
                Ok(())
            });
        }
        if close || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.schematic.preset.edit = None;
            self.schematic.preset.number = None;
        }
    }

    /// Shows preset `id` on the current Schematic panel (NG-295).
    pub(crate) fn preset_show(&mut self, id: &str) {
        self.execute(&format!("operandi.graph.openLevel level:preset:{id}"));
    }

    /// The Tool Presets form's Graph button: the Schematic, showing `id`.
    pub(crate) fn tool_preset_open_graph(&mut self, id: &str) {
        let docked = self.registry_panel_open(crate::panel_registry::PanelKind::Schematic);
        if !docked && !self.schematic.open {
            self.execute("operandi.rig.schematicView");
        }
        self.preset_show(id);
    }
}

impl Operandi {
    /// Arrange on a preset level: the chain laid out again (NG-296).
    pub(crate) fn preset_bar_arrange(&mut self, ui: &mut Ui) {
        use crate::nodes::schematic_bar_widgets::{BarGlyph, bar_icon};
        let Some(id) = self.schematic.preset.id.clone() else {
            return;
        };
        let (Some(table), Ok(g)) = (user::source(&id), pg::build(&id)) else {
            return;
        };
        let why = if !g.editable {
            Some(pg::READ_ONLY)
        } else if !table.contains_key("layout") && !table.contains_key("elbows") {
            Some("Every node is where the layout puts it")
        } else {
            None
        };
        if bar_icon(
            ui,
            BarGlyph::Arrange,
            false,
            why,
            "Arrange: put every node back where the chain's layout puts it (NG-296)",
        )
        .clicked()
        {
            self.preset_change(&g, &table, |t| {
                pg::relayout(t);
                Ok(())
            });
        }
    }

    /// Fit All, Fit Selected and the zoom on a preset level.
    pub(crate) fn preset_bar_frame(&mut self, ui: &mut Ui) {
        self.schematic.preset.shell.bar_frame(ui, &FIT_WORDS);
    }
}

/// The widget for one value; returns the new value once it is set (a
/// number when its drag or typing ends).
fn value_widget(ui: &mut Ui, key: &str, old: &Value, number: &mut Option<f64>) -> Option<Value> {
    match old {
        Value::Boolean(on) => {
            let mut v = *on;
            ui.checkbox(&mut v, "On")
                .changed()
                .then_some(Value::Boolean(v))
        }
        Value::String(word) => {
            let choices = crate::presets::tool_presets_form::choices(key)?;
            let mut picked = None;
            crate::controls::dropdown::ComboBox::from_id_salt("preset_value_choice")
                .selected_text(pg::words(word))
                .show_ui(ui, |ui| {
                    for (w, name) in choices {
                        if ui.selectable_label(w == word, *name).clicked() {
                            picked = Some(Value::String((*w).into()));
                        }
                    }
                });
            picked
        }
        Value::Float(_) | Value::Integer(_) => {
            let was = old
                .as_float()
                .or_else(|| old.as_integer().map(|i| i as f64))?;
            let n = number.get_or_insert(was);
            let r = ui.add(egui::DragValue::new(n).speed(0.1));
            let done = r.drag_stopped() || r.lost_focus();
            (done && (*n - was).abs() > f64::EPSILON).then_some(Value::Float(*n))
        }
        _ => {
            ui.weak(pg::value_text(old));
            None
        }
    }
}

/// The Preset node's lines, "From the user: …" and "Exposed: …"
/// (NG-290, NG-292), in its rows.
fn paint_notes(
    ui: &Ui,
    g: &PresetGraph,
    table: &Table,
    state: &PresetLevel,
    transform: crate::node_canvas::view::Transform,
) {
    let at = places(g, table);
    let Some((n, p)) = g
        .nodes
        .iter()
        .zip(&at)
        .find(|(n, _)| n.role == Role::Preset)
    else {
        return;
    };
    let p = match &state.drag {
        Some((k, to)) if *k == n.key => *to,
        _ => *p,
    };
    let first = usize::from(n.chain.0 || n.chain.1);
    let zoom = state.shell.view.zoom;
    let font = egui::FontId::proportional(11. * zoom);
    for (i, note) in n.notes.iter().enumerate() {
        let y = p.y + HEADER_H + ROW_H * ((first + i) as f32 + 0.5);
        let pos = transform.to_screen(Pos2::new(p.x + 12., y));
        ui.painter().text(
            pos,
            egui::Align2::LEFT_CENTER,
            note,
            font.clone(),
            crate::node_canvas::schematic_look::PORT_TEXT,
        );
    }
}
