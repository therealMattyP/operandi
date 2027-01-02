//! The pointer a lesson moves over the window to show what the hand does,
//! and the small labels drawn with it. It never clicks anything.
use crate::*;
use std::sync::Arc;

/// The arrow, tip at zero, and its tail; each part is convex.
const HEAD: [[[f32; 2]; 3]; 2] = [
    [[0., 0.], [0., 17.], [4.6, 12.9]],
    [[0., 0.], [4.6, 12.9], [12., 12.]],
];
const TAIL: [[f32; 2]; 4] = [[3.6, 11.6], [7., 10.2], [10.2, 17.6], [6.8, 19.]];
/// Its outline, drawn dark round all of it.
const AROUND: [[f32; 2]; 7] = [
    [0., 0.],
    [0., 17.],
    [3.9, 13.4],
    [6.8, 19.],
    [10.2, 17.6],
    [7.2, 12.3],
    [12., 12.],
];
/// Larger than the system's pointer, so nobody takes it for their own.
const SIZE: f32 = 1.5;
/// The dot under the tip while it holds a button.
const DOT: f32 = 11.;

/// Draws the pointer with its tip at `at`. `shown` is 1, less as it fades.
pub(crate) fn draw(painter: &egui::Painter, at: Pos2, pressed: bool, shown: f32) {
    let place = |p: &[f32; 2]| at + vec2(p[0], p[1]) * SIZE;
    let color = painter.ctx().style().visuals.selection.bg_fill;
    if pressed {
        painter.circle_filled(at, DOT, color.gamma_multiply(0.55 * shown));
        painter.circle_stroke(at, DOT, Stroke::new(2_f32, color.gamma_multiply(shown)));
    }
    let dark = Stroke::new(3_f32, Color32::BLACK.gamma_multiply(shown));
    painter.add(Shape::closed_line(AROUND.iter().map(place).collect(), dark));
    let white = Color32::WHITE.gamma_multiply(shown);
    let parts = HEAD.iter().map(|part| &part[..]).chain([&TAIL[..]]);
    for part in parts {
        let corners = part.iter().map(place).collect();
        painter.add(Shape::convex_polygon(corners, white, Stroke::NONE));
    }
}

/// How large [`label`] draws `words`.
pub(crate) fn label_size(painter: &egui::Painter, words: &str) -> Vec2 {
    words_laid(painter, words).size() + vec2(14., 8.)
}

fn words_laid(painter: &egui::Painter, words: &str) -> Arc<egui::Galley> {
    let font = FontId::proportional(14.);
    painter.layout_no_wrap(words.to_owned(), font, theme::text())
}

/// A small framed label with its top left at `at`, lit or not.
pub(crate) fn label(painter: &egui::Painter, at: Pos2, words: &str, lit: bool, shown: f32) {
    let rect = Rect::from_min_size(at, label_size(painter, words));
    painter.rect_filled(rect, 4., theme::popup_fill().gamma_multiply(shown));
    let color = if lit {
        painter.ctx().style().visuals.selection.bg_fill
    } else {
        theme::text().gamma_multiply(0.35)
    };
    let stroke = Stroke::new(1.5_f32, color.gamma_multiply(shown));
    painter.rect_stroke(rect, 4., stroke, StrokeKind::Outside);
    let galley = words_laid(painter, words);
    let text = theme::text().gamma_multiply(shown);
    painter.galley_with_override_text_color(at + vec2(7., 4.), galley, text);
}

/// Slow at both ends, from 0 to 1.
pub(crate) fn ease(t: f64) -> f32 {
    let t = t.clamp(0., 1.);
    (t * t * (3. - 2. * t)) as f32
}
