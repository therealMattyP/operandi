//! Lit buttons (UIC-23): the see-through accent fill, the solid accent rim
//! round it and the label colour that stays readable on it.
//!
//! Accent text, lines, ticked boxes and tab markers stay solid: they draw
//! with `theme::orange()`, never with these.
use super::{ColorId, chrome, color, control, on_orange, orange};
use crate::rendered_icons::luminance;
use eframe::egui::*;
use std::cell::Cell;

/// Lit Button Transparency out of the box, percent (Jason, 2026-12-22).
pub const DEFAULT_TRANSPARENCY: u8 = 25;
/// The most see-through a lit button gets: past this it reads as off.
pub const MAX_TRANSPARENCY: u8 = 90;
/// The solid accent rim's width, points.
pub const RIM_WIDTH: f32 = 1.;
/// The least contrast a label may have on its button (WCAG AA).
const READABLE: f64 = 4.5;

thread_local! {
    /// Lit Button Transparency (Preferences > Display > Colors), percent.
    static TRANSPARENCY: Cell<u8> = const { Cell::new(DEFAULT_TRANSPARENCY) };
}
pub fn set_transparency(percent: u8) {
    TRANSPARENCY.with(|c| c.set(percent.min(MAX_TRANSPARENCY)));
}
pub fn transparency() -> u8 {
    TRANSPARENCY.with(Cell::get)
}

/// WCAG contrast between two colours, 1 to 21.
pub fn contrast(a: Color32, b: Color32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
/// `accent` laid over `under` at the chosen transparency. Opaque, so a lit
/// button looks the same whatever panel it sits on.
fn see_through(accent: Color32, under: Color32) -> Color32 {
    under.lerp_to_gamma(accent, 1. - f32::from(transparency()) / 100.)
}
/// `label`, or black or white where `label` can't be read on the thinned
/// accent. Solid buttons always take the scheme's own label colour.
fn readable(label: Color32, fill: Color32) -> Color32 {
    if transparency() == 0 || contrast(label, fill) >= READABLE {
        label
    } else if contrast(Color32::BLACK, fill) >= contrast(Color32::WHITE, fill) {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

/// The fill of a lit button.
pub fn fill() -> Color32 {
    see_through(orange(), control())
}
/// Text and line glyphs on [`fill`].
pub fn ink() -> Color32 {
    readable(on_orange(), fill())
}
/// The rim round a lit button: the accent, solid at any transparency.
pub fn rim() -> Stroke {
    Stroke::new(RIM_WIDTH, orange())
}
/// [`fill`] in the tool bar's own colours.
pub fn toolbox_fill() -> Color32 {
    see_through(chrome::active(), chrome::control())
}
/// [`ink`] in the tool bar's own colours.
pub fn toolbox_ink() -> Color32 {
    readable(color(ColorId::ToolboxActiveText), toolbox_fill())
}
/// [`rim`] in the tool bar's own colours.
pub fn toolbox_rim() -> Stroke {
    Stroke::new(RIM_WIDTH, chrome::active())
}

/// The rim for a button in `ui`, which may wear the tool bar's colours
/// (`chrome::apply`).
fn rim_in(ui: &Ui) -> Stroke {
    if ui.visuals().selection.bg_fill == fill() {
        rim()
    } else {
        toolbox_rim()
    }
}
/// Paint the rim just inside `rect`, so lit neighbours that touch each
/// keep their own.
pub fn paint_rim(ui: &Ui, rect: Rect, corners: impl Into<CornerRadius>) {
    ui.painter()
        .rect_stroke(rect, corners, rim_in(ui), StrokeKind::Inside);
}

/// `button`, lit with its rim while `on`. For the few places that need an
/// egui [`Button`] itself; elsewhere use [`button`], which also sets the
/// label colour.
pub fn rimmed(button: Button<'_>, on: bool) -> Button<'_> {
    let button = button.selected(on);
    if on { button.stroke(rim()) } else { button }
}
/// `button`, lit while `on`: fill, rim and readable label.
pub fn button(button: Button<'_>, on: bool) -> LitButton<'_> {
    LitButton { button, on }
}
/// A bar toggle: plain text while off, a lit button while `on`.
pub fn label<'a>(ui: &mut Ui, on: bool, text: impl IntoAtoms<'a>) -> Response {
    ui.add(button(Button::selectable(on, text), on))
}
/// [`label`] that flips `on` when clicked.
pub fn toggle<'a>(ui: &mut Ui, on: &mut bool, text: impl IntoAtoms<'a>) -> Response {
    let mut response = label(ui, *on, text);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response
}

pub struct LitButton<'a> {
    button: Button<'a>,
    on: bool,
}
impl Widget for LitButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        if !self.on {
            return ui.add(self.button.selected(false));
        }
        let button = self.button.selected(true).stroke(rim_in(ui));
        // The app-wide text override would beat the lit label colour.
        let kept = ui.visuals_mut().override_text_color.take();
        let response = ui.add(button);
        ui.visuals_mut().override_text_color = kept;
        response
    }
}

#[cfg(test)]
#[path = "lit_tests.rs"]
mod tests;
