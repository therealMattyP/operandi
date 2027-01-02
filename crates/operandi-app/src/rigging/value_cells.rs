//! The value column of expanded nodes on the rig Schematic, the Mesh Stack
//! level and unfolded stacks (NG-95): each row of an item's channel or a
//! step's value shows and edits that channel in place. The value is the
//! scene's own, and an edit runs the Channels list's command for it, so a
//! node, Properties and the Channels list always agree.
//!
//! Only a wired input stops editing: its row shows the value it receives,
//! the number alone, greyed, and its tooltip names what drives it.
//!
//! A modifier's input shows the setting it reads while unwired, or the
//! number its wire brings; an input that reads 0 has no value to edit.
use crate::anim::channel_value_editors::{self as editors, DragPhase, Edit, ValueKind};
use crate::anim::channels_list_values::{number_text, parse_number};
use crate::node_canvas::canvas::BoxFrame;
use crate::node_canvas::model::{CanvasBox, CanvasModel, Display, Port, PortRef, Side};
use crate::node_canvas::value_cell::{CellEdit, CellKind, ValueCell};
use crate::*;
use operandi_core::animation::ChannelKey;
use operandi_core::rigging::{composed_ports, node_rows};
use std::collections::HashMap;

/// A page's cells, by box.
#[derive(Default)]
pub(super) struct ValueCells(HashMap<String, Vec<(ChannelKey, ValueCell)>>);

impl ValueCells {
    /// Draws a box's cells; what the user did to them is added to `edits`.
    pub(super) fn show(&self, ui: &mut Ui, f: &BoxFrame, edits: &mut Vec<(ChannelKey, CellEdit)>) {
        let id = &f.canvas_box.id.0;
        for (key, cell) in self.0.get(id).into_iter().flatten() {
            let slot = cell_id(ui, id, key);
            if let Some(edit) = cell.show(ui, f, slot) {
                edits.push((key.clone(), edit));
            }
        }
    }

    #[cfg(test)]
    pub(super) fn of(&self, id: &str) -> &[(ChannelKey, ValueCell)] {
        self.0.get(id).map_or(&[], Vec::as_slice)
    }
}

/// A cell's id: its panel, its box and its channel.
fn cell_id(ui: &Ui, box_id: &str, key: &ChannelKey) -> Id {
    ui.id().with(("node-value", box_id, key.text()))
}

/// The channel a box's port stands for: an item node's own channel, a
/// step's value on its mesh (`op<id>.<key>`), or the setting a rig node's
/// input reads. `stack` is the mesh of a Mesh Stack level; a box in an
/// unfolded stack names its own.
fn channel_of(scene: &Scene, id: &str, port: &Port, stack: Option<u64>) -> Option<ChannelKey> {
    let (side, port) = (port.side, port.name.as_str());
    let (mesh, key) = match super::stack_frames::split(id) {
        Some((mesh, key)) => (Some(mesh), key),
        None => (stack, id),
    };
    if let Some(op) = key.strip_prefix("op:") {
        let channel = operandi_core::stack_values::channel(op.parse().ok()?, port);
        return Some(ChannelKey::new(mesh?, &channel));
    }
    if let Some(piece) = key.strip_prefix("piece:") {
        let piece = scene.animation.rig.piece(piece.parse().ok()?)?;
        let setting = operandi_core::rig::input_setting(piece, port)?;
        return (side == Side::Input).then(|| ChannelKey::new(piece.id, setting));
    }
    let item = key.strip_prefix("item:")?.parse().ok()?;
    Some(ChannelKey::new(item, port))
}

/// A value's number alone, with no unit (a driven value, NG-95).
fn bare(text: &str) -> String {
    let end = text.find(|c: char| c.is_whitespace() || c == '°' || c == '%');
    text[..end.unwrap_or(text.len())].to_owned()
}

/// The box's rows: one port per channel, its input when it has both.
fn row_ports(b: &CanvasBox) -> impl Iterator<Item = &Port> {
    b.ports
        .iter()
        .filter(|p| !p.button)
        .filter(|p| p.side == Side::Input || b.port(&p.name, Side::Input).is_none())
}

/// What a wire into this input comes from, as its tooltip names it.
fn driver(model: &CanvasModel, at: &PortRef) -> Option<String> {
    if at.side == Side::Output {
        return None;
    }
    let into = |port: &str| {
        let mut wires = model.wires.iter();
        wires.find(|w| w.to.node == at.node && w.to.port == port)
    };
    // A part under a whole wire is driven by it (NG-29a).
    let whole = || into(composed_ports::split(&at.port)?.0);
    let wire = into(&at.port).or_else(whole)?;
    let from = &wire.from;
    let title = |id| model.boxes.iter().find(|b| &b.id == id).map(|b| &b.title);
    let name = title(&from.node).map_or("another node", |t| t.as_str());
    let port = from.port.strip_prefix("in:").unwrap_or(&from.port);
    Some(format!(
        "Driven by {name} › {}: change it there, or cut the wire",
        node_rows::short_name(port)
    ))
}

/// How a channel edits in its cell. An item reference is picked in
/// Properties: the reason comes with it.
fn cell_kind(scene: &Scene, key: &ChannelKey) -> Option<(CellKind, Option<&'static str>)> {
    let value = operandi_core::animation::read(scene, key);
    if crate::anim::channel_row::kind(scene, key).boolean {
        return Some((CellKind::Switch(value? >= 0.5), None));
    }
    Some(match editors::value_kind(scene, key) {
        ValueKind::Bool => (CellKind::Switch(value? >= 0.5), None),
        ValueKind::Number => {
            value?;
            (CellKind::Number, None)
        }
        ValueKind::Choice(names) => {
            let now = value?.round().max(0.) as usize;
            (CellKind::Choice(names, now), None)
        }
        ValueKind::Text => (CellKind::Text, None),
        ValueKind::ItemRef => (CellKind::Text, Some("Pick the item in Properties")),
        ValueKind::Divider => return None,
    })
}

/// The channel wired to a rig node's input, and that input as the cell's
/// key: such a cell only shows what the wire brings.
fn received(scene: &Scene, id: &str, port: &Port) -> Option<(ChannelKey, ChannelKey)> {
    let piece = scene
        .animation
        .rig
        .piece(id.strip_prefix("piece:")?.parse().ok()?)?;
    let mut wired = operandi_core::rig::modifier_inputs(piece).into_iter();
    let (name, from) = wired.find(|(name, _)| port.side == Side::Input && *name == port.name)?;
    Some((ChannelKey::new(piece.id, &name), from))
}

/// A channel's value as its cell writes it.
fn shown(scene: &Scene, key: &ChannelKey, kind: &CellKind) -> Option<String> {
    match kind {
        CellKind::Number => number_text(scene, key),
        CellKind::Switch(on) => Some(if *on { "on" } else { "off" }.to_owned()),
        _ => editors::shown_text(scene, key),
    }
}

impl Operandi {
    /// The cells of every expanded box of `model`, at the places its ports
    /// have. `stack`: the mesh whose Mesh Stack level this is.
    pub(super) fn value_cells(&self, model: &CanvasModel, stack: Option<u64>) -> ValueCells {
        let scene = &self.editor.scene;
        // The rig's own values, worked out only when a wired row needs one.
        let mut posed: Option<std::borrow::Cow<Scene>> = None;
        let mut out = HashMap::new();
        for b in &model.boxes {
            if b.hidden || b.value_w <= 0. || b.display != Display::Expanded {
                continue;
            }
            let widths = |side: Side| {
                let ports = b.ports.iter().filter(move |p| p.side == side && !p.button);
                ports.map(|p| {
                    node_rows::name_width(p.label.as_deref().unwrap_or(&p.name)) + p.indent
                })
            };
            let columns =
                node_rows::columns_wide(widths(Side::Input), b.value_w, widths(Side::Output));
            let Some(span) = node_rows::value_span(columns, b.rect[2]) else {
                continue;
            };
            let mut cells = Vec::new();
            for p in row_ports(b) {
                let at = PortRef::new(&b.id.0, &p.name, p.side);
                let wired = driver(model, &at);
                if let Some((key, from)) = received(scene, &b.id.0, p) {
                    let posed = posed.get_or_insert_with(|| self.editor.posed());
                    if let Some(text) = number_text(posed, &from) {
                        let cell = ValueCell {
                            y: p.y,
                            span,
                            text: bare(&text),
                            kind: CellKind::Number,
                            locked: Some(
                                wired
                                    .unwrap_or_else(|| crate::anim::channel_row::DRIVEN.to_owned()),
                            ),
                        };
                        cells.push((key, cell));
                    }
                    continue;
                }
                let Some(key) = channel_of(scene, &b.id.0, p, stack) else {
                    continue;
                };
                let refused = editors::refusal(scene, &key).map(str::to_owned);
                let driven = wired.is_some()
                    || operandi_core::rig::driven_by(scene, key.item, &key.channel).is_some();
                let from = if driven {
                    posed.get_or_insert_with(|| self.editor.posed())
                } else {
                    scene
                };
                let Some((kind, why)) = cell_kind(from, &key) else {
                    continue;
                };
                let Some(text) = shown(from, &key, &kind) else {
                    continue;
                };
                let cell = ValueCell {
                    y: p.y,
                    span,
                    text: if driven { bare(&text) } else { text },
                    kind,
                    locked: wired.or(refused).or(why.map(str::to_owned)),
                };
                cells.push((key, cell));
            }
            out.insert(b.id.0.clone(), cells);
        }
        ValueCells(out)
    }

    /// Runs what the user did to the cells this frame: the Channels list's
    /// own command for each channel, one undo step an edit.
    pub(super) fn value_cells_edit(&mut self, edits: Vec<(ChannelKey, CellEdit)>) {
        for (key, edit) in edits {
            let scene = &self.editor.scene;
            let edit = match edit {
                CellEdit::Drag {
                    dx,
                    snap,
                    started,
                    stopped,
                    cancel,
                } => {
                    let phase = DragPhase::of(started, stopped, cancel);
                    let slot = Id::new(("node-value-drag", &key));
                    self.channel_value_drag(slot, &[key], true, (dx, snap, phase));
                    continue;
                }
                CellEdit::Switched(on) => Some(Edit::Number(f64::from(u8::from(on)))),
                CellEdit::Picked(i) => Some(Edit::Index(i)),
                // No channel shows a file field.
                CellEdit::Browse => None,
                CellEdit::Typed(text) if editors::value_kind(scene, &key) == ValueKind::Text => {
                    Some(Edit::Text(text))
                }
                CellEdit::Typed(text) => parse_number(scene, &key, &text).map(Edit::Number),
            };
            if let Some(edit) = edit {
                let lines = editors::edit_lines(&self.editor.scene, &[key], &edit);
                self.channels_list_run(lines);
            }
        }
    }
}
