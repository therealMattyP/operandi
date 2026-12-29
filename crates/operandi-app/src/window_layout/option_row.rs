//! One layout for every option row in Operandi's property panels: panel
//! mode of the shared form (UIC-100..124), one row at a time. See
//! `form::rows`, which does the drawing; these helpers keep the older
//! call signatures so every panel shares it.
//!
//! Each row is label | status circle | field (UIC-110..112): labels sit
//! right-aligned on one edge shared across the tab, fields one column and
//! one width (UIC-113). Checkboxes and buttons have no left label
//! (UIC-115/116).
use crate::controls::dropdown::ComboBox;
use crate::form::rows;
use eframe::egui::{
    Align, Align2, Color32, InnerResponse, Layout, PopupCloseBehavior, Rect, Response, Sense,
    TextStyle, Ui, Vec2, pos2, vec2,
};

/// Height of one option row (UIC-120).
pub(crate) const ROW_HEIGHT: f32 = crate::form::layout::panel::ROW_HEIGHT;

/// Just the label-column cell (and status circle space), for a row the
/// caller lays out itself inside `ui.horizontal` (Properties panels).
/// What follows starts at the field column.
pub(crate) fn label(ui: &mut Ui, label: &str) -> Response {
    rows::label_cell(ui, label)
}

/// Lays out `add` across the rest of the row, right to left: a number
/// field, colour swatch or dropdown stretches to the field column's right
/// edge (UIC-113).
pub(crate) fn fill<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = rows::rest_width(ui).max(40.);
    ui.allocate_ui_with_layout(
        vec2(width, ROW_HEIGHT),
        // Main align Max: egui buttons and number fields place their text
        // by the layout's horizontal align, so this right-aligns the text.
        Layout::right_to_left(Align::Center).with_main_align(Align::Max),
        |ui| {
            ui.spacing_mut().interact_size = vec2(width, ROW_HEIGHT);
            ui.spacing_mut().combo_width = width;
            add(ui)
        },
    )
    .inner
}

/// A vector as one row per component (UIC-114): "Position X", then just
/// the axis ("Y", "Z"), each with its own field filling the field column.
/// `add` draws component `k`'s field. Every row shows `tip` on hover.
pub(crate) fn vector(
    ui: &mut Ui,
    label: &str,
    axes: &[&str],
    tip: &str,
    mut add: impl FnMut(&mut Ui, usize),
) {
    for (k, axis) in axes.iter().enumerate() {
        let shown = if k == 0 {
            format!("{label} {axis}")
        } else {
            (*axis).to_owned()
        };
        let response = field_row(ui, &shown, |ui| add(ui, k)).response;
        if !tip.is_empty() {
            response.on_hover_text(tip);
        }
    }
}

/// `row` with its control filling the field column (see `fill`).
pub(crate) fn field_row<R>(
    ui: &mut Ui,
    label: &str,
    add: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    row(ui, label, |ui| fill(ui, add))
}

/// A row: `label` in the label column, then whatever `add` draws in the
/// field column. The response is the label's.
pub(crate) fn row<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    rows::row(ui, label, add)
}

/// A checkbox row (UIC-115): no left label, the box at the field column's
/// start and its name to the right. Clicking either toggles it.
pub(crate) fn check(ui: &mut Ui, label: &str, value: &mut bool) -> Response {
    rows::check(ui, label, value)
}

/// A dropdown row picking one of `options` (value, shown name). Returns true
/// when the choice changed.
pub(crate) fn choice<T: PartialEq + Clone>(
    ui: &mut Ui,
    id: &str,
    label: &str,
    value: &mut T,
    options: &[(T, &str)],
) -> InnerResponse<bool> {
    // UIC-118: "(mixed)" until picked; any pick then writes every item.
    let (mixed, layers) = crate::value_display::take_mixed_layers();
    let current = if mixed {
        rows::MIXED.to_owned()
    } else {
        options
            .iter()
            .find(|(v, _)| v == value)
            .map_or("", |(_, name)| *name)
            .to_owned()
    };
    dropdown(ui, id, label, &current, |ui| {
        let mut changed = false;
        for (option, name) in options {
            let on = !mixed && option == value;
            if ui.selectable_label(on, *name).clicked() && (mixed || option != value) {
                *value = option.clone();
                changed = true;
                // MLE-06: a pick sets every layer.
                if layers {
                    crate::value_display::note_mixed_commit();
                }
            }
        }
        changed
    })
}

/// A dropdown row with caller-drawn entries. `shown` is the closed text. The
/// inner value is `contents`' result, or `R::default()` while closed.
pub(crate) fn dropdown<R: Default>(
    ui: &mut Ui,
    id: &str,
    label: &str,
    shown: &str,
    contents: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    dropdown_with_close_behavior(
        ui,
        id,
        label,
        shown,
        PopupCloseBehavior::CloseOnClick,
        contents,
    )
}

/// A dropdown that can keep its popup open during clicks on an editor.
pub(crate) fn dropdown_with_close_behavior<R: Default>(
    ui: &mut Ui,
    id: &str,
    label: &str,
    shown: &str,
    close: PopupCloseBehavior,
    contents: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    rows::row(ui, label, |ui| {
        let combo = ComboBox::from_id_salt(id)
            .width(ui.available_width().max(40.))
            .height(320.)
            .close_behavior(close)
            // Long names truncate instead of widening the panel.
            .truncate()
            .selected_text(shown)
            .show_ui(ui, contents);
        InnerResponse::new(combo.inner.unwrap_or_default(), combo.response)
    })
    .inner
}

/// Height of a dropdown entry with a picture: tall enough for a curve to
/// read, still close to a plain entry so long lists stay scannable.
const THUMB_ENTRY_HEIGHT: f32 = 26.;
/// The picture tile's size: a little wider than tall, like a bevel's
/// cross-section.
const THUMB_TILE: Vec2 = vec2(40., 20.);
/// Space around the tile and between it and the name.
const THUMB_GAP: f32 = 6.;
/// Inset of the drawing inside its tile, so the line clears the edge.
const THUMB_INSET: f32 = 3.;
/// Paints a picture into a tile in a colour (`tool_form::Thumb`'s shape).
pub(crate) type DrawThumb<'a> = &'a dyn Fn(&Ui, Rect, Color32);

/// A dropdown entry with a small picture left of its name (profile
/// pickers: the shape's curve). It highlights like a plain entry (hover,
/// picked) and takes a click anywhere on the row. `draw` gets the tile
/// and the text colour; with `None` the tile stays empty, so names line
/// up with the entries that have one ("None").
pub(crate) fn thumb_entry(
    ui: &mut Ui,
    selected: bool,
    name: &str,
    draw: Option<DrawThumb<'_>>,
) -> Response {
    let width = ui.available_width().max(THUMB_TILE.x + 3. * THUMB_GAP);
    let (rect, response) = ui.allocate_exact_size(vec2(width, THUMB_ENTRY_HEIGHT), Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&response, selected);
        let painter = ui.painter();
        if selected || response.hovered() {
            painter.rect_filled(rect, visuals.corner_radius, visuals.bg_fill);
        }
        let tile = Rect::from_min_size(
            pos2(rect.left() + THUMB_GAP, rect.center().y - THUMB_TILE.y / 2.),
            THUMB_TILE,
        );
        painter.rect_filled(tile, 2., ui.visuals().extreme_bg_color);
        let colour = visuals.text_color();
        if let Some(draw) = draw {
            draw(ui, tile.shrink(THUMB_INSET), colour);
        }
        painter.text(
            pos2(tile.right() + THUMB_GAP, rect.center().y),
            Align2::LEFT_CENTER,
            name,
            TextStyle::Button.resolve(ui.style()),
            colour,
        );
    }
    response.on_hover_text(name)
}

/// A read-only value row (text the user can't change here).
pub(crate) fn value(ui: &mut Ui, label: &str, value: &str) -> Response {
    rows::value(ui, label, value)
}

/// A full-width button with no left label (UIC-116).
pub(crate) fn button(ui: &mut Ui, label: &str) -> Response {
    rows::button(ui, label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Context, Pos2, RawInput, Rect};

    fn frame(draw: impl FnMut(&mut Ui)) -> egui::FullOutput {
        let ctx = Context::default();
        let mut draw = draw;
        ctx.run(
            RawInput {
                // Wide enough for "Max. Smoothing Angle" beside its
                // field; narrower, it goes above it (UIC-319).
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400., 400.))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| draw(ui));
            },
        )
    }

    /// Every label ends at the same x, and every control starts after it.
    #[test]
    fn labels_share_one_right_edge_and_controls_one_left_edge() {
        let mut labels = Vec::new();
        let mut controls = Vec::new();
        frame(|ui| {
            labels.clear();
            controls.clear();
            let r = row(ui, "Shift", |ui| ui.button("1 m"));
            labels.push(r.response.rect.right());
            controls.push(r.inner.rect.left());
            let r = row(ui, "Max. Smoothing Angle", |ui| ui.button("45°"));
            assert!(
                r.response.rect.width() > 40.,
                "label drawn: {:?}",
                r.response.rect
            );
            labels.push(r.response.rect.right());
            controls.push(r.inner.rect.left());
            let mut on = false;
            check(ui, "Group Polygons", &mut on);
            let mut v = 1;
            let d = choice(ui, "t", "Mode", &mut v, &[(1, "One"), (2, "Two")]);
            controls.push(d.response.rect.left());
            assert!(
                d.response.rect.right() <= ui.max_rect().right() + 0.5,
                "dropdown overflows: {:?} in {:?}",
                d.response.rect,
                ui.max_rect()
            );
        });
        let first = labels[0];
        assert!(labels.iter().all(|x| (x - first).abs() < 0.5), "{labels:?}");
        // Controls start in the control column, right of every label.
        assert!(
            controls.iter().all(|x| *x > first),
            "{controls:?} vs {first}"
        );
    }

    /// A picture entry draws its picture in a tile left of the name and
    /// takes a click anywhere on the row, the tile included.
    #[test]
    fn thumb_entry_draws_its_picture_left_of_the_name_and_clicks_anywhere() {
        let tiles = std::cell::RefCell::new(Vec::new());
        let mut row = Rect::NOTHING;
        frame(|ui| {
            tiles.borrow_mut().clear();
            let draw = |_: &Ui, tile: Rect, _: Color32| tiles.borrow_mut().push(tile);
            row = thumb_entry(ui, true, "Round", Some(&draw)).rect;
            thumb_entry(ui, false, "None", None);
        });
        let tiles = tiles.into_inner();
        assert_eq!(tiles.len(), 1, "None draws no picture");
        let tile = tiles[0];
        assert!(row.contains_rect(tile), "{tile:?} in {row:?}");
        assert!((row.height() - THUMB_ENTRY_HEIGHT).abs() < 0.5);
        // The tile sits on the left, clear of the name.
        assert!(tile.right() < row.left() + THUMB_TILE.x + 2. * THUMB_GAP);
        assert!(tile.width() > tile.height(), "a wide cross-section tile");
    }
}
