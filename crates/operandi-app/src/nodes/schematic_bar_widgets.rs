//! The Schematic toolbar's controls (NG-452; Sylvain's toolbar,
//! 2026-12-20): a dim group label, joined icon segments with the chosen
//! one in the accent (UIC-23, UIC-89), and icon buttons.
//!
//! The glyphs are **placeholder icons** drawn here, not studio icons
//! (docs/agents/CODE.md): Jason decides whether they stay or the icon
//! studio replaces them (NGL-Q8).

use crate::*;

/// One placeholder glyph of the toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BarGlyph {
    FlowRight,
    FlowDown,
    Arrange,
    Compact,
    Expanded,
    Box,
    Lasso,
    Cut,
    Pin,
    FitAll,
    FitSelected,
    Show,
}

/// A segment or icon button's size.
const CELL: Vec2 = vec2(26., 22.);
/// The glyph's box inside a cell.
const GLYPH: f32 = 14.;
const RADIUS: u8 = 4;
const STROKE: f32 = 1.4;

/// The group's name, dim, before its controls ("Flow", "Mode"…).
pub(crate) fn bar_label(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(theme::weak_text()).small());
}

/// Joined icon segments, the `on` one filled in the accent; the index
/// clicked. Greyed with `why` when set.
pub(crate) fn bar_segments(
    ui: &mut Ui,
    items: &[(BarGlyph, bool, &str)],
    why: Option<&str>,
) -> Option<usize> {
    let mut clicked = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 0.;
        let last = items.len().saturating_sub(1);
        for (i, &(glyph, on, tip)) in items.iter().enumerate() {
            let corners = CornerRadius {
                nw: if i == 0 { RADIUS } else { 0 },
                sw: if i == 0 { RADIUS } else { 0 },
                ne: if i == last { RADIUS } else { 0 },
                se: if i == last { RADIUS } else { 0 },
            };
            if cell(ui, glyph, on, why, tip, corners).clicked() {
                clicked = Some(i);
            }
        }
    });
    clicked
}

/// One icon button; `on` fills it in the accent (a lit toggle).
pub(crate) fn bar_icon(
    ui: &mut Ui,
    glyph: BarGlyph,
    on: bool,
    why: Option<&str>,
    tip: &str,
) -> Response {
    cell(ui, glyph, on, why, tip, CornerRadius::same(RADIUS))
}

fn cell(
    ui: &mut Ui,
    glyph: BarGlyph,
    on: bool,
    why: Option<&str>,
    tip: &str,
    corners: CornerRadius,
) -> Response {
    let sense = if why.is_some() {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (rect, response) = ui.allocate_exact_size(CELL, sense);
    // Where each glyph was drawn, for tests that click it.
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new(("bar glyph", glyph)), rect));
    let fill = if why.is_some() {
        theme::chrome::control()
    } else {
        theme::chrome::button_fill(&response, on)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, corners, fill);
    painter.rect_stroke(
        rect,
        corners,
        Stroke::new(1_f32, theme::chrome::border()),
        StrokeKind::Inside,
    );
    theme::chrome::button_rim(ui, rect, corners, &response, on && why.is_none());
    let ink = match (why.is_some(), on) {
        (true, _) => theme::chrome::disabled_text(),
        (false, true) => theme::lit::toolbox_ink(),
        (false, false) => theme::chrome::text(),
    };
    let r = Rect::from_center_size(rect.center(), Vec2::splat(GLYPH));
    paint_glyph(painter, r, glyph, ink);
    match why {
        Some(why) => response.on_hover_text(why),
        None => response.on_hover_text(tip),
    }
}

/// Draws `glyph` in `r` with `ink`.
pub(crate) fn paint_glyph(p: &egui::Painter, r: Rect, glyph: BarGlyph, ink: Color32) {
    let s = Stroke::new(STROKE, ink);
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let line = |a: (f32, f32), b: (f32, f32)| p.line_segment([at(a.0, a.1), at(b.0, b.1)], s);
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    let outline = |b: Rect| p.rect_stroke(b, 1., s, StrokeKind::Middle);
    let fill = |b: Rect| p.rect_filled(b, 1., ink);
    match glyph {
        BarGlyph::FlowRight => {
            line((0.1, 0.5), (0.9, 0.5));
            line((0.6, 0.25), (0.9, 0.5));
            line((0.6, 0.75), (0.9, 0.5));
        }
        BarGlyph::FlowDown => {
            line((0.5, 0.1), (0.5, 0.9));
            line((0.25, 0.6), (0.5, 0.9));
            line((0.75, 0.6), (0.5, 0.9));
        }
        BarGlyph::Arrange => {
            for x in [0.0, 0.38, 0.76] {
                outline(rect(x, 0.38, x + 0.24, 0.62));
            }
            line((0.24, 0.5), (0.38, 0.5));
            line((0.62, 0.5), (0.76, 0.5));
        }
        BarGlyph::Compact => {
            outline(rect(0.15, 0.3, 0.85, 0.7));
        }
        BarGlyph::Expanded => {
            outline(rect(0.15, 0.08, 0.85, 0.92));
            for y in [0.38, 0.58, 0.78] {
                line((0.3, y), (0.7, y));
            }
        }
        BarGlyph::Box => {
            p.add(egui::Shape::dashed_line(
                &[
                    at(0.1, 0.15),
                    at(0.9, 0.15),
                    at(0.9, 0.85),
                    at(0.1, 0.85),
                    at(0.1, 0.15),
                ],
                s,
                2.,
                2.,
            ));
        }
        BarGlyph::Lasso => {
            let c = at(0.5, 0.42);
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24. * std::f32::consts::TAU;
                    c + vec2(a.cos() * r.width() * 0.4, a.sin() * r.height() * 0.28)
                })
                .collect();
            p.add(egui::Shape::line(pts, s));
            line((0.35, 0.66), (0.3, 0.95));
        }
        BarGlyph::Cut => {
            p.circle_stroke(at(0.25, 0.75), r.width() * 0.14, s);
            p.circle_stroke(at(0.75, 0.75), r.width() * 0.14, s);
            line((0.33, 0.64), (0.8, 0.08));
            line((0.67, 0.64), (0.2, 0.08));
        }
        BarGlyph::Pin => {
            fill(rect(0.32, 0.1, 0.68, 0.45));
            line((0.15, 0.5), (0.85, 0.5));
            line((0.5, 0.5), (0.5, 0.95));
        }
        BarGlyph::FitAll | BarGlyph::FitSelected => {
            for (a, b, c) in [
                ((0.05, 0.35), (0.05, 0.05), (0.35, 0.05)),
                ((0.65, 0.05), (0.95, 0.05), (0.95, 0.35)),
                ((0.95, 0.65), (0.95, 0.95), (0.65, 0.95)),
                ((0.35, 0.95), (0.05, 0.95), (0.05, 0.65)),
            ] {
                line(a, b);
                line(b, c);
            }
            if glyph == BarGlyph::FitSelected {
                fill(rect(0.35, 0.35, 0.65, 0.65));
            }
        }
        BarGlyph::Show => {
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24. * std::f32::consts::TAU;
                    at(0.5, 0.5) + vec2(a.cos() * r.width() * 0.45, a.sin() * r.height() * 0.26)
                })
                .collect();
            p.add(egui::Shape::line(pts, s));
            p.circle_filled(at(0.5, 0.5), r.width() * 0.13, ink);
        }
    }
}

/// Where `glyph` was last drawn (tests click it).
#[cfg(test)]
pub(crate) fn glyph_rect(ctx: &egui::Context, glyph: BarGlyph) -> Option<Rect> {
    ctx.data(|d| d.get_temp(egui::Id::new(("bar glyph", glyph))))
}
