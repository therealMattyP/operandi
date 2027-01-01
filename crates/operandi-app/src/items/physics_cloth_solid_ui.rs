//! The Solid section of the Cloth tab (`physics_cloth_ui.rs`): fill a
//! closed cloth mesh with tetrahedra so it is a solid soft body with
//! volume inside, and its material (core: `physics_cloth_solid.rs`).
//! Every edit is `ClothEdit::Solid`, the same as
//! `operandi.physics.cloth.set attr:solid|tetSize|density|stiffness|poisson`
//! (UIC-225). Labels and defaults are provisional (PHYS-Q15).
use crate::physics_force_ui::RowLights;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_cloth::{ClothEdit, ClothSettings};
use operandi_core::physics_cloth_solid::{MAX_POISSON, SolidEdit, SolidFill};

const SOLID_OFF: &str = "Switch Solid on first";
/// Why the skin's rows are greyed while the mesh is filled.
pub(crate) const SOLID_ON: &str = "A solid takes Density, Stiffness and Poisson's Ratio instead";

/// Solid, Tetrahedron Size, Cage, Density, Stiffness, Poisson's Ratio.
pub(crate) fn solid_rows(ui: &mut Ui, next: &mut ClothSettings, light: RowLights) {
    let new = SolidFill::default();
    let s = &mut next.solid;
    light(&["clothSolid"], s.on != new.on);
    crate::option_row::check(ui, "Solid", &mut s.on).on_hover_text(
        "Fill the closed mesh with tetrahedra: it has volume inside, like flesh, rubber or \
         foam, and keeps its shape without Keep Shape or Pressure",
    );
    ui.gated_ui((!s.on).then_some(SOLID_OFF), |ui| {
        light(&["clothTetSize"], s.tet_size != new.tet_size);
        crate::option_row::field_row(ui, "Tetrahedron Size", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut s.tet_size)
                    .speed(0.001)
                    .range(1.0e-4..=100.0)
                    .distance(),
            )
            .on_hover_text("About how far apart the points inside are; smaller is finer and slower");
        });
        light(&["clothCage"], s.cage != new.cage);
        crate::option_row::check(ui, "Cage", &mut s.cage).on_hover_text(
            "Simulate a coarse cage of tetrahedra round the mesh and carry the mesh inside it: \
             for detailed meshes",
        );
        light(&["clothDensity"], s.density != new.density);
        number(ui, "Density", &mut s.density, 10.0, (1.0, 1.0e5), " kg/m³", 0);
        light(&["clothStiffness"], s.stiffness != new.stiffness);
        number(ui, "Stiffness", &mut s.stiffness, 100.0, (1.0, 1.0e10), " Pa", 0)
            .on_hover_text("Young's modulus: about 10 000 for jelly, 100 000 for foam and flesh, a million and up for rubber");
        light(&["clothPoisson"], s.poisson != new.poisson);
        number(ui, "Poisson's Ratio", &mut s.poisson, 0.005, (0.0, MAX_POISSON), "", 3)
            .on_hover_text("How much it bulges when squeezed: 0 not at all, 0.49 keeps its volume");
    });
}

/// A number row with a unit and `decimals` decimals.
fn number(
    ui: &mut Ui,
    label: &str,
    value: &mut f64,
    speed: f64,
    range: (f64, f64),
    unit: &str,
    decimals: usize,
) -> egui::Response {
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(speed)
                .range(range.0..=range.1)
                .max_decimals(decimals)
                .suffix(unit),
        )
    })
    .inner
}

/// The solid setting the section changed this frame, as an edit.
pub(crate) fn solid_change(old: &SolidFill, new: &SolidFill) -> Option<ClothEdit> {
    let edits = [
        (old.on != new.on).then_some(SolidEdit::On(new.on)),
        (old.tet_size != new.tet_size).then_some(SolidEdit::TetSize(new.tet_size)),
        (old.density != new.density).then_some(SolidEdit::Density(new.density)),
        (old.stiffness != new.stiffness).then_some(SolidEdit::Stiffness(new.stiffness)),
        (old.poisson != new.poisson).then_some(SolidEdit::Poisson(new.poisson)),
        (old.cage != new.cage).then_some(SolidEdit::Cage(new.cage)),
    ];
    edits.into_iter().flatten().next().map(ClothEdit::Solid)
}
