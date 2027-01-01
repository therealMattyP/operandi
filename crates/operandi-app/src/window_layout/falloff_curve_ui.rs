//! Inline Shape Curve editor shared by Tool Properties and Mesh Stack.
use crate::egui;
use crate::form::rows;
use egui::{Align2, Id, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use operandi_core::deformers::falloff_curve::{FalloffCurve, MAX_CURVE_KEYS, MIN_CURVE_KEY_GAP};

/// Height of the graph field, with four normal property rows' worth of space.
const HEIGHT: f32 = 80.;
/// Leave room to pick the endpoints without clipping their handles.
const INSET: f32 = 7.;
const PICK_RADIUS: f32 = 7.;
const KEY_RADIUS: f32 = 3.5;
/// Enough samples to draw the short ramp at normal panel widths.
const DRAW_SEGMENTS: usize = 64;
const FRAME_RADIUS: f32 = 2.;
const CURVE_STROKE: f32 = 1.5;
const KEY_STROKE: f32 = 1.;
const TOOL_PREVIEW: &str = "tool-falloff-curve-preview";
const MESH_PREVIEW: &str = "mesh-falloff-curve-preview";

pub(crate) const TIP: &str = "Drag a key to change the weight. Click the curve to add a key. Right-click an inside key to delete it.";

#[derive(Clone, Copy)]
struct Drag {
    key: usize,
    original: FalloffCurve,
    offset: egui::Vec2,
    gesture: u64,
}

#[derive(Clone, Copy)]
pub(crate) enum Edit {
    Click(FalloffCurve),
    Drag {
        value: FalloffCurve,
        original: FalloffCurve,
        gesture: u64,
    },
    Finish {
        value: FalloffCurve,
        gesture: u64,
    },
    Cancel {
        original: FalloffCurve,
        gesture: u64,
    },
}

pub(crate) fn edit(ui: &mut Ui, key: &str, curve: FalloffCurve) -> Option<Edit> {
    // UIC-111/113: share the property field column. The graph needs a
    // taller field than the ordinary number and choice controls.
    rows::row(ui, "Curve", |ui| graph(ui, key, curve)).inner
}

fn graph(ui: &mut Ui, key: &str, curve: FalloffCurve) -> Option<Edit> {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    let id = ui.id().with(key);
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let plot = rect.shrink(INSET);
    paint(ui, rect, plot, curve);
    let edit = interact(ui, &response, id, plot, curve);
    response.on_hover_text(TIP);
    edit
}

fn screen(plot: Rect, [t, w]: [f32; 2]) -> Pos2 {
    pos2(
        plot.left() + t * plot.width(),
        plot.bottom() - w * plot.height(),
    )
}

fn ramp(plot: Rect, point: Pos2) -> [f32; 2] {
    [
        ((point.x - plot.left()) / plot.width()).clamp(0., 1.),
        ((plot.bottom() - point.y) / plot.height()).clamp(0., 1.),
    ]
}

/// Relative brightness (0..1) above which the plot background counts as light.
const LIGHT_BACKGROUND: f32 = 0.5;

/// The curve line is white on a dark plot background and black on a light one,
/// chosen from the background's brightness, not from a fixed theme (UIC-120:
/// same colours as the rest of the UI, so it follows the theme).
fn curve_line_colour(background: egui::Color32) -> egui::Color32 {
    let [r, g, b, _] = background.to_array();
    let brightness = (0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)) / 255.;
    if brightness > LIGHT_BACKGROUND {
        egui::Color32::BLACK
    } else {
        egui::Color32::WHITE
    }
}

fn paint(ui: &Ui, rect: Rect, plot: Rect, curve: FalloffCurve) {
    let style = ui.visuals();
    let painter = ui.painter();
    painter.rect_filled(rect, FRAME_RADIUS, style.extreme_bg_color);
    painter.rect_stroke(
        rect,
        2.,
        style.widgets.inactive.bg_stroke,
        StrokeKind::Inside,
    );
    if !plot.is_positive() {
        return;
    }
    let points = (0..=DRAW_SEGMENTS)
        .map(|i| {
            let t = i as f32 / DRAW_SEGMENTS as f32;
            screen(plot, [t, curve.weight(f64::from(t)) as f32])
        })
        .collect();
    let line_colour = curve_line_colour(style.extreme_bg_color);
    painter.add(egui::Shape::line(
        points,
        Stroke::new(CURVE_STROKE, line_colour),
    ));
    for &key in curve.keys() {
        let pos = screen(plot, key);
        // White on dark like the Graph Editor's keys, and black only where
        // the line is (a light theme). They took the text-on-accent colour
        // before, black on the dark field (Greg, 2026-12-31).
        painter.circle_filled(pos, KEY_RADIUS, line_colour);
        painter.circle_stroke(
            pos,
            KEY_RADIUS,
            Stroke::new(KEY_STROKE, style.extreme_bg_color),
        );
    }
    painter.text(
        plot.left_bottom(),
        Align2::LEFT_BOTTOM,
        "0",
        egui::FontId::default(),
        style.weak_text_color(),
    );
    painter.text(
        plot.right_bottom(),
        Align2::RIGHT_BOTTOM,
        "1",
        egui::FontId::default(),
        style.weak_text_color(),
    );
}

fn interact(
    ui: &Ui,
    response: &egui::Response,
    id: Id,
    plot: Rect,
    curve: FalloffCurve,
) -> Option<Edit> {
    let hit = |pos: Pos2| {
        curve
            .keys()
            .iter()
            .position(|&key| screen(plot, key).distance(pos) <= PICK_RADIUS)
    };
    let state = id.with("key drag");
    let drag: Option<Drag> = ui.data(|data| data.get_temp(state));
    if let Some(drag) = drag {
        let cancelled = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let finished = !ui.input(|i| i.pointer.primary_down());
        if cancelled || finished {
            ui.data_mut(|d| d.remove::<Drag>(state));
        }
        let gesture = drag.gesture;
        if cancelled {
            return Some(Edit::Cancel {
                original: drag.original,
                gesture,
            });
        }
        let value = response
            .interact_pointer_pos()
            .filter(|_| plot.is_positive())
            .map_or(curve, |pos| {
                move_key(curve, drag.key, ramp(plot, pos + drag.offset))
            });
        return Some(if finished {
            Edit::Finish { value, gesture }
        } else {
            Edit::Drag {
                value,
                original: drag.original,
                gesture,
            }
        });
    }
    if !plot.is_positive() {
        return None;
    }
    let pos = response.interact_pointer_pos()?;
    if response.drag_started_by(PointerButton::Primary) {
        let press = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
        let key = hit(press)?;
        let gesture = crate::colour_field::next_gesture();
        let offset = screen(plot, curve.keys()[key]) - press;
        ui.data_mut(|d| {
            d.insert_temp(
                state,
                Drag {
                    key,
                    original: curve,
                    offset,
                    gesture,
                },
            )
        });
        return Some(Edit::Drag {
            value: move_key(curve, key, ramp(plot, pos + offset)),
            original: curve,
            gesture,
        });
    }
    if response.secondary_clicked() {
        let mut keys = curve.keys().to_vec();
        let index = hit(pos)?;
        if index > 0 && index + 1 < keys.len() {
            keys.remove(index);
            return FalloffCurve::new(&keys).ok().map(Edit::Click);
        }
    }
    if response.clicked() && hit(pos).is_none() && curve.keys().len() < MAX_CURVE_KEYS {
        let [t, _] = ramp(plot, pos);
        let w = curve.weight(f64::from(t)) as f32;
        if screen(plot, [t, w]).distance(pos) <= PICK_RADIUS {
            let mut keys = curve.keys().to_vec();
            keys.insert(keys.partition_point(|k| k[0] < t), [t, w]);
            return FalloffCurve::new(&keys).ok().map(Edit::Click);
        }
    }
    None
}

fn move_key(curve: FalloffCurve, key: usize, [t, w]: [f32; 2]) -> FalloffCurve {
    let mut keys = curve.keys().to_vec();
    let t = if key == 0 || key + 1 == keys.len() {
        keys[key][0]
    } else {
        let left = keys[key - 1][0] + MIN_CURVE_KEY_GAP;
        let right = keys[key + 1][0] - MIN_CURVE_KEY_GAP;
        if left > right {
            keys[key][0]
        } else {
            t.clamp(left, right)
        }
    };
    if keys[key] == [t, w] {
        return curve;
    }
    keys[key] = [t, w];
    FalloffCurve::new(&keys).unwrap_or(curve)
}

pub(crate) fn line(item: Option<u64>, layer: usize, curve: FalloffCurve) -> String {
    let target = item.map_or_else(String::new, |id| format!(" falloff:{id}"));
    let keys = serde_json::json!(curve.keys());
    format!("operandi.falloff.setCurve{target} layer:{layer} keys:{{{keys}}}")
}

impl crate::Operandi {
    /// UIC-161/224: preview through the normal setter and record the final
    /// command once. The falloff edit snapshot also restores the live tool.
    pub(crate) fn edit_tool_falloff_curve(
        &mut self,
        ctx: &egui::Context,
        layer: usize,
        edit: Edit,
    ) {
        match edit {
            Edit::Click(value) => self.execute(&line(None, layer, value)),
            Edit::Drag { value, .. } => {
                self.frame_ctx = Some(ctx.clone());
                let frame = ctx.cumulative_frame_nr();
                ctx.data_mut(|d| d.insert_temp(Id::new(TOOL_PREVIEW), frame));
                let field = if layer == 0 {
                    self.editor.spatial_falloff
                } else {
                    self.editor
                        .added_falloffs
                        .get(layer - 1)
                        .map(|entry| entry.0)
                };
                if field.and_then(|f| f.shape()) != Some(operandi_core::FalloffShape::Curve(value))
                {
                    self.editor.session.tweak_held = true;
                    let result = self
                        .editor
                        .tool_curve_command(layer, value)
                        .and_then(|command| self.editor.dispatch(command));
                    if let Err(error) = result {
                        self.status = error;
                    }
                }
            }
            Edit::Finish { value, .. } => {
                if self.cancel_tool_curve_preview() {
                    self.execute(&line(None, layer, value));
                }
            }
            Edit::Cancel { .. } => {
                self.cancel_tool_curve_preview();
            }
        }
    }

    pub(crate) fn cancel_tool_curve_preview(&mut self) -> bool {
        let active = self.frame_ctx.as_ref().is_some_and(|ctx| {
            ctx.data_mut(|d| d.remove_temp::<u64>(Id::new(TOOL_PREVIEW)))
                .is_some()
        });
        if active {
            let result = self.editor.cancel_falloff_edit();
            self.editor.end_tweak();
            if let Err(error) = result {
                self.status = error;
                return false;
            }
        }
        true
    }

    // UIC-161/224: preview without history, then use the command setter
    // once on release. A hidden panel or document switch cancels the preview.
    pub(crate) fn edit_mesh_falloff_curve(&mut self, ui: &Ui, item: u64, edit: Edit) {
        match edit {
            Edit::Click(value) => self.execute(&line(Some(item), 0, value)),
            Edit::Drag {
                value,
                original,
                gesture,
            } => {
                let ctx = ui.ctx();
                self.frame_ctx = Some(ctx.clone());
                let last_frame = ctx.cumulative_frame_nr();
                if self
                    .mesh_curve_preview()
                    .is_some_and(|p| p.gesture != gesture)
                {
                    self.cancel_mesh_curve_preview();
                }
                let unchanged = self.mesh_curve_preview().is_some_and(|p| p.value == value);
                let result = if unchanged {
                    Ok(())
                } else {
                    self.editor
                        .require_idle()
                        .and_then(|()| self.editor.preview_mesh_falloff_curve(item, value))
                };
                match result {
                    Ok(()) => ctx.data_mut(|d| {
                        d.insert_temp(
                            Id::new(MESH_PREVIEW),
                            MeshCurvePreview {
                                item,
                                original,
                                value,
                                gesture,
                                last_frame,
                            },
                        )
                    }),
                    Err(error) => self.status = error,
                }
            }
            Edit::Finish { value, gesture } => {
                if self
                    .mesh_curve_preview()
                    .is_some_and(|p| p.gesture == gesture)
                {
                    self.cancel_mesh_curve_preview();
                    self.execute(&line(Some(item), 0, value));
                }
            }
            Edit::Cancel { gesture, .. } => {
                if self
                    .mesh_curve_preview()
                    .is_some_and(|p| p.gesture == gesture)
                {
                    self.cancel_mesh_curve_preview();
                }
            }
        }
    }

    pub(crate) fn cancel_mesh_curve_preview(&mut self) {
        let preview = self.frame_ctx.as_ref().and_then(|ctx| {
            ctx.data_mut(|d| d.remove_temp::<MeshCurvePreview>(Id::new(MESH_PREVIEW)))
        });
        if let Some(p) = preview
            && self
                .editor
                .scene
                .item(p.item)
                .and_then(|i| i.falloff.as_ref())
                .and_then(|f| f.layers.first.shape())
                == Some(operandi_core::FalloffShape::Curve(p.value))
            && let Err(error) = self.editor.preview_mesh_falloff_curve(p.item, p.original)
        {
            self.status = error;
        }
    }

    fn mesh_curve_preview(&self) -> Option<MeshCurvePreview> {
        self.frame_ctx
            .as_ref()?
            .data(|d| d.get_temp(Id::new(MESH_PREVIEW)))
    }

    pub(crate) fn settle_curve_previews(&mut self, ctx: &egui::Context) {
        let tool_frame = ctx.data(|d| d.get_temp::<u64>(Id::new(TOOL_PREVIEW)));
        if tool_frame.is_some_and(|frame| frame < ctx.cumulative_frame_nr()) {
            self.cancel_tool_curve_preview();
        }
        if self
            .mesh_curve_preview()
            .is_some_and(|p| p.last_frame < ctx.cumulative_frame_nr())
        {
            self.cancel_mesh_curve_preview();
        }
    }
}

#[derive(Clone, Copy, Default)]
struct MeshCurvePreview {
    item: u64,
    original: FalloffCurve,
    value: FalloffCurve,
    gesture: u64,
    last_frame: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Operandi};
    use egui::{Context, Event, Modifiers, RawInput};
    use operandi_core::{Falloff, FalloffShape, LinearFalloff, ShapeWeights};

    #[test]
    fn curve_line_is_white_on_dark_and_black_on_light() {
        assert_eq!(
            curve_line_colour(egui::Color32::from_gray(30)),
            egui::Color32::WHITE
        );
        assert_eq!(
            curve_line_colour(egui::Color32::from_gray(220)),
            egui::Color32::BLACK
        );
    }

    /// Greg, 2026-12-31: the points were black on the dark field.
    #[test]
    fn the_graphs_points_read_on_the_field_in_every_scheme() {
        use crate::theme::{self, lit::contrast, presets::Preset};
        for preset in Preset::ALL {
            theme::set_overrides(&preset.colors().collect());
            let ctx = Context::default();
            theme::install(&ctx);
            let field = ctx.style().visuals.extreme_bg_color;
            let out = ctx.run(RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| graph(ui, "test", changed()));
            });
            let points: Vec<_> = (out.shapes.iter())
                .filter_map(|s| match &s.shape {
                    egui::Shape::Circle(c) if c.fill != egui::Color32::TRANSPARENT => Some(c.fill),
                    _ => None,
                })
                .collect();
            assert_eq!(points.len(), 3, "{}", preset.name());
            for fill in points {
                let got = contrast(fill, field);
                assert!(got >= 4.5, "{}: {got}", preset.name());
            }
        }
        theme::set_overrides(&Default::default());
    }

    fn changed() -> FalloffCurve {
        FalloffCurve::new(&[[0., 1.], [0.5, 0.75], [1., 0.]]).unwrap()
    }

    fn linear_field() -> Falloff {
        LinearFalloff {
            shape: FalloffShape::Curve(FalloffCurve::LINEAR),
            ..Default::default()
        }
        .into()
    }

    #[test]
    fn falloff_curve_tool_drag_cancels_or_commits_one_recorded_edit() {
        let mut a = Operandi::empty();
        a.run(Command::SpatialFalloff(Some(linear_field())));
        let ctx = Context::default();
        let before = a.editor.history.undo.len();
        let drag = Edit::Drag {
            value: changed(),
            original: FalloffCurve::LINEAR,
            gesture: 1,
        };
        a.edit_tool_falloff_curve(&ctx, 0, drag);
        assert_eq!(
            a.editor.spatial_falloff.unwrap().shape(),
            Some(FalloffShape::Curve(changed()))
        );
        assert_eq!(a.editor.history.undo.len(), before);
        a.edit_tool_falloff_curve(
            &ctx,
            0,
            Edit::Cancel {
                original: FalloffCurve::LINEAR,
                gesture: 1,
            },
        );
        assert_eq!(a.editor.spatial_falloff, Some(linear_field()));
        assert_eq!(a.editor.history.undo.len(), before);

        a.edit_tool_falloff_curve(&ctx, 0, drag);
        a.edit_tool_falloff_curve(
            &ctx,
            0,
            Edit::Finish {
                value: changed(),
                gesture: 1,
            },
        );
        assert_eq!(a.editor.history.undo.len(), before + 1, "{}", a.status);
        let record = &a.editor.history.undo.last().unwrap().records.0;
        assert!(
            record
                .iter()
                .any(|r| r.line.contains("operandi.falloff.setCurve"))
        );
        a.run(Command::Undo);
        assert_eq!(a.editor.spatial_falloff, Some(linear_field()));
    }

    #[test]
    fn falloff_curve_mesh_drag_previews_without_an_undo_until_release() {
        let mut a = Operandi::empty();
        let layers = ShapeWeights::new(linear_field(), Vec::new()).unwrap();
        let id = a.editor.scene.add_falloff_item(None, layers).unwrap();
        let ctx = Context::default();
        let before = a.editor.history.undo.len();
        let field = |a: &Operandi| {
            a.editor
                .scene
                .item(id)
                .unwrap()
                .falloff
                .as_ref()
                .unwrap()
                .layers
                .first
        };
        let _ = ctx.run(RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                a.edit_mesh_falloff_curve(
                    ui,
                    id,
                    Edit::Drag {
                        value: changed(),
                        original: FalloffCurve::LINEAR,
                        gesture: 1,
                    },
                );
                assert_eq!(field(&a).shape(), Some(FalloffShape::Curve(changed())));
                assert_eq!(a.editor.history.undo.len(), before);
                a.edit_mesh_falloff_curve(
                    ui,
                    id,
                    Edit::Finish {
                        value: changed(),
                        gesture: 1,
                    },
                );
            });
        });
        assert_eq!(a.editor.history.undo.len(), before + 1, "{}", a.status);
        a.run(Command::Undo);
        assert_eq!(field(&a), linear_field());
        a.run(Command::Redo);
        assert_eq!(field(&a).shape(), Some(FalloffShape::Curve(changed())));
    }

    #[test]
    fn falloff_curve_graph_adds_drags_and_removes_keys() {
        let ctx = Context::default();
        let mut curve = FalloffCurve::LINEAR;
        let mut plot = Rect::NOTHING;
        let mut frame = |events| {
            let mut edit = None;
            let _ = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        plot = Rect::from_min_size(
                            ui.cursor().min,
                            vec2(ui.available_width(), HEIGHT),
                        )
                        .shrink(INSET);
                        edit = graph(ui, "curve-test", curve);
                    });
                },
            );
            if let Some(
                Edit::Click(value) | Edit::Drag { value, .. } | Edit::Finish { value, .. },
            ) = edit
            {
                curve = value;
            }
            (plot, curve)
        };
        let (plot, _) = frame(vec![]);
        let press = |pos, button, pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let middle = screen(plot, [0.5, 0.5]);
        frame(vec![
            Event::PointerMoved(middle),
            press(middle, PointerButton::Primary, true),
        ]);
        assert_eq!(
            frame(vec![press(middle, PointerButton::Primary, false)])
                .1
                .keys()
                .len(),
            3
        );
        frame(vec![press(middle, PointerButton::Primary, true)]);
        let moved = screen(plot, [0.6, 0.7]);
        assert!((frame(vec![Event::PointerMoved(moved)]).1.keys()[1][1] - 0.7).abs() < 1e-5);
        frame(vec![press(moved, PointerButton::Primary, false)]);
        frame(vec![press(moved, PointerButton::Secondary, true)]);
        assert_eq!(
            frame(vec![press(moved, PointerButton::Secondary, false)]).1,
            FalloffCurve::LINEAR
        );
    }
}
