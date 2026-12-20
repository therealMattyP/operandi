//! The filter field on Preferences > Display > Colors (Jason 2026-12-16):
//! the colour list has grown long, so a field above it narrows the list as
//! you type (UIC-42: a long list gets a filter that narrows it live,
//! case-insensitively). It is always shown, like the Input Map editor's
//! search, because this page is a form, not a tree list with a tool row
//! (UIC-40/132 don't apply). Nothing here is saved.

use eframe::egui;

/// Room kept inside the field for the clear button (as the Add browser's
/// search, UIC-324).
const CLEAR_WIDTH: i8 = 20;

/// True when every word typed appears, ignoring case, in the colour's
/// section name or its label, so "handles" shows the whole Handles
/// section and "fill sel" finds "Selection Fill". Nothing typed matches all.
pub(crate) fn matches(filter: &str, group: &str, label: &str) -> bool {
    let haystack = format!("{group} {label}").to_lowercase();
    filter
        .split_whitespace()
        .all(|word| haystack.contains(&word.to_lowercase()))
}

/// True while the filter hides something (anything but spaces typed).
pub(crate) fn active(filter: &str) -> bool {
    !filter.trim().is_empty()
}

/// The full-width filter field, with a small × inside its right edge while
/// it holds text (UIC-324 look; tooltip UIC-04). Returns the field so the
/// caller can register it as a text editor (keys go to it, not to app
/// shortcuts).
pub(crate) fn field(ui: &mut egui::Ui, text: &mut String) -> egui::Response {
    let mut margin = egui::Margin::symmetric(4, 2);
    margin.right += CLEAR_WIDTH;
    let field = ui.add(
        crate::controls::field_edit::singleline(text)
            .id_salt("preferences-colors-filter")
            .hint_text("Filter colors")
            .margin(margin)
            .desired_width(ui.available_width()),
    );
    let field = field.on_hover_text("Show only the colors whose name or section has these words");
    // Tab reaches the field like every other text field.
    crate::numeric_tab::register(ui, &field, Some(text.as_str()));
    if !text.is_empty() {
        let mut rect = field.rect;
        rect.min.x = rect.max.x - f32::from(CLEAR_WIDTH);
        let clear = ui
            .place(
                rect,
                egui::Button::new("×").small().frame_when_inactive(false),
            )
            .on_hover_text("Clear Filter");
        if clear.clicked() {
            text.clear();
            field.request_focus();
            ui.ctx().request_repaint();
        }
    }
    field
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_typed_matches_everything() {
        assert!(matches("", "Viewport", "Background"));
        assert!(matches("   ", "Viewport", "Background"));
        assert!(!active("  "));
        assert!(active(" a "));
    }

    #[test]
    fn matches_label_or_section_ignoring_case() {
        assert!(matches("curv", "Geometry", "Curves"));
        assert!(matches("GEOMETRY", "Geometry", "Curves"));
        assert!(!matches("grid", "Geometry", "Curves"));
    }

    #[test]
    fn every_word_must_appear_in_any_order() {
        assert!(matches("fill sel", "Selection", "Selection Fill"));
        assert!(matches("selection fill", "Selection", "Selection Fill"));
        assert!(!matches("fill edge", "Selection", "Selection Fill"));
    }

    #[test]
    fn every_colour_can_be_found_by_its_label() {
        // Typing a row's whole label keeps that row; no label is blank.
        for entry in crate::theme::COLORS {
            assert!(!entry.label.trim().is_empty(), "{}", entry.key);
            assert!(
                matches(entry.label, entry.group, entry.label),
                "{}",
                entry.key
            );
        }
    }

    #[test]
    fn a_section_name_keeps_every_colour_in_it() {
        let handles: Vec<_> = crate::theme::COLORS
            .iter()
            .filter(|e| e.group == "Handles")
            .collect();
        assert!(!handles.is_empty());
        assert!(handles.iter().all(|e| matches("handles", e.group, e.label)));
    }

    /// Every text drawn this frame.
    fn drawn_texts(out: &egui::FullOutput) -> Vec<String> {
        out.shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.job.text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn colors_page_filter_narrows_the_list_and_clears_on_open() {
        use crate::settings::preferences::Page;
        use crate::tests::draw;
        let size = egui::vec2(1440., 900.);
        let mut a = crate::Operandi::empty();
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        crate::theme::set_overrides(&Default::default());
        // Geometry folded: a match inside still shows.
        crate::form::rows::set_folds(["Geometry".to_owned()].into());
        a.open_preferences();
        a.preferences_ui.page = Page::Colors;
        draw(&mut a, &ctx, size, vec![]);
        let all = drawn_texts(&draw(&mut a, &ctx, size, vec![]));
        assert!(
            all.iter().any(|t| t == "Render Window Background"),
            "{all:?}"
        );
        assert!(all.iter().any(|t| t == "Reset Section"));
        assert!(!all.iter().any(|t| t == "Curves"), "Geometry is folded");

        a.preferences_ui.color_filter = "CURVES".into();
        let some = drawn_texts(&draw(&mut a, &ctx, size, vec![]));
        assert!(some.iter().any(|t| t == "Curves"), "{some:?}");
        assert!(!some.iter().any(|t| t == "Render Window Background"));
        // Geometry is only partly listed: no Reset Section for it.
        assert!(!some.iter().any(|t| t == "Reset Section"));
        assert!(crate::form::rows::is_folded("Geometry", false));

        a.preferences_ui.color_filter = "no such colour".into();
        let none = drawn_texts(&draw(&mut a, &ctx, size, vec![]));
        assert!(
            none.iter()
                .any(|t| t == "No colors match \"no such colour\"."),
            "{none:?}"
        );

        a.open_preferences();
        assert!(a.preferences_ui.color_filter.is_empty());
        crate::form::rows::set_folds(Default::default());
    }
}
