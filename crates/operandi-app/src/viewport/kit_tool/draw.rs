//! Validate and draw one owned API 4 overlay list in the viewport. The
//! rules live in core (`kit_draw_check`), shared with widgets and items.
use crate::{Camera, DVec3, Pos2, Rect, egui, gpu_scene, theme::viewport as palette};
pub(crate) use operandi_core::kits::kit_draw_check::DrawError;
use operandi_core::kits::kit_draw_check::{self, Profile};
use operandi_kit_api::{
    identity::HandleId,
    interaction::{Depth, DrawPrimitive, Primitive, Space, ThemeRole},
};
use std::sync::Arc;

const HANDLE_RADIUS: f32 = 5.;
const GUIDE_WIDTH: f32 = 1.5;
const LABEL_SIZE: f32 = 12.;
/// A dashed overlay polyline's dash and gap, in points.
const DASH: f32 = 4.;
const GAP: f32 = 3.;

#[derive(Default, Debug)]
pub(crate) struct KitDraw(Arc<Vec<DrawPrimitive>>);

impl KitDraw {
    pub(crate) fn validate(
        list: Vec<DrawPrimitive>,
        declared: &[HandleId],
    ) -> Result<Self, DrawError> {
        kit_draw_check::check(&list, &Profile::tool(declared))?;
        Ok(Self(Arc::new(list)))
    }

    /// What a kit's event tool drew; core checked it when it came.
    pub(crate) fn of_event_tool(list: &Arc<Vec<DrawPrimitive>>) -> Self {
        Self(list.clone())
    }

    pub(crate) fn paint(&self, camera: &Camera, rect: Rect, painter: &egui::Painter) {
        let painter = painter.with_clip_rect(rect);
        for draw in self.0.iter().filter(|draw| draw.depth == Depth::Overlay) {
            let color = color(draw.role);
            let stroke = egui::Stroke::new(GUIDE_WIDTH, color);
            match &draw.primitive {
                Primitive::Point { position } => {
                    if let Some((point, _)) = project(draw.space, *position, camera, rect) {
                        painter.circle_filled(point, HANDLE_RADIUS, color);
                    }
                }
                Primitive::Label { position, text } => {
                    if let Some((point, _)) = project(draw.space, *position, camera, rect) {
                        painter.text(
                            point,
                            egui::Align2::LEFT_BOTTOM,
                            text,
                            egui::FontId::proportional(LABEL_SIZE),
                            color,
                        );
                    }
                }
                primitive => {
                    let dashed = kit_draw_check::dashed(primitive);
                    for segment in segments(primitive) {
                        if let Some((a, b)) = project_segment(draw.space, segment, camera, rect) {
                            if dashed {
                                painter.extend(egui::Shape::dashed_line(
                                    &[a, b],
                                    stroke,
                                    DASH,
                                    GAP,
                                ));
                            } else {
                                painter.line_segment([a, b], stroke);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Add depth-tested marks to the existing GPU overlay pass. A point
    /// uses two camera-facing strokes of constant logical size.
    pub(crate) fn append_tested(
        &self,
        camera: &Camera,
        rect: Rect,
        edges: &mut Vec<gpu_scene::EdgeVertex>,
    ) {
        let (_, right, up, _) = camera.basis();
        for draw in self.0.iter().filter(|draw| draw.depth == Depth::Tested) {
            let color = color(draw.role);
            if let Primitive::Point { position } = draw.primitive {
                let point = DVec3::from(position);
                // The logical size stays fixed when orbiting or resizing.
                if let Some(scale) = camera.metres_per_pixel(point, rect) {
                    let half_width = scale * f64::from(HANDLE_RADIUS);
                    for axis in [right, up] {
                        let delta = axis * half_width;
                        gpu_scene::stroke_width(
                            edges,
                            point - delta,
                            point + delta,
                            GUIDE_WIDTH,
                            color,
                        );
                    }
                }
            } else {
                for [a, b] in segments(&draw.primitive) {
                    gpu_scene::stroke_width(edges, a.into(), b.into(), GUIDE_WIDTH, color);
                }
            }
        }
    }

    /// Use the same projected shapes for pointer capture. The host supplies
    /// the depth test for pickable world guides, evaluated only on press.
    pub(crate) fn handle_at(
        &self,
        camera: &Camera,
        rect: Rect,
        point: Pos2,
        visible: impl Fn(Pos2, f64) -> bool,
    ) -> Option<HandleId> {
        if !rect.contains(point) {
            return None;
        }
        self.0
            .iter()
            .filter_map(|draw| {
                let id = draw.handle?;
                let (distance, depth, closest) = proximity(draw, camera, rect, point)?;
                (distance <= HANDLE_RADIUS
                    && (draw.depth == Depth::Overlay || visible(closest, depth)))
                .then_some((draw.depth == Depth::Tested, depth, distance, id))
            })
            .min_by(|a, b| {
                a.0.cmp(&b.0)
                    .then(a.1.total_cmp(&b.1))
                    .then(a.2.total_cmp(&b.2))
                    .then(a.3.cmp(&b.3))
            })
            .map(|(_, _, _, id)| id)
    }
}

pub(crate) fn color(role: ThemeRole) -> egui::Color32 {
    match role {
        ThemeRole::Guide => palette::shaded_wireframe(),
        ThemeRole::Handle => palette::selection(),
        ThemeRole::Active => palette::rollover(),
        ThemeRole::Text => crate::theme::color(crate::theme::ColorId::Text),
    }
}

fn project(space: Space, p: [f64; 3], camera: &Camera, rect: Rect) -> Option<(Pos2, f64)> {
    match space {
        // Item space never reaches a tool: the validator refuses it.
        Space::WorldMetres | Space::ItemMetres => camera.project(p.into(), rect),
        Space::LogicalPoints => Some((rect.min + egui::vec2(p[0] as f32, p[1] as f32), 0.)),
    }
}

fn project_segment(
    space: Space,
    [a, b]: [[f64; 3]; 2],
    camera: &Camera,
    rect: Rect,
) -> Option<(Pos2, Pos2)> {
    match space {
        Space::WorldMetres | Space::ItemMetres => camera.project_segment(a.into(), b.into(), rect),
        Space::LogicalPoints => Some((
            project(space, a, camera, rect)?.0,
            project(space, b, camera, rect)?.0,
        )),
    }
}

fn segments(primitive: &Primitive) -> Vec<[[f64; 3]; 2]> {
    kit_draw_check::segments(primitive)
}

fn proximity(
    draw: &DrawPrimitive,
    camera: &Camera,
    rect: Rect,
    point: Pos2,
) -> Option<(f32, f64, Pos2)> {
    if let Primitive::Point { position } = draw.primitive {
        let (mark, depth) = project(draw.space, position, camera, rect)?;
        return Some((mark.distance(point), depth, mark));
    }
    segments(&draw.primitive)
        .into_iter()
        .filter_map(|[a, b]| {
            let (a, b) = if draw.space != Space::LogicalPoints
                && camera.view == crate::camera::View::Perspective
            {
                let (eye, _, _, forward) = camera.basis();
                let (a, b) =
                    crate::camera::clip_to_near(a.into(), b.into(), eye, forward, camera.near())?;
                (a.to_array(), b.to_array())
            } else {
                (a, b)
            };
            let (a_screen, a_depth) = project(draw.space, a, camera, rect)?;
            let (b_screen, b_depth) = project(draw.space, b, camera, rect)?;
            let span = b_screen - a_screen;
            let length = span.length_sq();
            let t = if length > 0. {
                ((point - a_screen).dot(span) / length).clamp(0., 1.)
            } else {
                0.
            };
            let close = a_screen + span * t;
            let depth = match draw.space {
                Space::LogicalPoints => 0.,
                Space::WorldMetres | Space::ItemMetres => {
                    let along = crate::picking::span_world_parameter(camera, t, a_depth, b_depth);
                    a_depth + along * (b_depth - a_depth)
                }
            };
            Some((close.distance(point), depth, close))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))
}
