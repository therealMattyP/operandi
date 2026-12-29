//! Text boxes drawn in the Field Text colour.
//!
//! egui draws a text box's text in the one interface text colour unless the
//! box names its own. A scheme with light fields (Hazy Gray: light
//! blue-grey fields with black text, spec hazy-gray-ui-2026-12-16) needs
//! the text to follow the field instead, so every text box is made here.
//! Field Text follows Text unless a scheme or the user sets it, so other
//! schemes look as before.
use eframe::egui::{FontSelection, Response, TextBuffer, TextEdit, Ui, text::LayoutJob};

/// A one-line text box in the Field Text colour. A box that sets its own
/// `text_color` afterwards keeps that colour.
pub(crate) fn singleline(text: &mut dyn TextBuffer) -> TextEdit<'_> {
    TextEdit::singleline(text).text_color(crate::theme::field_ink())
}

/// A multi-line text box in the Field Text colour.
pub(crate) fn multiline(text: &mut dyn TextBuffer) -> TextEdit<'_> {
    TextEdit::multiline(text).text_color(crate::theme::field_ink())
}

/// Rows a command box starts with: most command lines fit in two.
const COMMAND_ROWS: usize = 2;

/// A box for one command line, in the Field Text colour (#2777). A long
/// line wraps and the box grows to show all of it. It is still one line:
/// Enter sets it (UIC-51) and a pasted line break becomes a space.
pub(crate) fn add_command_line(
    ui: &mut Ui,
    text: &mut dyn TextBuffer,
    hint: &str,
    width: f32,
) -> Response {
    let mut wrapped = |ui: &Ui, text: &dyn TextBuffer, wrap_width: f32| {
        let font = FontSelection::default().resolve(ui.style());
        let ink = crate::theme::field_ink();
        let job = LayoutJob::simple(text.as_str().to_owned(), font, ink, wrap_width);
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let edit = singleline(text)
        .hint_text(hint)
        .clip_text(false)
        .desired_rows(COMMAND_ROWS)
        .desired_width(width)
        .layouter(&mut wrapped);
    ui.add(edit)
}

/// `ui.text_edit_singleline` in the Field Text colour: a plain one-line
/// box added straight to `ui`. Like egui's own shortcut, the Tab-order
/// guard (`numeric_tab`) doesn't check these; the boxes that used it
/// were never in the Tab order, and this change only recolours them.
pub(crate) fn add_singleline(ui: &mut Ui, text: &mut dyn TextBuffer) -> Response {
    ui.add(singleline(text))
}
