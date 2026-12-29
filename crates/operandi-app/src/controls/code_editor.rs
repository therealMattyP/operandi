//! A Python code editor: a multi-line text field with line numbers in a
//! gutter, Python colouring and a marked error line. The Python Mesh Op
//! uses it in Properties (python_meshop_ui.rs); any other script field
//! can. pyMop's editor (MIT, see NOTICE) has the same comforts; this is
//! written for egui.
//!
//! The colouring is a small tokenizer of its own (keywords, strings,
//! comments, numbers, the names `def` and `class` introduce): enough to
//! read a script by, not a parser. A string left open colours to the end
//! of its line (a triple-quoted one to the end of the text), so typing
//! never makes the rest of the script jump about.
//!
//! UI note: a code field is one of the multi-line fields the form rows
//! (UIC-125) have no kind for; it keeps the field look (Field Text, the
//! field frame) and Tab moves on as in every field (UIC-51).
use eframe::egui::{self, Color32, FontId, TextFormat, text::LayoutJob};
use std::ops::Range;
use std::sync::Arc;

/// What a stretch of code is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Token {
    Plain,
    Keyword,
    /// True, False, None.
    Constant,
    /// The name after `def` or `class`.
    Definition,
    Str,
    Number,
    Comment,
}

const KEYWORDS: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield",
];
const CONSTANTS: &[&str] = &["True", "False", "None"];

fn ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// The coloured stretches of `code`, as byte ranges in order. Stretches
/// not listed are plain.
pub(crate) fn highlight(code: &str) -> Vec<(Range<usize>, Token)> {
    let b = code.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut after_def = false;
    while i < b.len() {
        let c = b[i];
        if c == b'#' {
            let end = code[i..].find('\n').map_or(b.len(), |n| i + n);
            out.push((i..end, Token::Comment));
            i = end;
        } else if let Some(end) = string_end(b, i) {
            out.push((i..end, Token::Str));
            i = end;
        } else if c.is_ascii_digit() && (i == 0 || !ident_char(b[i - 1])) {
            let start = i;
            while i < b.len() && (ident_char(b[i]) || b[i] == b'.') {
                i += 1;
            }
            out.push((start..i, Token::Number));
        } else if ident_char(c) {
            let start = i;
            while i < b.len() && ident_char(b[i]) {
                i += 1;
            }
            let word = &code[start..i];
            if after_def {
                out.push((start..i, Token::Definition));
                after_def = false;
            } else if KEYWORDS.contains(&word) {
                out.push((start..i, Token::Keyword));
                after_def = word == "def" || word == "class";
            } else if CONSTANTS.contains(&word) {
                out.push((start..i, Token::Constant));
            }
        } else {
            if !c.is_ascii_whitespace() {
                after_def = false;
            }
            i += 1;
        }
    }
    out
}

/// Where a string starting at `i` (with an optional r/b/f/u prefix)
/// ends, past its closing quote; `None` when no string starts there.
fn string_end(b: &[u8], i: usize) -> Option<usize> {
    if i > 0 && ident_char(b[i - 1]) {
        return None;
    }
    let mut q = i;
    while q < b.len() && q - i < 2 && matches!(b[q].to_ascii_lowercase(), b'r' | b'b' | b'f' | b'u')
    {
        q += 1;
    }
    let quote = *b.get(q).filter(|c| **c == b'"' || **c == b'\'')?;
    let raw = b[i..q].iter().any(|c| c.eq_ignore_ascii_case(&b'r'));
    let triple = b.len() >= q + 3 && b[q + 1] == quote && b[q + 2] == quote;
    let mut j = q + if triple { 3 } else { 1 };
    while j < b.len() {
        if b[j] == b'\\' && !raw {
            j += 2;
            continue;
        }
        if !triple && b[j] == b'\n' {
            return Some(j);
        }
        if b[j] == quote && (!triple || (j + 2 < b.len() && b[j + 1] == quote && b[j + 2] == quote))
        {
            return Some(j + if triple { 3 } else { 1 });
        }
        j += 1;
    }
    Some(b.len())
}

/// The byte range of 1-based line `line` in `code`, without its newline.
pub(crate) fn line_range(code: &str, line: u32) -> Option<Range<usize>> {
    let mut start = 0;
    for (n, text) in code.split('\n').enumerate() {
        if n + 1 == line as usize {
            return Some(start..start + text.len());
        }
        start += text.len() + 1;
    }
    None
}

/// The colours of the tokens, read from the field colour so they hold on
/// light and dark schemes.
fn colour(token: Token) -> Color32 {
    let ink = crate::theme::field_ink();
    let light_field = crate::theme::field().r() as u32
        + crate::theme::field().g() as u32
        + crate::theme::field().b() as u32
        > 3 * 128;
    let pick = |dark: (u8, u8, u8), light: (u8, u8, u8)| {
        let (r, g, b) = if light_field { light } else { dark };
        Color32::from_rgb(r, g, b)
    };
    match token {
        Token::Plain => ink,
        Token::Keyword => pick((0xd7, 0x8c, 0x4c), (0xa0, 0x4b, 0x0c)),
        Token::Constant => pick((0xc7, 0x8f, 0xd8), (0x7a, 0x3a, 0x99)),
        Token::Definition => pick((0x6c, 0xb6, 0xe8), (0x1d, 0x5f, 0xa8)),
        Token::Str => pick((0x9c, 0xc6, 0x7a), (0x3d, 0x7a, 0x2a)),
        Token::Number => pick((0x6f, 0xc7, 0xc2), (0x13, 0x7a, 0x74)),
        Token::Comment => crate::theme::weak_text(),
    }
}

/// The text laid out in colour, with `error` (a byte range) marked.
fn layout(code: &str, font: FontId, wrap: f32, error: Option<Range<usize>>) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    let mark = crate::theme::error().gamma_multiply(0.28);
    let mut cuts = vec![0, code.len()];
    let tokens = highlight(code);
    for (r, _) in &tokens {
        cuts.extend([r.start, r.end]);
    }
    if let Some(e) = &error {
        // The whole row is marked, an empty one too (its newline).
        cuts.extend([e.start, (e.end + 1).min(code.len())]);
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut t = 0;
    for w in cuts.windows(2) {
        let (a, z) = (w[0], w[1]);
        while t < tokens.len() && tokens[t].0.end <= a {
            t += 1;
        }
        let token = tokens
            .get(t)
            .filter(|(r, _)| r.start <= a && z <= r.end)
            .map_or(Token::Plain, |(_, k)| *k);
        let mut format = TextFormat::simple(font.clone(), colour(token));
        if error.as_ref().is_some_and(|e| a >= e.start && a <= e.end) {
            format.background = mark;
        }
        if token == Token::Comment {
            format.italics = true;
        }
        job.append(&code[a..z], 0.0, format);
    }
    job
}

/// The width of the line-number gutter for `lines` lines.
fn gutter_width(ui: &egui::Ui, lines: usize) -> f32 {
    let digits = lines.max(1).to_string().len().max(2) as f32;
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let w = ui.fonts_mut(|f| f.glyph_width(&font, '0'));
    digits * w + 10.0
}

/// Draws the editor for `code`, `id` naming its state, with
/// `error_line` (1-based) marked, at least `rows` rows tall.
pub(crate) fn show(
    ui: &mut egui::Ui,
    id: egui::Id,
    code: &mut String,
    error_line: Option<u32>,
    rows: usize,
    hint: &str,
) -> egui::text_edit::TextEditOutput {
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let gutter = gutter_width(ui, code.split('\n').count());
    let mut layouter =
        |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| -> Arc<egui::Galley> {
            let text = text.as_str();
            let error = error_line.and_then(|l| line_range(text, l));
            let job = layout(text, font.clone(), wrap, error);
            ui.fonts_mut(|f| f.layout_job(job))
        };
    let out = crate::controls::field_edit::multiline(code)
        .id(id)
        .code_editor()
        .desired_rows(rows)
        .desired_width(f32::INFINITY)
        .margin(egui::Margin {
            left: gutter.min(120.0) as i8,
            right: 4,
            top: 2,
            bottom: 2,
        })
        .hint_text(hint)
        .layouter(&mut layouter)
        .show(ui);
    // UIC-51: Tab moves on to the next field, as in every text field
    // (indent with spaces).
    crate::numeric_tab::register(ui, &out.response, None);
    paint_gutter(ui, &out, gutter, error_line);
    out
}

/// Line numbers beside each row that starts a line; the error's in the
/// error colour.
fn paint_gutter(
    ui: &egui::Ui,
    out: &egui::text_edit::TextEditOutput,
    gutter: f32,
    error_line: Option<u32>,
) {
    let painter = ui.painter_at(out.text_clip_rect.expand2(egui::vec2(gutter, 0.0)));
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let left = out.response.rect.left();
    let line_x = left + gutter - 4.0;
    painter.vline(
        line_x,
        out.response.rect.y_range().shrink(3.0),
        egui::Stroke::new(1.0_f32, crate::theme::border()),
    );
    let mut line = 1u32;
    let mut starts_line = true;
    for row in &out.galley.rows {
        if starts_line {
            let rect = row.rect().translate(out.galley_pos.to_vec2());
            let colour = if Some(line) == error_line {
                crate::theme::error()
            } else {
                crate::theme::weak_text()
            };
            painter.text(
                egui::pos2(line_x - 4.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                line.to_string(),
                font.clone(),
                colour,
            );
        }
        starts_line = row.row.ends_with_newline;
        if starts_line {
            line += 1;
        }
    }
}

/// Puts the cursor at the start of 1-based `line` of `code` in the
/// editor `id` and focuses it (a log's error, clicked).
pub(crate) fn go_to_line(ctx: &egui::Context, id: egui::Id, code: &str, line: u32) {
    let Some(range) = line_range(code, line) else {
        return;
    };
    let at = code[..range.start].chars().count();
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    let cursor = egui::text::CCursor::new(at);
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(cursor)));
    state.store(ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(code: &str) -> Vec<(&str, Token)> {
        highlight(code)
            .into_iter()
            .map(|(r, t)| (&code[r], t))
            .collect()
    }

    #[test]
    fn keywords_strings_comments_and_numbers_are_coloured() {
        let code = "def run(mesh, channels):\n    # lift\n    return mesh if x > 1.5 else None\n";
        assert_eq!(
            tokens(code),
            vec![
                ("def", Token::Keyword),
                ("run", Token::Definition),
                ("# lift", Token::Comment),
                ("return", Token::Keyword),
                ("if", Token::Keyword),
                ("1.5", Token::Number),
                ("else", Token::Keyword),
                ("None", Token::Constant),
            ]
        );
        assert_eq!(
            tokens("s = 'a#b' + f\"x\\\"y\" + r'\\d'"),
            vec![
                ("'a#b'", Token::Str),
                ("f\"x\\\"y\"", Token::Str),
                ("r'\\d'", Token::Str)
            ]
        );
        assert_eq!(tokens("v2 = x1"), vec![], "digits inside names are names");
    }

    #[test]
    fn open_and_triple_quoted_strings_stop_where_they_should() {
        // An open string ends at its line, so the next line still colours.
        assert_eq!(
            tokens("a = 'open\nb = 1"),
            vec![("'open", Token::Str), ("1", Token::Number)]
        );
        let code = "\"\"\"one\ntwo\"\"\" + 3";
        assert_eq!(
            tokens(code),
            vec![("\"\"\"one\ntwo\"\"\"", Token::Str), ("3", Token::Number)]
        );
    }

    #[test]
    fn line_ranges_count_from_one() {
        let code = "a\n\nccc";
        assert_eq!(line_range(code, 1), Some(0..1));
        assert_eq!(line_range(code, 2), Some(2..2));
        assert_eq!(line_range(code, 3), Some(3..6));
        assert_eq!(line_range(code, 4), None);
        assert_eq!(line_range(code, 0), None);
    }

    #[test]
    fn the_layout_marks_the_error_line_and_keeps_the_text() {
        let code = "x = 1\ny = 'a'\nz";
        let job = layout(
            code,
            FontId::monospace(12.0),
            f32::INFINITY,
            line_range(code, 2),
        );
        assert_eq!(job.text, code);
        let marked: String = job
            .sections
            .iter()
            .filter(|s| s.format.background != Color32::TRANSPARENT)
            .map(|s| &code[s.byte_range.clone()])
            .collect();
        assert_eq!(marked, "y = 'a'\n");
    }
}
