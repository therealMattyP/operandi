//! The Symmetry options (SYM-ST-01) and commands, a pinnable popover under
//! the mode bar's Symmetry button (Jason, 2026-12-25; `option_popovers.rs`
//! opens, pins and closes it).
use crate::form::{Unit, rows};
use crate::unavailable::{Gate, unless};
use crate::*;
use operandi_core::{SymmetrizeSide, Symmetry};

/// The farthest Offset the setting takes (`Symmetry::validate`), in metres.
const MAX_OFFSET: f64 = 1e8;
/// The largest axis vector component the fields take; only the direction
/// counts.
const MAX_VECTOR: f64 = 1e6;
/// An axis vector shorter than this has no direction, so it isn't used.
const MIN_VECTOR_LENGTH: f64 = 1e-9;
/// `Symmetry::axis` for the Arbitrary axis.
const ARBITRARY: Option<usize> = Some(3);

impl Operandi {
    pub(crate) fn symmetry_popover_rows(&mut self, ui: &mut Ui) {
        self.symmetry_setting_rows(ui);
        self.show_asymmetries_row(ui);
        let toggle = rows::button(ui, "Toggle Symmetry").on_hover_text(format!(
            "Toggle Symmetry{}\nTurn Symmetry off, or back on with the last axis",
            self.shortcut("Toggle Symmetry"),
        ));
        if toggle.clicked() {
            self.run(Command::ToggleSymmetry);
        }
        rows::section(ui, "Commands", false, |ui| self.symmetry_command_rows(ui));
    }

    /// The setting itself: every edit applies live (UIC-182), and a row
    /// that doesn't count now greys in place (UIC-117).
    fn symmetry_setting_rows(&mut self, ui: &mut Ui) {
        let current = self.editor.symmetry;
        let mut next = current;
        let axes = [None, Some(0), Some(1), Some(2), ARBITRARY]
            .map(|axis| (axis, Symmetry { axis, ..current }.label()));
        rows::choice_d(
            ui,
            "Axis",
            &mut next.axis,
            &None,
            &axes,
            "The axis the two sides mirror along, or Off",
        );
        rows::number_d(
            ui,
            "Offset",
            &mut next.offset,
            0.,
            Unit::Distance,
            -MAX_OFFSET..=MAX_OFFSET,
            "Moves the mirror plane along its axis: the mesh's own, or the work plane's \
             with Work Plane on",
        );
        let why = unless(current.axis == ARBITRARY, "Set Axis to Arbitrary first");
        ui.gated_ui(why, |ui| {
            // UIC-114: one row per component, the first with the full name.
            for (k, label) in ["Axis Vector X", "Y", "Z"].into_iter().enumerate() {
                rows::number_keyed_d(
                    ui,
                    &format!("Axis Vector {k}"),
                    label,
                    &mut next.vector[k],
                    Symmetry::OFF.vector[k],
                    Unit::Scalar,
                    -MAX_VECTOR..=MAX_VECTOR,
                    "The direction the two sides mirror along",
                );
            }
        });
        if next.vector.length() <= MIN_VECTOR_LENGTH {
            next.vector = current.vector;
        }
        rows::check(ui, "Work Plane", &mut next.work_plane).on_hover_text(
            "Edits mirror across the work plane's axes instead of the mesh's own. \
                 New shapes always use the work plane",
        );
        rows::check(ui, "Topology", &mut next.topology).on_hover_text(
            "Find mirror partners through the mesh's connectivity, so slightly moved points \
             still match",
        );
        if next != current {
            self.run(Command::Symmetry(next));
        }
    }

    /// N22: the unpaired-point markers on or off (a display preference,
    /// also on Preferences > Display).
    fn show_asymmetries_row(&mut self, ui: &mut Ui) {
        let shown = &mut self.viewport_preferences.show_asymmetries;
        if rows::check(ui, "Show Asymmetries", shown)
            .on_hover_text("Mark points with no mirror partner with small yellow squares")
            .changed()
            && let Err(error) = self
                .viewport_preferences
                .save(&self.environment.paths().viewport_display())
        {
            self.status = format!("Preference changed; could not save it: {error}");
        }
    }

    fn symmetry_command_rows(&mut self, ui: &mut Ui) {
        let polygons = |side| Command::SymmetrizePolygons { side, merge: true };
        // The last entry of each row: whether it needs a component mode.
        for (name, command, needs_components) in [
            ("Select Symmetrical", Command::SelectSymmetrical, true),
            (
                "Symmetrize Positive",
                Command::Symmetrize(SymmetrizeSide::Positive),
                false,
            ),
            (
                "Symmetrize Negative",
                Command::Symmetrize(SymmetrizeSide::Negative),
                false,
            ),
            // Section 9: rebuild one half as the mirror of the other.
            (
                "Symmetrize Polygons Positive",
                polygons(SymmetrizeSide::Positive),
                false,
            ),
            (
                "Symmetrize Polygons Negative",
                polygons(SymmetrizeSide::Negative),
                false,
            ),
            // Section 9: drag a Threshold to snap near pairs together.
            ("Symmetry Tool", Command::Activate(Tool::SymmetryTool), true),
        ] {
            let why = self.symmetry_row_why(needs_components);
            let response = ui.gated_ui(why, |ui| rows::button(ui, name)).inner;
            // UIC-04: the tooltip carries the shortcut.
            let tip = format!("{name}{}", self.shortcut(name));
            if response.on_hover_text(tip).clicked() {
                self.run(command);
            }
        }
    }
}
