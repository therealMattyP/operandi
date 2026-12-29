//! A node shows its whole name, compact or expanded (NG-75a, Sylvain
//! 2026-12-20 and 2026-12-21): the level sizes its boxes from a fixed
//! width table (`title_metrics` in
//! core, so Arrange stays headless and repeatable); this last pass checks
//! each box against the title as the UI font really lays it out,
//! and widens a box the table fell short for (a font the table doesn't
//! know). The box grows to the right; its corner stays, so no other box
//! moves.

use super::model::{CanvasModel, Display};
use super::paint_card::card_width;
use eframe::egui::{Color32, FontId, Ui};

/// A little more than the measured name, so rounding to pixels at small
/// zooms never cuts it.
const FIT_MARGIN: f32 = 2.;

/// Widens each compact or expanded box of `model` to hold its icon, its
/// whole title at `title_size` and its end marks side by side, in page
/// units.
pub(crate) fn fit_titles(ui: &Ui, model: &mut CanvasModel, title_size: f32) {
    let font = FontId::proportional(title_size);
    for b in model
        .boxes
        .iter_mut()
        .filter(|b| matches!(b.display, Display::Compact | Display::Expanded) && !b.hidden)
    {
        let title_w = ui
            .ctx()
            .fonts_mut(|f| f.layout_no_wrap(b.title.clone(), font.clone(), Color32::WHITE))
            .size()
            .x;
        b.rect[2] = b.rect[2].max(card_width(b, title_w) + FIT_MARGIN);
    }
}
