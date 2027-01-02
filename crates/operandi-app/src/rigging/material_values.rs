//! Editing the values of a Node Material's graph (S2, #2725): the fields on
//! its nodes (NG-95) and the same values in the side panel, where the ones
//! left at their default are too. Both run core's one graph edit
//! (`GraphEdit::SetValue`), so every layer using the graph follows. A drag
//! is one undo step, and Esc takes it back as if it never happened.
//! The rows and their fields are `nodes/material_rows.rs`'s.
use super::split_ports;
use crate::colour_field::{self, Options};
use crate::node_canvas::canvas::BoxFrame;
use crate::node_canvas::model::Side;
use crate::node_canvas::value_cell::CellEdit;
use crate::nodes::material_level::{ValueDrag, port_name};
use crate::nodes::material_rows::{self as rows, Field, Fields, Swatch, driven, number_text, used};
use crate::theme;
use crate::*;
use operandi_core::nodes::graph_layer_edit::{Gesture, GraphEdit};
use operandi_core::nodes::graph_model::{Direction, Node, NodeRole, PortRef, PortType};
use operandi_core::nodes::mtlx_graph::{GROUP, GraphLevel, OwnValue};
use operandi_core::shader_tree::ShaderTreeEdit;

/// How much a number and a whole number move per point dragged.
const DRAG_STEP: f64 = 0.005;
const WHOLE_STEP: f64 = 0.1;
/// Below this zoom a swatch doesn't open (as the value fields, NG-95).
const MIN_ZOOM: f32 = 0.6;
/// A swatch's height and corners, in page units.
const SWATCH_H: f32 = 14.;
const CORNER: f32 = 3.;

/// What the user did to one value.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum ValueEdit {
    Cell(CellEdit),
    /// A new value as MaterialX writes it; `None` for the default.
    Set(Option<String>),
    /// A colour, and the colour field's gesture it belongs to.
    Colour([f64; 3], u64),
    /// A drag on a side panel number: its value now.
    Slide(f64),
    /// Such a drag ended; `true` with Esc.
    SlideEnd(bool),
    /// The arrow of a vector or a colour: all of the node's with Alt.
    Split {
        on: bool,
        every: bool,
    },
    /// Ask for a picture.
    Browse,
}

pub(super) type Edits = Vec<(PortRef, ValueEdit)>;

/// Draws a swatch on its box; what the picker changed.
fn show_swatch(ui: &Ui, f: &BoxFrame, s: &Swatch, id: Id) -> Option<ValueEdit> {
    let zoom = f.transform.zoom;
    let at = |x: f32, y: f32| f.rect.min + vec2(x, y) * zoom;
    let rect = Rect::from_min_max(
        at(s.span[0], s.y - SWATCH_H / 2.),
        at(s.span[1], s.y + SWATCH_H / 2.),
    );
    let border = Stroke::new(1_f32, theme::border());
    let fill = colour_field::display_color(s.rgb);
    f.painter
        .rect(rect, CORNER * zoom, fill, border, StrokeKind::Inside);
    if zoom < MIN_ZOOM || !f.panel.contains_rect(rect) {
        return None;
    }
    if let Some(why) = &s.locked {
        ui.interact(rect, id, Sense::hover()).on_hover_text(why);
        return None;
    }
    let mut rgb = s.rgb;
    let gesture = colour_field::swatch(ui, (rect, id), &mut rgb, Options::scene())?;
    Some(ValueEdit::Colour(rgb, gesture))
}

/// Draws a box's arrows and value fields; what the user did is added to
/// `edits`.
pub(super) fn show_fields(ui: &mut Ui, f: &BoxFrame, fields: &Fields, edits: &mut Edits) {
    let Some(own) = fields.get(&f.canvas_box.id) else {
        return;
    };
    for a in &own.arrows {
        let id = ui.id().with(("material-split", a.input.to_string()));
        let place = (Side::Input, a.y, a.open);
        if split_ports::arrow(ui, f, place, Some(id), &a.input.port) {
            let every = ui.input(|i| i.modifiers.alt);
            let split = ValueEdit::Split { on: !a.open, every };
            edits.push((a.input.clone(), split));
        }
    }
    for (input, field) in &own.values {
        let id = ui.id().with(("material-value", input.to_string()));
        let edit = match field {
            Field::Cell(cell) => cell.show(ui, f, id).map(ValueEdit::Cell),
            Field::Swatch(s) => show_swatch(ui, f, s, id),
        };
        edits.extend(edit.map(|e| (input.clone(), e)));
    }
}

/// One number of the side panel.
fn number_field(ui: &mut Ui, now: f64, whole: bool) -> (Response, Option<ValueEdit>) {
    let mut v = now;
    let speed = if whole { WHOLE_STEP } else { DRAG_STEP };
    let mut field = crate::numeric_tab::DragValue::new(&mut v).speed(speed);
    if whole {
        field = field.fixed_decimals(0);
    }
    let r = ui.add(field);
    let edit = if r.drag_stopped() {
        Some(ValueEdit::SlideEnd(
            ui.input(|i| i.key_pressed(Key::Escape)),
        ))
    } else if r.dragged() {
        (v != now).then_some(ValueEdit::Slide(v))
    } else {
        r.changed().then(|| ValueEdit::Set(Some(number_text(v))))
    };
    (r, edit)
}

/// The field of `input`, a port or a part of type `ty`, whose whole port
/// has the value `own`.
fn panel_field(
    ui: &mut Ui,
    level: &GraphLevel,
    (input, ty, own): (&PortRef, &PortType, &OwnValue),
) -> (Option<Response>, Option<ValueEdit>) {
    match ty {
        PortType::Number | PortType::Integer => {
            let Some(now) = rows::number(level, input) else {
                return (None, None);
            };
            let (r, edit) = number_field(ui, now, *ty == PortType::Integer);
            (Some(r), edit)
        }
        PortType::Boolean => {
            let mut on = own.text.trim() == "true";
            let r = ui.checkbox(&mut on, "");
            let edit = r.changed().then(|| ValueEdit::Set(Some(on.to_string())));
            (Some(r), edit)
        }
        PortType::Text => {
            let id = ui.id().with(("text", input.to_string()));
            let mut text: String = ui
                .data(|d| d.get_temp(id))
                .unwrap_or_else(|| own.text.clone());
            let r = ui.add(crate::controls::field_edit::singleline(&mut text));
            crate::numeric_tab::register(ui, &r, Some(&text));
            if r.has_focus() {
                ui.data_mut(|d| d.insert_temp(id, text));
                return (Some(r), None);
            }
            ui.data_mut(|d| d.remove::<String>(id));
            let kept = r.lost_focus() && crate::numeric_tab::accepted(&r) && text != own.text;
            (Some(r), kept.then_some(ValueEdit::Set(Some(text))))
        }
        _ => (None, None),
    }
}

/// One unwired input of the side panel: its name, its field, and Reset to
/// Default on a right-click of the name.
fn panel_row(
    ui: &mut Ui,
    level: &GraphLevel,
    (input, ty, label): (&PortRef, &PortType, &str),
    edits: &mut Edits,
) {
    let Some(own) = level.values.get(&input.whole()) else {
        ui.weak(format!("{label}: not set"));
        return;
    };
    let colour = matches!(ty, PortType::Color3 | PortType::Color4)
        .then(|| rows::colour(own))
        .flatten();
    let parts = ty.components();
    let mut push = |edit: Option<ValueEdit>, at: &PortRef| {
        edits.extend(edit.map(|e| (at.clone(), e)));
    };
    ui.push_id(input.to_string(), |ui| {
        ui.horizontal(|ui| {
            let name = ui.add(egui::Label::new(label).sense(Sense::click()));
            if own.set && input.component.is_none() && !input.node.to_string().starts_with("group:")
            {
                name.context_menu(|ui| {
                    if ui.button("Reset to Default").clicked() {
                        push(Some(ValueEdit::Set(None)), input);
                        ui.close();
                    }
                });
            }
            if let Some(mut rgb) = colour {
                let out = colour_field::show(ui, &mut rgb, Options::scene());
                let edit = out.gesture.filter(|_| out.changed);
                push(edit.map(|g| ValueEdit::Colour(rgb, g)), input);
            } else if parts.is_empty() {
                let (_, edit) = panel_field(ui, level, (input, ty, own));
                push(edit, input);
            }
        });
        if own.file {
            // The field's button, on the row under it (UIC-116).
            let browse = crate::option_row::button(ui, "Browse…")
                .on_hover_text("Pick a picture file for this input");
            push(browse.clicked().then_some(ValueEdit::Browse), input);
        }
        if colour.is_some() {
            return;
        }
        for (part, ty) in parts {
            let at = PortRef {
                component: Some((*part).to_owned()),
                ..input.clone()
            };
            ui.horizontal(|ui| {
                ui.label(format!("    {part}"));
                if driven(level, &at) {
                    ui.weak("wired");
                    return;
                }
                let (_, edit) = panel_field(ui, level, (&at, ty, own));
                push(edit, &at);
            });
        }
    });
}

/// What a wired input takes, one line a wire.
fn wire_lines(level: &GraphLevel, input: &PortRef) -> Vec<String> {
    let into = level.graph.wires.iter().filter(|w| w.to.whole() == *input);
    into.map(|w| {
        let source = level.graph.node(&w.from.node);
        let label = source.map_or_else(|| w.from.node.to_string(), |s| s.label.clone());
        format!("{} ← {label}.{}", port_name(&w.to), port_name(&w.from))
    })
    .collect()
}

/// The side panel on one selected node of a MaterialX graph: its inputs in
/// use, then those left at their default.
pub(super) fn panel(
    ui: &mut Ui,
    level: &GraphLevel,
    n: &Node,
    held: Option<&PortRef>,
    edits: &mut Edits,
) {
    // A group's name is its heading, a button to rename it.
    if n.kind != GROUP {
        ui.strong(&n.label);
    }
    if let Some(detail) = &n.detail {
        ui.weak(detail);
    }
    if let Some(why) = level.broken.get(&n.key) {
        ui.colored_label(theme::error(), why);
    }
    ui.separator();
    // A group's two ends and the material output take wires only.
    let own_end = n.role == NodeRole::Locked;
    let mut row = |ui: &mut Ui, p: &operandi_core::nodes::graph_model::Port| {
        let input = PortRef::new(n.key.clone(), &p.name);
        for line in wire_lines(level, &input) {
            ui.label(line);
        }
        if driven(level, &input) || own_end {
            return;
        }
        match &level.read_only {
            None => panel_row(ui, level, (&input, &p.ty, &p.label), edits),
            Some(_) => {
                let text = level.values.get(&input).map_or("not set", |v| &v.text);
                ui.label(format!("{}: {text}", p.label));
            }
        }
    };
    let inputs = n.ports.iter().filter(|p| p.direction == Direction::Input);
    let (shown, defaults): (Vec<_>, Vec<_>) = inputs.partition(|p| {
        let own = PortRef::new(n.key.clone(), &p.name);
        used(level, n, &p.name) && held != Some(&own)
    });
    for p in shown {
        row(ui, p);
    }
    if defaults.is_empty() {
        return;
    }
    ui.add_space(6.);
    ui.strong("Defaults")
        .on_hover_text("Inputs this graph leaves at the node's own value");
    for p in defaults {
        row(ui, p);
    }
}

impl Operandi {
    /// Runs what the user did to the values this frame.
    pub(super) fn material_values_edit(&mut self, level: &GraphLevel, edits: Edits) {
        for (input, edit) in edits {
            match edit {
                ValueEdit::Cell(edit) => self.material_cell_edit(level, &input, edit),
                ValueEdit::Set(text) => {
                    self.material_set(&input, text, Gesture::Once);
                }
                ValueEdit::Colour(rgb, gesture) => {
                    self.material_colour(level, &input, rgb, gesture);
                }
                ValueEdit::Slide(v) => {
                    self.material_drag_start(&input, v);
                    self.material_drag_to(&input, v);
                }
                ValueEdit::SlideEnd(cancel) => self.material_drag_end(cancel),
                ValueEdit::Split { on, every } => self.material_split(level, &input, on, every),
                ValueEdit::Browse => self.material_browse(level, &input),
            }
        }
    }

    /// Once the gesture giving a default its value is over, the input joins
    /// those in use. The app's own color picker holds it until it closes:
    /// it stays by its field.
    pub(super) fn material_release_held(&mut self, ui: &Ui) {
        let held = &mut self.graph_window.level.held;
        let busy = ui.input(|i| i.pointer.any_down())
            || crate::os_color::mouse_held()
            || crate::colour_picker::is_open();
        if held.is_some() && !busy {
            *held = None;
            ui.ctx().request_repaint();
        }
    }

    fn material_split(&mut self, level: &GraphLevel, input: &PortRef, on: bool, every: bool) {
        let shown = self.graph_window.level.fields();
        let ports = if every {
            let own = shown.values().flat_map(|b| &b.arrows);
            own.filter(|a| a.input.node == input.node)
                .map(|a| a.input.clone())
                .collect()
        } else {
            vec![input.clone()]
        };
        debug_assert!(level.graph.node(&input.node).is_some());
        self.graph_window.level.split(ports, on);
    }

    fn material_cell_edit(&mut self, level: &GraphLevel, input: &PortRef, edit: CellEdit) {
        let node = level.graph.node(&input.node);
        let port = node.and_then(|n| n.port(Direction::Input, &input.port));
        let Some(ty) = port.map(|p| &p.ty) else {
            return;
        };
        let whole = *ty == PortType::Integer;
        match edit {
            CellEdit::Switched(on) => {
                self.material_set(input, Some(on.to_string()), Gesture::Once);
            }
            CellEdit::Typed(text) if *ty == PortType::Text => {
                self.material_set(input, Some(text), Gesture::Once);
            }
            CellEdit::Typed(text) => {
                use operandi_core::numeric::{Quantity, parse_quantity};
                match parse_quantity(text.trim(), Quantity::Scalar) {
                    Ok(v) if v.is_finite() => {
                        let v = if whole { v.round() } else { v };
                        self.material_set(input, Some(number_text(v)), Gesture::Once);
                    }
                    _ => self.status = format!("'{text}' isn't a number"),
                }
            }
            // No node input lists its choices yet.
            CellEdit::Picked(_) => {}
            CellEdit::Browse => self.material_browse(level, input),
            CellEdit::Drag {
                dx,
                started,
                stopped,
                cancel,
                ..
            } => {
                if started && let Some(v) = rows::number(level, input) {
                    self.material_drag_start(input, v);
                }
                if !cancel && dx != 0. {
                    let step = if whole { WHOLE_STEP } else { DRAG_STEP };
                    let drag = self.graph_window.level.dragged.as_ref();
                    let now = drag.filter(|d| d.input == *input).map(|d| d.value);
                    if let Some(v) = now {
                        self.material_drag_to(input, v + dx * step);
                    }
                }
                if stopped || cancel {
                    self.material_drag_end(cancel);
                }
            }
        }
    }

    /// A drag on `input` from `value`, unless it is already going on.
    fn material_drag_start(&mut self, input: &PortRef, value: f64) {
        let dragged = &mut self.graph_window.level.dragged;
        if dragged.as_ref().is_none_or(|d| d.input != *input) {
            *dragged = Some(ValueDrag {
                input: input.clone(),
                value,
                gesture: None,
                sent: false,
            });
        }
    }

    fn material_drag_to(&mut self, input: &PortRef, value: f64) {
        let level = self.material_level().ok();
        let whole = level.is_some_and(|l| {
            let node = l.graph.node(&input.node);
            let port = node.and_then(|n| n.port(Direction::Input, &input.port));
            port.is_some_and(|p| p.ty == PortType::Integer)
        });
        let Some(drag) = &mut self.graph_window.level.dragged else {
            return;
        };
        drag.value = value;
        let gesture = if std::mem::replace(&mut drag.sent, true) {
            Gesture::Continue
        } else {
            Gesture::Start
        };
        let shown = if whole { value.round() } else { value };
        self.material_set(input, Some(number_text(shown)), gesture);
    }

    /// The drag is over; `cancel` puts back the value it began with.
    fn material_drag_end(&mut self, cancel: bool) {
        let drag = self.graph_window.level.dragged.take();
        if let (true, Some(graph)) = (
            cancel && drag.is_some_and(|d| d.sent),
            self.graph_window.graph,
        ) {
            let undo = ShaderTreeEdit::CancelGraphDrag { graph };
            self.run(Command::ShaderTree(undo));
        }
    }

    /// A colour from a field or its picker: every change of one gesture is
    /// one undo step. A colour's alpha stays.
    fn material_colour(&mut self, level: &GraphLevel, input: &PortRef, rgb: [f64; 3], id: u64) {
        let own = level.values.get(input).and_then(|v| rows::numbers(&v.text));
        let alpha = own.and_then(|v| v.get(3).copied());
        let parts = rgb.into_iter().chain(alpha).map(number_text);
        let text = parts.collect::<Vec<_>>().join(", ");
        let dragged = &mut self.graph_window.level.dragged;
        let same = |d: &ValueDrag| d.input == *input && d.gesture == Some(id);
        let gesture = if dragged.as_ref().is_some_and(same) {
            Gesture::Continue
        } else {
            *dragged = Some(ValueDrag {
                input: input.clone(),
                value: 0.,
                gesture: Some(id),
                sent: true,
            });
            Gesture::Start
        };
        self.material_set(input, Some(text), gesture);
    }

    /// Gives `input` of the level shown a value, `None` for its default.
    fn material_set(&mut self, input: &PortRef, value: Option<String>, gesture: Gesture) {
        let Some(graph) = self.graph_window.graph else {
            return;
        };
        let node = match self.material_node_at(&input.node.to_string()) {
            Ok(node) => node,
            Err(why) => {
                self.status = why;
                return;
            }
        };
        let whole = input.whole();
        let input = port_name(input);
        let edit = GraphEdit::SetValue { node, input, value };
        if gesture == Gesture::Start {
            let level = self.material_level().ok();
            let set = level.is_some_and(|l| l.values.get(&whole).is_some_and(|v| v.set));
            self.graph_window.level.held = (!set).then_some(whole);
        }
        self.run(Command::ShaderTree(ShaderTreeEdit::Graph {
            graph,
            edit,
            gesture,
        }));
    }
}

#[cfg(test)]
#[path = "material_values_tests.rs"]
mod tests;
