//! Edge Subdivide's options (ESD-01..11): the Edge tab's button while
//! Option is held (OPS spec). The dialog asks for Percent and Segments; OK
//! runs `edge subdivide <count> [percent]`, so the record replays it
//! (UIC-224). The plain button always uses 50 % and 2 (ESD-02).
use crate::*;
use create_tools::curve_hands_on::CurveDialog;
use operandi_core::SUBDIVIDE_PERCENT;

pub(crate) const COMMAND: &str = "Edge Subdivide Options";
const TITLE: &str = "Edge Subdivide";
/// The most pieces the command makes of one edge.
const MOST_SEGMENTS: f64 = 256.;

/// ESD-01: the rows, in order, with their starting values.
fn rows() -> Vec<form::Row> {
    use form::{Row, Unit};
    vec![
        Row::number("percent", "Percent", Unit::Percent, 50.)
            .range(SUBDIVIDE_PERCENT[0], SUBDIVIDE_PERCENT[1])
            .tip("Where the new point goes along the edge. Used with 1 or 2 Segments; more are spaced evenly"),
        Row::number("segments", "Segments", Unit::Count, 2.)
            .range(1., MOST_SEGMENTS)
            .tip("How many pieces each edge becomes. 1 does the same as 2"),
    ]
}

/// The line the dialog's values run (ESD-03).
fn line(values: &form::Values) -> String {
    format!(
        "edge subdivide {} {}",
        values.number("segments"),
        values.number("percent")
    )
}

impl Operandi {
    pub(crate) fn open_edge_subdivide_options(&mut self) {
        if self.curve_dialog.is_some() || self.has_modal() {
            self.status = format!("Close the open dialog before {TITLE}");
            return;
        }
        let dialog = self.form_dialog(TITLE, rows());
        self.curve_dialog = Some(CurveDialog::EdgeSubdivide(dialog));
    }

    /// The open dialog, once per frame. A refusal keeps it open with the
    /// reason; Cancel changes nothing.
    pub(crate) fn edge_subdivide_frame(&mut self, ctx: &Context, mut form: form::Dialog) {
        match self.show_form(ctx, &mut form) {
            form::Outcome::Cancel => {
                self.history.dialog_source = None;
                self.status = format!("{TITLE} canceled; nothing changed");
            }
            form::Outcome::Ok if self.execute_dialog_line(&line(&form.values)).is_ok() => {
                self.remember_form(&form);
            }
            form::Outcome::Ok => {
                form.error = Some(self.status.clone());
                self.curve_dialog = Some(CurveDialog::EdgeSubdivide(form));
            }
            _ => self.curve_dialog = Some(CurveDialog::EdgeSubdivide(form)),
        }
    }
}
