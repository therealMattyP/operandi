//! The Display rows that colour simulated points by a value, shared by
//! the Particles tab and a Material Body's tab
//! (`physics_point_values.rs` `ColorByValue`, PHYS-Q74).

use crate::egui::{self, Ui};
use crate::unavailable::Gate;
use operandi_core::physics_point_values::{ColorByValue, ColorEdit};

/// Color By (a value's name; empty keeps the item's colour), then Low
/// Color, High Color, From and To, greyed while Color By is empty
/// (UIC-117).
pub(crate) fn rows(ui: &mut Ui, id: egui::Id, c: &mut ColorByValue) {
    crate::option_row::field_row(ui, "Color By", |ui| {
        // Typed into a copy and taken on Enter or leaving the field, so a
        // name is one undo step, not one per letter.
        let key = id.with("color by text");
        let mut text: String = ui
            .data_mut(|d| d.get_temp(key))
            .unwrap_or_else(|| c.value.clone());
        let field = ui.add(egui::TextEdit::singleline(&mut text).hint_text("none"));
        crate::numeric_tab::register(ui, &field, Some(&text));
        if field.has_focus() {
            text.retain(|ch| ch.is_ascii_alphanumeric() || ch == '_');
            ui.data_mut(|d| d.insert_temp(key, text));
        } else {
            if field.lost_focus() {
                c.value = text;
            }
            ui.data_mut(|d| d.remove::<String>(key));
        }
        field.on_hover_text(
            "Shows the points in colours by this value: Low Color at From and below, High Color \
             at To and above, a blend between. Empty: the item's one colour. Only the drawing",
        );
    });
    let why = crate::unavailable::unless(c.is_on(), "Name a value in Color By first");
    ui.gated_ui(why, |ui| {
        for (label, rgb) in [("Low Color", &mut c.low), ("High Color", &mut c.high)] {
            crate::option_row::field_row(ui, label, |ui| {
                crate::colour_field::show(ui, rgb, crate::colour_field::Options::theme());
            });
        }
        for (label, v) in [("Color From", &mut c.from), ("Color To", &mut c.to)] {
            crate::option_row::field_row(ui, label, |ui| {
                ui.add(
                    crate::numeric_tab::DragValue::new(v)
                        .speed(0.01)
                        .range(-1.0e9..=1.0e9),
                )
                .on_hover_text("The value that shows as Low Color (From) or High Color (To)");
            });
        }
    });
}

/// The one colour setting `rows` changed, as an edit.
pub(crate) fn change(old: &ColorByValue, new: &ColorByValue) -> Option<ColorEdit> {
    [
        (old.value != new.value).then(|| ColorEdit::Value(new.value.clone())),
        (old.low != new.low).then_some(ColorEdit::Low(new.low)),
        (old.high != new.high).then_some(ColorEdit::High(new.high)),
        (old.from != new.from).then_some(ColorEdit::From(new.from)),
        (old.to != new.to).then_some(ColorEdit::To(new.to)),
    ]
    .into_iter()
    .flatten()
    .next()
}
