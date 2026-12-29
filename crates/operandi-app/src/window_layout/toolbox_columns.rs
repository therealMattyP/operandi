//! A toolbox form in a popover fits more buttons side by side as it gets
//! wider, instead of stretching them (Jason, 2026-12-24; UIC-185).
//!
//! The buttons keep their order, left to right and then down. Headers and
//! dividers still span the whole width, so a group never mixes with the
//! next. The docked tool bar doesn't use this: its rows are laid out by
//! its forms.
use crate::form::command_form::Item;
use crate::window_layout::toolbox_rhythm as rhythm;
use crate::*;

/// The narrowest a button gets when there are several side by side: an
/// icon and most names. At a toolbox's usual width there is one per line.
const MIN_COLUMN: f32 = 160.;
/// The gap between buttons side by side, as in a form's own rows.
const COLUMN_GAP: f32 = 2.;
/// The widest a button gets before another fits beside it. Edit rows, which
/// stay one per line so they can be dragged into order, stop here too.
pub(crate) const MAX_COLUMN: f32 = 2. * MIN_COLUMN + COLUMN_GAP;

/// How many buttons fit side by side in `room`.
pub(crate) fn columns(room: f32) -> usize {
    (((room + COLUMN_GAP) / (MIN_COLUMN + COLUMN_GAP)).floor() as usize).max(1)
}

/// Whether `item` can share its line with others.
fn shares_line(item: &Item) -> bool {
    matches!(
        item,
        Item::Button(..)
            | Item::Row(..)
            | Item::Hold { .. }
            | Item::Flyout { .. }
            | Item::Menu { .. }
    )
}

/// The items drawn on one line: `first`, then those after it in `rest`
/// while they fit in `columns` and are in the same group. Each item comes
/// with whether its group ends after it; so does the line.
pub(crate) fn line(
    first: (Item, bool),
    rest: &mut std::iter::Peekable<impl Iterator<Item = (Item, bool)>>,
    columns: usize,
) -> (Vec<Item>, bool) {
    let (item, mut last) = first;
    let shares = shares_line(&item);
    let mut line = vec![item];
    while shares && !last && line.len() < columns {
        let Some((item, ends)) = rest.next_if(|(item, _)| shares_line(item)) else {
            break;
        };
        line.push(item);
        last = ends;
    }
    (line, last)
}

impl Operandi {
    /// Draws form `id` in a popover: as many buttons per line as fit.
    pub(crate) fn draw_form_columns(&mut self, ui: &mut Ui, id: &str) {
        self.toolbar.drawing_columns = true;
        self.draw_form(ui, id);
        self.toolbar.drawing_columns = false;
    }

    /// Draws a line's items in cells of one width. A short line leaves its
    /// other cells empty, so every button is as wide.
    pub(crate) fn columns_line(
        &mut self,
        ui: &mut Ui,
        line: Vec<Item>,
        columns: usize,
        grow: rhythm::RowGrow,
        skip: &mut usize,
    ) {
        // Headers, dividers and fields keep the whole width.
        if !line.first().is_some_and(shares_line) {
            for item in line {
                self.open_grown_item(ui, item, grow, skip);
            }
            return;
        }
        let gaps = COLUMN_GAP * (columns as f32 - 1.);
        let width = (ui.available_width() - gaps) / columns as f32;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = COLUMN_GAP;
            for item in line {
                let cell = Layout::top_down(Align::Min);
                ui.allocate_ui_with_layout(vec2(width, 0.), cell, |ui| {
                    ui.set_width(width);
                    self.open_grown_item(ui, item, grow, skip);
                });
            }
        });
    }
}
