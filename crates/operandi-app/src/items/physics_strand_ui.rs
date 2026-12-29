//! The Strands rows of the Cloth tab: a cloth's lines as hair, fur or
//! cables (`operandi_core::physics_strands`). Every edit is a
//! `ClothEdit::Strand`, the same path as the `clothStrand*` channels
//! (UIC-225). Labels and defaults are provisional (PHYS-Q15).
use crate::egui::Ui;
use crate::physics_force_ui::RowLights;
use crate::unavailable::Gate;
use operandi_core::physics_strands::{StrandEdit, StrandSettings};

const STRANDS_OFF: &str = "Switch Strands on first";
const VOLUME_OFF: &str = "Switch Volume on first";
/// The most sides the Tube Sides row offers.
const MOST_TUBE_SIDES: f64 = 32.0;

/// A share row, 0 to 1.
fn share(ui: &mut Ui, label: &str, value: &mut f64, hover: &str) {
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(0.01)
                .range(0.0..=1.0)
                .max_decimals(3),
        )
        .on_hover_text(hover);
    });
}

/// Strands, Twist Softness, Roots Follow, Style Hold, Style Tip, Volume,
/// Volume Cell, Volume Friction, Volume Repulsion, Tube Sides.
pub(crate) fn strand_rows(ui: &mut Ui, next: &mut StrandSettings, light: RowLights) {
    let new = StrandSettings::default();
    light(&["clothStrands"], next.enabled != new.enabled);
    crate::option_row::check(ui, "Strands", &mut next.enabled)
        .on_hover_text("The mesh's lines act as hair, fur or cables");
    ui.gated_ui((!next.enabled).then_some(STRANDS_OFF), |ui| {
        light(&["clothStrandTwist"], next.twist_scale != new.twist_scale);
        crate::option_row::field_row(ui, "Twist Softness", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.twist_scale)
                    .speed(0.01)
                    .range(0.0..=1.0e3)
                    .max_decimals(3),
            )
            .on_hover_text("How easily strands twist, as a share of Bend (1: as they bend)");
        });
        light(
            &["clothStrandRootsFollow"],
            next.roots_follow != new.roots_follow,
        );
        crate::option_row::check(ui, "Roots Follow", &mut next.roots_follow)
            .on_hover_text("Roots attached to a body turn with it");
        light(&["clothStyleHold"], next.style_hold != new.style_hold);
        share(
            ui,
            "Style Hold",
            &mut next.style_hold,
            "How firmly strands keep their rest shape around their root, per frame",
        );
        light(&["clothStyleTip"], next.style_tip != new.style_tip);
        share(
            ui,
            "Style Tip",
            &mut next.style_tip,
            "The style hold at the tips, as a share of the root's",
        );
        light(&["clothStrandVolume"], next.volume != new.volume);
        crate::option_row::check(ui, "Volume", &mut next.volume)
            .on_hover_text("Strands meet each other through a grid: friction and volume");
        ui.gated_ui((!next.volume).then_some(VOLUME_OFF), |ui| {
            volume_rows(ui, next, light);
        });
        light(&["clothTubeSides"], next.tube_sides != new.tube_sides);
        let mut sides = f64::from(next.tube_sides);
        crate::option_row::field_row(ui, "Tube Sides", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut sides)
                    .speed(0.1)
                    .range(0.0..=MOST_TUBE_SIDES)
                    .max_decimals(0),
            )
            .on_hover_text(
                "Show and render the strands as tubes of this many sides, as thick as \
                 their widths map (0: lines)",
            );
        });
        next.tube_sides = sides.round() as u32;
    });
}

/// Volume Cell, Volume Friction, Volume Repulsion.
fn volume_rows(ui: &mut Ui, next: &mut StrandSettings, light: RowLights) {
    let new = StrandSettings::default();
    light(&["clothVolumeCell"], next.volume_cell != new.volume_cell);
    crate::option_row::field_row(ui, "Volume Cell", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.volume_cell)
                .speed(0.001)
                .range(1.0e-4..=10.0)
                .distance(),
        )
        .on_hover_text("The grid's cell size: about the width of a lock of hair");
    });
    light(
        &["clothVolumeFriction"],
        next.volume_friction != new.volume_friction,
    );
    share(
        ui,
        "Volume Friction",
        &mut next.volume_friction,
        "Strands that rub on each other move together",
    );
    light(
        &["clothVolumeRepulsion"],
        next.volume_repulsion != new.volume_repulsion,
    );
    share(
        ui,
        "Volume Repulsion",
        &mut next.volume_repulsion,
        "Packed strands push apart, so hair keeps its volume",
    );
}

/// The one strand setting the rows changed this frame, as an edit.
pub(crate) fn strand_change(old: &StrandSettings, new: &StrandSettings) -> Option<StrandEdit> {
    let edits = [
        (old.enabled != new.enabled).then_some(StrandEdit::Enabled(new.enabled)),
        (old.twist_scale != new.twist_scale).then_some(StrandEdit::TwistScale(new.twist_scale)),
        (old.roots_follow != new.roots_follow).then_some(StrandEdit::RootsFollow(new.roots_follow)),
        (old.style_hold != new.style_hold).then_some(StrandEdit::StyleHold(new.style_hold)),
        (old.style_tip != new.style_tip).then_some(StrandEdit::StyleTip(new.style_tip)),
        (old.volume != new.volume).then_some(StrandEdit::Volume(new.volume)),
        (old.volume_cell != new.volume_cell).then_some(StrandEdit::VolumeCell(new.volume_cell)),
        (old.volume_friction != new.volume_friction)
            .then_some(StrandEdit::VolumeFriction(new.volume_friction)),
        (old.volume_repulsion != new.volume_repulsion)
            .then_some(StrandEdit::VolumeRepulsion(new.volume_repulsion)),
        (old.tube_sides != new.tube_sides).then_some(StrandEdit::TubeSides(new.tube_sides)),
    ];
    edits.into_iter().flatten().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_changed_strand_setting_is_one_edit() {
        let old = StrandSettings::default();
        assert_eq!(strand_change(&old, &old), None);
        let mut new = old.clone();
        new.style_hold = 0.25;
        assert_eq!(strand_change(&old, &new), Some(StrandEdit::StyleHold(0.25)));
    }
}
