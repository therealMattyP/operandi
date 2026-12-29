//! Grow Quads and Fill Quads options in the app (`edge.growQuads`,
//! `edge.fillQuads`; specs GQ-01, GQ-02, FQ-01..05; core in
//! `operandi_core::edge_commands`). Bare, each opens its dialog (UIC-80..99);
//! with `auto:` / `grid:` it runs at once. OK runs the line with the
//! dialog's values, so the record replays them (UIC-224); values are
//! remembered (UIC-95). Shift+Q runs Grow Quads with Auto Offset on, without
//! asking.
use crate::*;
use create_tools::curve_hands_on::CurveDialog;
use operandi_core::{command_args, numeric};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuadsKind {
    Grow,
    Fill,
}

impl QuadsKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Grow => "Grow Quads",
            Self::Fill => "Fill Quads",
        }
    }

    /// The dialog's rows, in the measured order and with its starting values.
    fn rows(self) -> Vec<form::Row> {
        use form::{Row, Unit, When};
        match self {
            Self::Grow => vec![
                Row::check("auto", "Auto Offset", true)
                    .tip("Each new point goes as far as its own side edge is long"),
                Row::number("offset", "Offset", Unit::Distance, 0.)
                    .range(0., f64::INFINITY)
                    .when(When::Unchecked("auto"))
                    .tip("How far the new row goes along the side edges"),
                Row::number("angle", "Max. Smoothing Angle", Unit::Angle, 89.9)
                    .when(When::Never)
                    .tip("Not available yet"),
                Row::check("bgCons", "Background Constraint", false)
                    .when(When::Never)
                    .tip("Not available yet"),
            ],
            Self::Fill => vec![
                Row::check("grid", "Fill with Grid Pattern", false)
                    .tip("Fill the hole with an even grid, adding points inside where needed"),
            ],
        }
    }

    /// The line the dialog's values run.
    fn line(self, values: &form::Values) -> String {
        match self {
            Self::Grow if values.bool("auto") => "edge.growQuads auto:true".into(),
            Self::Grow => format!(
                "edge.growQuads auto:false offset:{}",
                values.number("offset")
            ),
            Self::Fill => format!("edge.fillQuads grid:{}", values.bool("grid")),
        }
    }

    /// The command `args` (after the verb) spell; `None` when the dialog has
    /// to ask.
    fn command(self, args: &[String]) -> std::result::Result<Option<EdgeCommand>, String> {
        match self {
            Self::Grow => {
                let bound = command_args::bind("edge.growQuads", args, &["auto", "offset"])?;
                let auto = bound[0]
                    .map(|v| command_args::boolean("auto", v))
                    .transpose()?;
                let offset = bound[1]
                    .map(|v| numeric::parse_quantity(v, numeric::Quantity::Distance))
                    .transpose()?;
                match (auto, offset) {
                    (None, None) => Ok(None),
                    (None, Some(_)) => {
                        Err("edge.growQuads: offset needs auto, like auto:false".into())
                    }
                    (Some(true), _) => Ok(Some(EdgeCommand::GrowQuads)),
                    (Some(false), offset) => {
                        Ok(Some(EdgeCommand::GrowQuadsBy(offset.unwrap_or(0.))))
                    }
                }
            }
            Self::Fill => {
                let bound = command_args::bind("edge.fillQuads", args, &["grid"])?;
                let grid = bound[0]
                    .map(|v| command_args::boolean("grid", v))
                    .transpose()?;
                Ok(grid.map(|grid| {
                    if grid {
                        EdgeCommand::FillQuadsGrid
                    } else {
                        EdgeCommand::FillQuads
                    }
                }))
            }
        }
    }
}

impl Operandi {
    /// `edge.growQuads [auto:] [offset:]` and `edge.fillQuads [grid:]`.
    pub(crate) fn quads_line(&mut self, kind: QuadsKind, args: &[String]) {
        match kind.command(args) {
            Err(why) => {
                self.last_failure = Some(why.clone());
                self.status = why;
            }
            Ok(Some(command)) => self.run_edge_command(command),
            Ok(None) => {
                if self.curve_dialog.is_some() || self.has_modal() {
                    self.status = format!("Close the open dialog before {}", kind.label());
                    return;
                }
                let dialog = self.form_dialog(kind.label(), kind.rows());
                self.curve_dialog = Some(CurveDialog::Quads(kind, dialog));
            }
        }
    }

    /// The dialog's OK: run its line; a refusal keeps it open with the
    /// reason.
    pub(crate) fn quads_ok(&mut self, kind: QuadsKind, mut dialog: form::Dialog) {
        if self.execute_dialog_line(&kind.line(&dialog.values)).is_ok() {
            self.remember_form(&dialog);
        } else {
            dialog.error = Some(self.status.clone());
            self.curve_dialog = Some(CurveDialog::Quads(kind, dialog));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{draw, key};

    const SIZE: Vec2 = vec2(1400., 900.);

    /// An open box in Edge mode with its rim selected.
    fn open_box() -> Operandi {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        let cube = operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
        let top = (0..6).find(|&f| cube.normal(f).y > 0.9).unwrap();
        let rim = cube.faces[top].vertices.clone();
        let mut mesh = operandi_core::Mesh {
            vertices: cube.vertices.clone(),
            ..Default::default()
        };
        mesh.faces = (0..6)
            .filter(|&f| f != top)
            .map(|f| cube.faces[f].clone())
            .collect();
        a.editor.scene.active_mut().unwrap().mesh = mesh.into();
        a.run(Command::Mode(Mode::Edge));
        let edge = |i: usize| {
            let (x, y) = (rim[i], rim[(i + 1) % 4]);
            (x.min(y), x.max(y))
        };
        a.editor.scene.selection.edges = (0..4).map(edge).collect::<Vec<_>>().into();
        a
    }

    fn form_of(a: &mut Operandi, kind: QuadsKind) -> &mut form::Dialog {
        match a.curve_dialog.as_mut() {
            Some(CurveDialog::Quads(k, form)) if *k == kind => form,
            _ => panic!("no {} dialog: {}", kind.label(), a.status),
        }
    }

    fn faces(a: &Operandi) -> usize {
        a.editor.scene.active().unwrap().mesh.faces.len()
    }

    fn top(a: &Operandi) -> f64 {
        let mesh = &a.editor.scene.active().unwrap().mesh;
        mesh.vertices.iter().map(|v| v.y).fold(f64::MIN, f64::max)
    }

    /// GQ-02: the starting values, the greyed Offset, Cancel, and OK's
    /// record.
    #[test]
    fn grow_quads_asks_first_and_records_the_values() {
        let mut a = open_box();
        let ctx = Context::default();
        let before = a.editor.scene.clone();
        a.execute_from(operandi_core::Source::Button, "edge.growQuads");
        let form = form_of(&mut a, QuadsKind::Grow);
        assert!(form.values.bool("auto"));
        assert_eq!(form.values.number("offset"), 0.);
        assert!(!form.rows[1].when.holds(&form.values), "Offset is greyed");
        form.values.set("auto", form::Value::Bool(false));
        assert!(form.rows[1].when.holds(&form.values));
        draw(&mut a, &ctx, SIZE, vec![]);
        draw(&mut a, &ctx, SIZE, vec![key(Key::Escape)]);
        assert!(a.curve_dialog.is_none());
        assert_eq!(a.editor.scene, before, "Cancel changes nothing");
        a.execute("edge.growQuads");
        let form = form_of(&mut a, QuadsKind::Grow);
        assert!(form.values.bool("auto"), "Cancel isn't remembered");
        form.values.set("auto", form::Value::Bool(false));
        form.values.set("offset", form::Value::Number(0.25));
        draw(&mut a, &ctx, SIZE, vec![]);
        draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
        assert!(a.curve_dialog.is_none(), "{}", a.status);
        assert_eq!(faces(&a), 9);
        assert!((top(&a) - 0.75).abs() < 1e-9);
        assert!(a.editor.scene.selection.edges.is_empty());
        let step = a.editor.history.undo.last().unwrap();
        assert_eq!(
            step.records.0[0].line,
            "edge.growQuads auto:false offset:0.25"
        );
        // OK is remembered.
        a.execute("edge.growQuads");
        assert!(!form_of(&mut a, QuadsKind::Grow).values.bool("auto"));
    }

    /// Shift+Q's action never asks: Auto Offset on.
    #[test]
    fn the_shortcut_grows_at_once_with_auto_offset() {
        let mut a = open_box();
        a.execute("Grow Quads");
        assert!(a.curve_dialog.is_none());
        assert_eq!(faces(&a), 9, "{}", a.status);
        assert!((top(&a) - 1.5).abs() < 1e-9);
    }

    /// FQ-05: Grid Pattern starts off; the border stays selected.
    #[test]
    fn fill_quads_asks_for_the_grid_pattern() {
        for line in ["Fill Quads", "edge.fillQuads"] {
            let mut a = open_box();
            let ctx = Context::default();
            a.execute(line);
            let form = form_of(&mut a, QuadsKind::Fill);
            assert!(!form.values.bool("grid"));
            form.values.set("grid", form::Value::Bool(true));
            draw(&mut a, &ctx, SIZE, vec![]);
            draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
            assert!(a.curve_dialog.is_none(), "{}", a.status);
            assert_eq!(faces(&a), 6);
            assert_eq!(a.editor.scene.selection.edges.len(), 4);
            let step = a.editor.history.undo.last().unwrap();
            assert_eq!(step.records.0[0].line, "edge.fillQuads grid:true");
        }
    }

    #[test]
    fn typed_arguments_run_at_once_and_bad_ones_are_refused() {
        for (line, height) in [
            ("edge.growQuads true", 1.5),
            ("edge.growQuads false 0.1", 0.6),
            ("edge.growQuads offset:0.2 auto:false", 0.7),
        ] {
            let mut a = open_box();
            a.execute(line);
            assert!((top(&a) - height).abs() < 1e-9, "{line}: {}", a.status);
        }
        for line in [
            "edge.growQuads offset:0.2",
            "edge.growQuads auto:maybe",
            "edge.growQuads true 0 89 false",
            "edge.fillQuads grid:1 extra",
        ] {
            let mut a = open_box();
            a.execute(line);
            assert_eq!(faces(&a), 5, "{line}");
            assert!(a.curve_dialog.is_none(), "{line}");
            assert!(
                a.editor
                    .history
                    .undo
                    .last()
                    .is_none_or(|step| !step.label.contains("Quads"))
            );
        }
    }
}
