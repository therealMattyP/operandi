## What's new

- **Form Editor**: long names stay on one line instead of wrapping onto a second, which showed most with Japanese names. A pie's buttons widen to fit their names while there's room, as they do in the open pie; a name that still doesn't fit ends in "…", and pointing at it shows it whole.

## Build log

- Reported by a Japanese user: long names wrapped while editing a form. The pie preview laid labels out in a fixed 120 px slot with wrapping on; the form's name above the drawing, the Inspector's title and the other-form list wrapped too (UIC-313, UIC-319, branch form-editor-long-names). `form_editor_pie.rs` `ring_rect`, `one_line`; `form_editor_canvas.rs` `fit_name`. Tests: `form_editor_long_name_tests.rs` (three failed before). Compared before and after in the running Linux app. The command box still wraps on purpose (#2777), and so do the orange notes on shared forms.
