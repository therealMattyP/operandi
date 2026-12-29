//! Rows whose name is small text under the field instead of a label column
//! beside it: number fields standing side by side over a view, as in the
//! value strip (UIC-332). `with` turns every row drawn inside it into one:
//! the value centred over its name, no arrows, see-through.
use super::layout::panel::ROW_HEIGHT;
use super::rows::RowRects;
use crate::controls::scrub;
use crate::theme;
use eframe::egui::{Label, Rect, RichText, Sense, TextWrapMode, Ui, pos2, vec2};
use std::cell::Cell;

/// The name's text size and the room it takes under the field, points.
const TEXT_SIZE: f32 = 10.5;
const TEXT_ROOM: f32 = 14.;
/// How much of a field's fill is left, so the view shows through.
const FILL: f32 = 0.55;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// Draws the rows in `add` with their names under the fields.
pub(crate) fn with<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let fill = ui.visuals().extreme_bg_color.gamma_multiply(FILL);
    ui.visuals_mut().extreme_bg_color = fill;
    let before = ON.replace(true);
    let r = scrub::without_arrows(|| add(ui));
    ON.set(before);
    r
}

/// Whether rows are drawn that way now.
pub(crate) fn on() -> bool {
    ON.get()
}

/// The row's parts: the field across `ui`, `label` centred under it.
pub(super) fn frame(ui: &mut Ui, label: &str) -> RowRects {
    let size = vec2(ui.available_width(), ROW_HEIGHT + TEXT_ROOM);
    let (row, _) = ui.allocate_exact_size(size, Sense::hover());
    let split = row.top() + ROW_HEIGHT;
    let name = Rect::from_min_max(pos2(row.left(), split), row.max);
    let text = RichText::new(label)
        .size(TEXT_SIZE)
        .color(theme::text().gamma_multiply(0.85));
    let mut under = ui.new_child(eframe::egui::UiBuilder::new().max_rect(name).layout(
        eframe::egui::Layout::centered_and_justified(eframe::egui::Direction::TopDown),
    ));
    under.add(
        Label::new(text)
            .wrap_mode(TextWrapMode::Truncate)
            .selectable(false),
    );
    RowRects {
        row,
        label: name,
        circle: name.center(),
        field: Rect::from_min_max(row.min, pos2(row.right(), split)),
    }
}
