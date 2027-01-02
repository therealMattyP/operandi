//! The value cells of a tool preset's graph (NG-95, NG-292): each value
//! row edits in its node, saving the preset's row once per edit
//! (`operandi.toolPreset.save`, one undo step, NG-299). A value a cell
//! can't hold is its text; the popup its port opens stays for that, and
//! for Exposed.
use super::preset_canvas::{BOX_W, PresetLevel, VALUE};
use crate::node_canvas::canvas::BoxFrame;
use crate::node_canvas::model::{CanvasModel, Side};
use crate::node_canvas::value_cell::{CellEdit, CellKind, ValueCell};
use crate::*;
use operandi_core::rigging::node_rows;
use operandi_core::tool_preset_graph::{self as pg, PresetGraph, PresetNode};
use operandi_core::tool_preset_user::{Table, Value};
use std::collections::HashMap;

/// The least width of a preset's value cell, in page units: a number or a
/// switch.
const LEAST_W: f32 = 56.;
/// Room each side of a choice's text in its field.
const TEXT_ROOM: f32 = 6.;
/// How much a number moves per point dragged.
const DRAG_STEP: f64 = 0.1;
/// Why a value of another shape can't be typed in its cell.
const IN_POPUP: &str = "Click the row's port to change this value";

/// The room a node's widest value needs (NG-91); 0 with no value.
pub(super) fn value_width(n: &PresetNode) -> f32 {
    n.rows
        .iter()
        .map(|r| (node_rows::name_width(&r.value) + 2. * TEXT_ROOM).max(LEAST_W))
        .fold(0., f32::max)
}

/// A node's width: its names and values, never under the design's.
pub(super) fn box_width(n: &PresetNode) -> f32 {
    let names = n.rows.iter().map(|r| r.label.as_str());
    let columns = node_rows::columns(names, value_width(n), std::iter::empty());
    node_rows::body_width(columns).max(BOX_W)
}

/// The page's cells, by box, each with its value's key.
pub(super) struct PresetCells(HashMap<String, Vec<(String, ValueCell)>>);

impl PresetCells {
    /// Draws a box's cells; what the user did to them is added to `edits`.
    pub(super) fn show(&self, ui: &mut Ui, f: &BoxFrame, edits: &mut Vec<(String, CellEdit)>) {
        for (key, cell) in self.0.get(&f.canvas_box.id.0).into_iter().flatten() {
            let id = ui.id().with(("preset-value", key));
            if let Some(edit) = cell.show(ui, f, id) {
                edits.push((key.clone(), edit));
            }
        }
    }

    #[cfg(test)]
    pub(super) fn of(&self, id: &str) -> &[(String, ValueCell)] {
        self.0.get(id).map_or(&[], Vec::as_slice)
    }
}

/// The words `key` picks from, when it is a choice.
fn choices(key: &str) -> Option<&'static [(&'static str, &'static str)]> {
    let name = key.split_once('.').map_or(key, |(_, n)| n);
    crate::presets::tool_presets_form::choices(name)
}

/// How a value edits in its cell; `None` when only the popup shows it.
fn kind(key: &str, value: &Value) -> Option<CellKind> {
    match value {
        Value::Boolean(on) => Some(CellKind::Switch(*on)),
        Value::Float(_) | Value::Integer(_) => Some(CellKind::Number),
        Value::String(word) => {
            let list = choices(key)?;
            let now = list.iter().position(|(w, _)| w == word)?;
            let names = list.iter().map(|(_, name)| (*name).to_owned()).collect();
            Some(CellKind::Choice(names, now))
        }
        _ => None,
    }
}

/// `v` as `old` is written: a whole number stays one.
fn number_like(old: &Value, v: f64) -> Value {
    match old {
        Value::Integer(_) => Value::Integer(v.round() as i64),
        _ => Value::Float(v),
    }
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_float()
        .or_else(|| value.as_integer().map(|i| i as f64))
}

/// The cells of the level's value rows, where the model has their ports.
pub(super) fn cells(
    g: &PresetGraph,
    table: &Table,
    model: &CanvasModel,
    state: &PresetLevel,
) -> PresetCells {
    let mut out = HashMap::new();
    for n in &g.nodes {
        let Some(b) = model.boxes.iter().find(|b| b.id.0 == n.key) else {
            continue;
        };
        let names = n.rows.iter().map(|r| r.label.as_str());
        let columns = node_rows::columns(names, b.value_w, std::iter::empty());
        let Some(span) = node_rows::value_span(columns, b.rect[2]) else {
            continue;
        };
        let mut list = Vec::new();
        for r in &n.rows {
            let port = b.port(&format!("{VALUE}{}", r.key), Side::Input);
            let (Some(p), Some(value)) = (port, pg::value(table, &r.key)) else {
                continue;
            };
            let edits = kind(&r.key, &value);
            let locked = if !g.editable {
                Some(pg::READ_ONLY.to_owned())
            } else {
                edits.is_none().then(|| IN_POPUP.to_owned())
            };
            let text = match &state.dragged {
                Some((key, v)) if *key == r.key => pg::value_text(&number_like(&value, *v)),
                _ => r.value.clone(),
            };
            let cell = ValueCell {
                y: p.y,
                span,
                text,
                kind: edits.unwrap_or(CellKind::Text),
                locked,
            };
            list.push((r.key.clone(), cell));
        }
        out.insert(n.key.clone(), list);
    }
    PresetCells(out)
}

impl Operandi {
    /// Saves what the user did to value `key`'s cell: one undo step, a
    /// drag when it ends.
    pub(super) fn preset_cell_edit(
        &mut self,
        g: &PresetGraph,
        table: &Table,
        key: &str,
        edit: CellEdit,
    ) {
        let Some(old) = pg::value(table, key) else {
            return;
        };
        let new = match edit {
            CellEdit::Switched(on) => Some(Value::Boolean(on)),
            CellEdit::Picked(i) => choices(key)
                .and_then(|list| list.get(i))
                .map(|(word, _)| Value::String((*word).to_owned())),
            // No preset value is a file.
            CellEdit::Browse => None,
            CellEdit::Typed(text) => operandi_core::numeric::parse_quantity(
                text.trim(),
                operandi_core::numeric::Quantity::Scalar,
            )
            .ok()
            .filter(|v| v.is_finite())
            .map(|v| number_like(&old, v)),
            CellEdit::Drag {
                dx,
                started,
                stopped,
                cancel,
                ..
            } => self.preset_cell_drag(key, &old, dx, (started, stopped, cancel)),
        };
        if let Some(v) = new.filter(|v| *v != old) {
            self.preset_change(g, table, |t| pg::set_value(t, key, v));
        }
    }

    /// A drag on a number: the cell shows it as it goes, and only the
    /// release answers a value to save. Esc drops it.
    fn preset_cell_drag(
        &mut self,
        key: &str,
        old: &Value,
        dx: f64,
        (started, stopped, cancel): (bool, bool, bool),
    ) -> Option<Value> {
        let state = &mut self.schematic.preset;
        if started {
            state.dragged = Some((key.to_owned(), number(old)?));
        }
        let (_, v) = state.dragged.as_mut().filter(|(k, _)| k == key)?;
        *v += dx * DRAG_STEP;
        let v = *v;
        if !(stopped || cancel) {
            return None;
        }
        state.dragged = None;
        (!cancel).then(|| number_like(old, v))
    }
}
