//! The text editor window for an op's long text (#160): the Rich Text
//! op's document, opened from Edit Text… under its Text row.
//!
//! A resizable window with the whole text in a multi-line field, a row of
//! formatting buttons for TypeOp's Markdown (Bold, Italic, heading level,
//! material; typeop_markup.rs) and Apply. As with every typed field
//! (UIC-51) the scene changes only when the text is accepted: Apply,
//! Cmd+Enter, closing the window, or, with Live on, a pause in typing.
//! Each accept is one undo step (MeshOpSet). Revert (Esc) goes back to
//! the op's text.
//!
//! Provisional (2026-11-29): the window floats inside the main window
//! like Edit Gradient, not as its own OS window (UIC-183); the kit's
//! editor was a formatted (WYSIWYG) view, this one edits the Markdown
//! source with buttons for the marks.
use crate::unavailable::Gate as _;
use crate::*;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::typeop_markup::{self as markup, Wrap};
use std::ops::Range;

/// Seconds of no typing before Live applies.
const LIVE_PAUSE: f64 = 0.7;

#[derive(Clone, Debug)]
pub(crate) struct TextEditorWindow {
    pub op: OpRef,
    /// The op value it edits (`text`).
    pub key: String,
    /// The window's title: the op's and the row's label.
    pub title: String,
    /// The text being edited.
    pub draft: String,
    /// The op's text the draft started from, to tell typed changes from
    /// outside ones (undo, a script).
    pub base: String,
    /// The field's selection, in characters.
    pub selection: Range<usize>,
    /// A selection to put back after a button edited the text.
    pub reselect: Option<Range<usize>>,
    pub live: bool,
    /// The material name for the Material button.
    pub material: String,
    /// When the draft last changed (egui time, seconds).
    pub typed_at: f64,
}

/// What the window asks for this frame.
#[derive(Default)]
struct Asked {
    apply: bool,
    revert: bool,
    wrap: Option<Wrap>,
    heading: Option<usize>,
}

impl Operandi {
    /// The op's text value `key`, if the op is still there.
    fn op_text(&self, op: OpRef, key: &str) -> Option<String> {
        let stack = self.editor.scene.item(op.item)?.mesh_stack.as_ref()?;
        let o = stack.ops.iter().find(|o| o.id == op.op)?;
        Some(o.kind.values().get(key)?.as_str()?.to_owned())
    }

    /// Opens the editor on `op`'s value `key` (or brings it to the front
    /// when it's open on it already).
    pub(crate) fn open_text_editor(&mut self, op: OpRef, key: &str, title: String) {
        if let Some(w) = &self.text_editor
            && w.op == op
            && w.key == key
        {
            return;
        }
        // Text typed in the editor for another op is kept, not lost.
        self.apply_text_editor();
        let text = self.op_text(op, key).unwrap_or_default();
        let end = text.chars().count();
        self.text_editor = Some(TextEditorWindow {
            op,
            key: key.to_owned(),
            title,
            draft: text.clone(),
            base: text,
            selection: end..end,
            reselect: None,
            live: false,
            material: "Highlight".into(),
            typed_at: 0.,
        });
    }

    /// Applies the editor's typed text to its op, as one undo step.
    pub(crate) fn apply_text_editor(&mut self) {
        let Some(w) = self.text_editor.as_mut() else {
            return;
        };
        if w.draft == w.base {
            return;
        }
        w.base = w.draft.clone();
        let (op, key, text) = (w.op, w.key.clone(), w.draft.clone());
        let mut values = serde_json::Map::new();
        values.insert(key, text.into());
        self.run(Command::MeshOpSet { op, values });
    }

    pub(crate) fn text_editor_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.text_editor.take() else {
            return;
        };
        // Its op went away (deleted, undone): the window goes too.
        let Some(current) = self.op_text(w.op, &w.key) else {
            return;
        };
        if current != w.base {
            // Changed from outside: follow it unless something is typed.
            if w.draft == w.base {
                w.draft = current.clone();
            }
            w.base = current;
        }
        let now = ctx.input(|i| i.time);
        let mut open = true;
        let mut asked = Asked::default();
        let edit_id = egui::Id::new("rich-text-editor-text");
        egui::Window::new(format!("Edit Text: {}", w.title))
            .id(egui::Id::new("rich-text-editor"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([560., 380.])
            .min_size([320., 200.])
            .show(ctx, |ui| {
                let json = markup::is_json(&w.draft);
                let why = crate::unavailable::unless(
                    !json,
                    "A TypeOp JSON document carries its own formatting",
                );
                format_toolbar(ui, &mut w, &mut asked, why);
                ui.add_space(2.);
                let footer = 28.;
                let height = (ui.available_height() - footer).max(60.);
                let out = egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        crate::controls::field_edit::multiline(&mut w.draft)
                            .id(edit_id)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY)
                            .desired_rows(12)
                            .min_size(egui::vec2(0., height))
                            .show(ui)
                    })
                    .inner;
                crate::numeric_tab::register(ui, &out.response, Some(&w.draft));
                if out.response.changed() {
                    w.typed_at = now;
                }
                if let Some(r) = out.cursor_range {
                    w.selection = r.as_sorted_char_range();
                }
                if out.response.has_focus() {
                    ui.input_mut(|i| {
                        if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter) {
                            asked.apply = true;
                        }
                        if !json && i.consume_key(egui::Modifiers::COMMAND, egui::Key::B) {
                            asked.wrap = Some(Wrap::Bold);
                        }
                        if !json && i.consume_key(egui::Modifiers::COMMAND, egui::Key::I) {
                            asked.wrap = Some(Wrap::Italic);
                        }
                        if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                            asked.revert = true;
                        }
                    });
                }
                if let Some(sel) = w.reselect.take() {
                    let mut state = out.state;
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(sel.start),
                            egui::text::CCursor::new(sel.end),
                        )));
                    state.store(ui.ctx(), edit_id);
                    ui.ctx().memory_mut(|m| m.request_focus(edit_id));
                    w.selection = sel;
                }
                ui.horizontal(|ui| {
                    let pending = w.draft != w.base;
                    ui.checkbox(&mut w.live, "Live")
                        .on_hover_text("Apply on its own when typing pauses");
                    if pending {
                        ui.weak("Not applied yet");
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let why = crate::unavailable::unless(
                            pending,
                            "Nothing typed since the last Apply",
                        );
                        if ui
                            .gated(why, egui::Button::new("Apply"))
                            .on_hover_text("Use this text (Cmd+Enter)")
                            .clicked()
                        {
                            asked.apply = true;
                        }
                        if ui
                            .gated(why, egui::Button::new("Revert"))
                            .on_hover_text("Back to the op's text (Esc)")
                            .clicked()
                        {
                            asked.revert = true;
                        }
                    });
                });
            });
        if let Some(wrap) = asked.wrap {
            let (text, sel) = markup::toggle_wrap(&w.draft, w.selection.clone(), &wrap);
            w.draft = text;
            w.reselect = Some(sel);
            w.typed_at = now;
        }
        if let Some(level) = asked.heading {
            let (text, cursor) = markup::set_heading(&w.draft, w.selection.start, level);
            w.draft = text;
            w.reselect = Some(cursor..cursor);
            w.typed_at = now;
        }
        if asked.revert {
            w.draft = w.base.clone();
            let end = w.draft.chars().count();
            w.reselect = Some(end.min(w.selection.end)..end.min(w.selection.end));
        }
        if w.live && w.draft != w.base {
            let wait = LIVE_PAUSE - (now - w.typed_at);
            if wait <= 0. {
                asked.apply = true;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            }
        }
        self.text_editor = Some(w);
        // Closing keeps what was typed (a click elsewhere commits, UIC-51).
        if asked.apply || !open {
            self.apply_text_editor();
        }
        if !open {
            self.text_editor = None;
        }
    }
}

/// The formatting row: Bold, Italic, the line's heading style and a
/// material wrap (all greyed for a TypeOp JSON document).
fn format_toolbar(
    ui: &mut egui::Ui,
    w: &mut TextEditorWindow,
    asked: &mut Asked,
    why: Option<&'static str>,
) {
    ui.horizontal(|ui| {
        let bold = egui::Button::new(egui::RichText::new("B").strong());
        if ui
            .gated(why, bold)
            .on_hover_text("Bold: **text** (Cmd+B)")
            .clicked()
        {
            asked.wrap = Some(Wrap::Bold);
        }
        let italic = egui::Button::new(egui::RichText::new("I").italics());
        if ui
            .gated(why, italic)
            .on_hover_text("Italic: *text* (Cmd+I)")
            .clicked()
        {
            asked.wrap = Some(Wrap::Italic);
        }
        ui.separator();
        let level = markup::heading_level(&w.draft, w.selection.start);
        ui.gated_ui(why, |ui| {
            let names = ["Body", "Heading 1", "Heading 2", "Heading 3"];
            ComboBox::from_id_salt("rich-text-heading")
                .selected_text(names[level])
                .width(96.)
                .show_ui(ui, |ui| {
                    for (l, n) in names.iter().enumerate() {
                        if ui.selectable_label(l == level, *n).clicked() {
                            asked.heading = Some(l);
                        }
                    }
                })
                .response
                .on_hover_text("The line's style: # Heading 1, ## 2, ### 3")
        });
        ui.separator();
        ui.gated_ui(why, |ui| {
            let field = ui
                .add(
                    crate::controls::field_edit::singleline(&mut w.material)
                        .desired_width(90.)
                        .hint_text("Material"),
                )
                .on_hover_text("The material name the Material button uses");
            crate::numeric_tab::register(ui, &field, Some(&w.material));
            let ok = !w.material.trim().is_empty();
            if ui
                .gated(
                    crate::unavailable::unless(ok, "Type a material name first"),
                    egui::Button::new("Material"),
                )
                .on_hover_text(
                    "Give the selection this material: {mat:Name}text{/mat}; \
                     again to take it off",
                )
                .clicked()
            {
                asked.wrap = Some(Wrap::Material(w.material.trim().to_owned()));
            }
        });
    });
}

/// The first line of `text`, for the Text row's preview.
pub(crate) fn preview_line(text: &str) -> String {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or("");
    let more = lines.next().is_some();
    if first.is_empty() {
        "(empty)".into()
    } else if more {
        format!("{first} …")
    } else {
        first.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::preview_line;

    #[test]
    fn the_text_row_previews_the_first_line() {
        assert_eq!(preview_line("# Title\n\nbody"), "# Title …");
        assert_eq!(preview_line("one line"), "one line");
        assert_eq!(preview_line("  \n "), "(empty)");
    }
}
