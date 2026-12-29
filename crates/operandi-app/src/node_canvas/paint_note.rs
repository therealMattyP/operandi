//! A note on the canvas (NG-135b): a muted box with its text wrapped
//! inside, clipped to the box, and a resize grip in its bottom-right
//! corner (NG-184c). Drawn under the wires and the nodes.

use super::model::CanvasBox;
use super::style::PaintStyle;
use eframe::egui::epaint::CornerRadius;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{FontId, Painter, Rect, Stroke, StrokeKind, pos2, vec2};

/// Space between a note's edge and its text, in page units.
const NOTE_PAD: f32 = 8.;
/// The resize grip's size: a drag that starts this close to the
/// bottom-right corner resizes the note, in points (screen).
pub(crate) const GRIP: f32 = 12.;
/// The grip's lines, in points.
const GRIP_STROKE: f32 = 1.;
/// How far apart the grip's two lines are, in points.
const GRIP_STEP: f32 = 4.;
const OUTLINE: f32 = 1.;
/// A selected note's outline, in points.
const SELECTED_OUTLINE: f32 = 2.;

/// The grip area of a note drawn at `r` (screen).
pub(crate) fn grip_rect(r: Rect) -> Rect {
    Rect::from_min_max(r.max - vec2(GRIP, GRIP), r.max)
}

pub(super) fn paint_note(painter: &Painter, zoom: f32, p: &PaintStyle, b: &CanvasBox, r: Rect) {
    let corner = CornerRadius::from(p.corner * zoom);
    painter.rect_filled(r, corner, b.look.fill);
    let outline = if b.selected {
        Stroke::new(SELECTED_OUTLINE, p.accent)
    } else {
        Stroke::new(OUTLINE, b.look.outline)
    };
    painter.rect_stroke(r, corner, outline, StrokeKind::Inside);
    if let Some(size) = p.title.at(zoom)
        && !b.title.is_empty()
    {
        let inner = r.shrink(NOTE_PAD * zoom);
        let mut job = LayoutJob::single_section(
            b.title.clone(),
            eframe::egui::TextFormat::simple(FontId::proportional(size), b.look.text),
        );
        job.wrap = TextWrapping::wrap_at_width(inner.width().max(1.));
        let galley = painter.layout_job(job);
        painter
            .with_clip_rect(inner.intersect(painter.clip_rect()))
            .galley(inner.min, galley, b.look.text);
    }
    if b.resize_min.is_some() {
        let stroke = Stroke::new(GRIP_STROKE, b.look.outline);
        for k in 1..=2 {
            let d = GRIP_STEP * k as f32;
            painter.line_segment(
                [
                    pos2(r.max.x - d, r.max.y - 2.),
                    pos2(r.max.x - 2., r.max.y - d),
                ],
                stroke,
            );
        }
    }
}
