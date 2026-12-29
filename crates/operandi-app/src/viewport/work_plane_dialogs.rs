//! Rotate, Offset and Edit Work Plane: three small dialogs (WP-35..39).
//! Nothing in them is live: OK runs one command, so one undo step. The
//! bare command line opens the dialog (UIC-162).
use crate::form::{self, Row, Unit};
use crate::*;
use operandi_core::workplane_edit::edit_values;

/// The Axis row's buttons, the plane's own axes.
const AXES: [&str; 3] = ["X", "Y", "Z"];
/// WP-36: Rotate and Offset start on Y.
const START_AXIS: usize = 1;
/// Edit's rows: centre, then rotation.
const EDIT_KEYS: [&str; 6] = ["cx", "cy", "cz", "rx", "ry", "rz"];

/// Which dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorkPlaneChange {
    Rotate,
    Offset,
    Edit,
}

impl WorkPlaneChange {
    pub(crate) const ALL: [Self; 3] = [Self::Rotate, Self::Offset, Self::Edit];

    /// The dialog's title and, with "…", its button (UIC-03/81).
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Rotate => "Rotate Work Plane",
            Self::Offset => "Offset Work Plane",
            Self::Edit => "Edit Work Plane",
        }
    }
    /// Its command; bare, it opens the dialog.
    pub(crate) fn command(self) -> &'static str {
        match self {
            Self::Rotate => "operandi.workPlane.rotate",
            Self::Offset => "operandi.workPlane.offset",
            Self::Edit => "operandi.workPlane.edit",
        }
    }
    fn tip(self) -> &'static str {
        match self {
            Self::Rotate => "Turn the work plane about one of its own axes",
            Self::Offset => "Move the work plane along one of its own axes",
            Self::Edit => "Type the work plane's center and rotation",
        }
    }
    /// The first number, ready to type over (WP-36b).
    fn first_number(self) -> &'static str {
        match self {
            Self::Rotate => "angle",
            Self::Offset => "offset",
            Self::Edit => EDIT_KEYS[0],
        }
    }
    /// The rows at their starting values, the same every time (WP-36a, an
    /// exception to UIC-95). Edit starts on `plane`'s numbers.
    fn rows(self, plane: &operandi_core::Workplane) -> Vec<Row> {
        let axis = |tip: &str| Row::segments("axis", "Axis", &AXES, START_AXIS).tip(tip);
        let rows = match self {
            Self::Rotate => vec![
                axis("The work plane's own axis to turn about"),
                Row::number("angle", "Angle", Unit::Angle, 0.).tip("How far to turn the plane"),
            ],
            Self::Offset => vec![
                axis("The work plane's own axis to move along"),
                Row::number("offset", "Offset", Unit::Distance, 0.)
                    .tip("How far to move the plane"),
            ],
            Self::Edit => {
                let (center, degrees) = edit_values(plane);
                let field = |i: usize| {
                    let axis = AXES[i % 3];
                    if i < 3 {
                        let label = format!("Center {axis}");
                        Row::number(EDIT_KEYS[i], &label, Unit::Distance, center[i])
                            .tip("The work plane's center, in world coordinates")
                    } else {
                        let label = format!("Rotation {axis}");
                        Row::number(EDIT_KEYS[i], &label, Unit::Angle, degrees[i - 3]).tip(
                            "The work plane's turn from the world axes (Y applies first, then X, then Z)",
                        )
                    }
                };
                (0..EDIT_KEYS.len()).map(field).collect()
            }
        };
        rows.into_iter().map(Row::fresh).collect()
    }
    /// The command line OK runs.
    fn line(self, values: &form::Values) -> String {
        let command = self.command();
        match self {
            Self::Rotate | Self::Offset => {
                let axis = AXES[values.choice("axis").min(2)].to_lowercase();
                format!("{command} {axis} {}", values.number(self.first_number()))
            }
            Self::Edit => {
                let numbers = EDIT_KEYS.map(|k| values.number(k).to_string());
                format!("{command} {}", numbers.join(" "))
            }
        }
    }
}

/// Edit's values on OK: a field that still reads as it did keeps the exact
/// number it opened with, not the rounded one it shows.
fn unrounded(start: &form::Values, now: &form::Values) -> form::Values {
    let mut values = now.clone();
    for (i, key) in EDIT_KEYS.into_iter().enumerate() {
        let unit = if i < 3 { Unit::Distance } else { Unit::Angle };
        if unit.format(now.number(key)) == unit.format(start.number(key)) {
            values.set(key, form::Value::Number(start.number(key)));
        }
    }
    values
}

/// The open dialog and the values it opened with.
pub(crate) struct WorkPlaneDialog {
    change: WorkPlaneChange,
    start: form::Values,
    pub(crate) form: form::Dialog,
}

impl Operandi {
    /// The three buttons of Work Plane Settings, in the reference's order
    /// (GS-20).
    pub(crate) fn work_plane_change_rows(&mut self, ui: &mut Ui) {
        for change in WorkPlaneChange::ALL {
            if form::rows::button(ui, &format!("{}…", change.title()))
                .on_hover_text(change.tip())
                .clicked()
            {
                self.execute(change.command());
            }
        }
    }

    pub(crate) fn open_rotate_work_plane(&mut self) {
        self.open_work_plane_dialog(WorkPlaneChange::Rotate);
    }
    pub(crate) fn open_offset_work_plane(&mut self) {
        self.open_work_plane_dialog(WorkPlaneChange::Offset);
    }
    pub(crate) fn open_edit_work_plane(&mut self) {
        self.open_work_plane_dialog(WorkPlaneChange::Edit);
    }

    fn open_work_plane_dialog(&mut self, change: WorkPlaneChange) {
        if self.has_modal() {
            self.workplane_error(&format!("Close the open dialog before {}", change.title()));
            return;
        }
        let rows = change.rows(&self.editor.scene.workplane);
        let form = self
            .form_dialog(change.title(), rows)
            .focus_name(change.first_number());
        self.work_plane_dialog = Some(Box::new(WorkPlaneDialog {
            change,
            start: form.values.clone(),
            form,
        }));
    }

    pub(crate) fn work_plane_dialogs(&mut self, ctx: &Context) {
        self.assign_bookmark_dialog(ctx);
        let Some(mut dialog) = self.work_plane_dialog.take() else {
            return;
        };
        let title = dialog.change.title();
        match self.show_form(ctx, &mut dialog.form) {
            form::Outcome::Cancel => self.status = format!("{title} canceled"),
            form::Outcome::Ok if dialog.change == WorkPlaneChange::Edit => {
                let values = unrounded(&dialog.start, &dialog.form.values);
                // WP-39: left alone it changes nothing, so an automatic
                // plane stays automatic.
                if values == dialog.start {
                    self.status = format!("{title}: nothing changed");
                } else {
                    self.execute(&dialog.change.line(&values));
                }
            }
            form::Outcome::Ok => self.execute(&dialog.change.line(&dialog.form.values)),
            _ => self.work_plane_dialog = Some(dialog),
        }
    }
}
