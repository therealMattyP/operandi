//! Validate one owned reply before showing any of it. API 4 forms are flat.
use super::Input;
use crate::{form, theme};
use eframe::egui::{self, Id, Pos2, Rect, Response, Sense, Ui};
use operandi_core::kits::kit_draw_check::{self, Profile};
use operandi_kit_api::fixture::{ChannelEdit, Reply};
use operandi_kit_api::interaction::{DrawPrimitive, FormControl, Primitive, ThemeRole};
use operandi_kit_api::value::Value;
use std::collections::{BTreeMap, HashSet};

// The first widget profile is a small flat form and a clipped 2D canvas.
const MAX_CONTROLS: usize = 32;
pub(super) const MAX_TEXT_BYTES: usize = 256;
const MAX_COORDINATE: f64 = 16_384.;
const CANVAS_HEIGHT: f32 = 240.;
const STROKE_WIDTH: f32 = 1.;
const POINT_RADIUS: f32 = 3.;
/// A dashed polyline's dash and gap, in points.
const DASH: f32 = 4.;
const GAP: f32 = 3.;

#[derive(Clone)]
pub(super) struct Content {
    form: Vec<FormControl>,
    draw: Vec<DrawPrimitive>,
}

pub(super) struct Canvas {
    pub area: Rect,
    pub response: Response,
    pub regions: Vec<Response>,
}

fn text_ok(text: &str) -> bool {
    text.len() <= MAX_TEXT_BYTES && !text.chars().any(char::is_control)
}

fn number_ok(value: f64) -> bool {
    value.is_finite() && value.abs() <= MAX_COORDINATE
}

fn control_ok(control: &FormControl, ids: &mut HashSet<u64>) -> bool {
    match control {
        FormControl::Label { text } => text_ok(text),
        FormControl::Button { id, label } => {
            text_ok(label) && !label.is_empty() && ids.insert(id.0)
        }
        FormControl::Field { id, label, value } => {
            let valid = match value {
                Value::Number(n) => n.is_finite(),
                Value::Integer(n) => i32::try_from(*n).is_ok(),
                Value::Text(text) => text_ok(text),
                Value::Bool(_) => true,
                Value::Item(_) => false,
            };
            valid && text_ok(label) && !label.is_empty() && ids.insert(id.0)
        }
        FormControl::HitRegion { id, label, bounds } => {
            bounds.iter().copied().all(number_ok)
                && bounds[2] > 0.
                && bounds[3] > 0.
                && text_ok(label)
                && !label.is_empty()
                && ids.insert(id.0)
        }
    }
}

impl Content {
    #[cfg(test)]
    pub(super) fn primitives(&self) -> &[DrawPrimitive] {
        &self.draw
    }

    pub(super) fn validate(reply: Reply) -> Result<(Self, Option<ChannelEdit>), String> {
        let Reply::Widget { form, draw, edit } = reply else {
            return Err("Expected a kit widget reply".into());
        };
        let mut ids = HashSet::new();
        if form.len() > MAX_CONTROLS
            || !form.iter().all(|control| control_ok(control, &mut ids))
            || kit_draw_check::check(&draw, &Profile::widget()).is_err()
            || edit.as_ref().is_some_and(|edit| {
                edit.channel.key.is_empty()
                    || !text_ok(&edit.channel.key)
                    || match &edit.value {
                        Value::Number(number) => !number.is_finite(),
                        Value::Text(text) => !text_ok(text),
                        _ => false,
                    }
            })
        {
            return Err("Kit widget content exceeds limits or contains invalid data".into());
        }
        Ok((Self { form, draw }, edit))
    }

    pub(super) fn draw(&self, ui: &mut Ui, id: Id) -> Canvas {
        let form_height = form_tab(&self.form).map_or(0., |tab| {
            form::panel::content_height(&tab, &Default::default(), 0.)
        });
        let height = (ui.available_height() - form_height).clamp(0., CANVAS_HEIGHT);
        let (area, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
        let clip = area.intersect(ui.clip_rect());
        let painter = ui.painter_at(clip);
        for draw in &self.draw {
            paint(&painter, draw, area.min);
        }

        let regions = self
            .form
            .iter()
            .filter_map(|control| {
                let FormControl::HitRegion {
                    id: handle,
                    label,
                    bounds,
                } = control
                else {
                    return None;
                };
                let [x, y, w, h] = bounds.map(|n| n as f32);
                let rect = Rect::from_min_size(area.min + egui::vec2(x, y), egui::vec2(w, h))
                    .intersect(clip);
                if !rect.is_positive() {
                    return None;
                }
                // Claim pointer capture only when the declaration accepts
                // the specific button. The region is always keyboard-focusable.
                let response =
                    ui.interact(rect, id.with(handle.0), Sense::focusable_noninteractive());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Other, ui.is_enabled(), label)
                });
                if response.has_focus() {
                    painter.rect_stroke(
                        rect,
                        0.,
                        (STROKE_WIDTH, theme::viewport::handle()),
                        egui::StrokeKind::Inside,
                    );
                }
                Some(response)
            })
            .collect();

        Canvas {
            area,
            response,
            regions,
        }
    }

    pub(super) fn controls(
        &self,
        ui: &mut Ui,
        id: Id,
        text_editors: &mut HashSet<Id>,
        drafts: &mut BTreeMap<String, form::Value>,
    ) -> Vec<Input> {
        let Some(tab) = form_tab(&self.form) else {
            return Vec::new();
        };
        // UIC-110–116, UIC-125: use the same label, field and button rows as other panels.
        let rows: Vec<_> = self.form.iter().filter_map(form_row).collect();
        let mut values = form::Values::defaults(&rows);
        for (key, value) in drafts.iter() {
            values.set(key, value.clone());
        }
        let name = format!("kit-widget-{}", id.value());
        let tabs = [tab];
        let changes = form::panel::show(
            ui,
            &name,
            &tabs,
            &mut Default::default(),
            &mut values,
            &Default::default(),
        );
        text_editors.extend(changes.text_ids);
        for key in changes.keys {
            if let Some(value) = values.get(&key) {
                drafts.insert(key, value.clone());
            }
        }
        // The shared number row reports each scrub sample. Keep the draft
        // local until release so it can only make one document edit.
        if ui.input(|i| i.pointer.any_down()) {
            return Vec::new();
        }
        std::mem::take(drafts).into_iter().filter_map(|(key, value)| {
            let integer = self.form.iter().any(|control| {
                matches!(control, FormControl::Field { id, value: Value::Integer(_), .. } if id.0.to_string() == key)
            });
            let value = match value {
                form::Value::Number(value) if integer => Value::Integer(value.round().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i64),
                form::Value::Number(value) if value.is_finite() => Value::Number(value),
                form::Value::Bool(value) => Value::Bool(value),
                form::Value::Text(value) if text_ok(&value) => Value::Text(value),
                form::Value::None => Value::Bool(true),
                _ => return None,
            };
            Some(Input::Property { key, value })
        }).collect()
    }
}

fn form_tab(controls: &[FormControl]) -> Option<form::panel::Tab> {
    let rows: Vec<_> = controls.iter().filter_map(form_row).collect();
    (!rows.is_empty()).then(|| form::panel::Tab::new("", vec![form::panel::Section::plain(rows)]))
}

fn form_row(control: &FormControl) -> Option<form::Row> {
    use form::{Row, Unit};
    let row = match control {
        FormControl::Label { text } => Row::message(text),
        FormControl::Button { id, label } => Row::button(&id.0.to_string(), label),
        FormControl::Field { id, label, value } => {
            let key = id.0.to_string();
            match value {
                Value::Number(n) => Row::number(&key, label, Unit::Scalar, *n),
                Value::Integer(n) => Row::number(&key, label, Unit::Count, *n as f64),
                Value::Bool(value) => Row::check(&key, label, *value),
                Value::Text(text) => Row::text(&key, label, text),
                Value::Item(_) => return None,
            }
        }
        FormControl::HitRegion { .. } => return None,
    };
    Some(row.not_channel())
}

fn paint(painter: &egui::Painter, draw: &DrawPrimitive, origin: Pos2) {
    let color = match draw.role {
        ThemeRole::Guide => theme::border(),
        ThemeRole::Handle => theme::viewport::handle(),
        ThemeRole::Active => theme::chrome::active(),
        ThemeRole::Text => theme::text(),
    };
    let point = |[x, y, _]: [f64; 3]| origin + egui::vec2(x as f32, y as f32);
    let stroke = egui::Stroke::new(STROKE_WIDTH, color);
    match &draw.primitive {
        Primitive::Line { start, end } => {
            painter.line_segment([point(*start), point(*end)], stroke);
        }
        Primitive::Ring { center, radius, .. } => {
            painter.circle_stroke(point(*center), *radius as f32, stroke);
        }
        Primitive::Point { position } => {
            painter.circle_filled(point(*position), POINT_RADIUS, color);
        }
        Primitive::Label { position, text } => {
            painter.text(
                point(*position),
                egui::Align2::LEFT_TOP,
                text,
                crate::typography::standard_font(),
                color,
            );
        }
        Primitive::Polyline {
            points,
            closed,
            dashed,
        } => {
            let mut line: Vec<_> = points.iter().map(|p| point(*p)).collect();
            if *closed && let Some(first) = line.first().copied() {
                line.push(first);
            }
            if *dashed {
                painter.extend(egui::Shape::dashed_line(&line, stroke, DASH, GAP));
            } else {
                painter.add(egui::Shape::line(line, stroke));
            }
        }
        // Refused for widgets (kit_draw_check `MeshRefused`,
        // `SurfaceRefused`).
        Primitive::Mesh { .. } | Primitive::Sdf { .. } => {}
    }
}
