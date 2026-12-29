//! The Material Body tab's Melting section (PHYS-Q63): Melts, and the
//! melting point, softening range, melt viscosity, heat exchange and
//! conduction. Greyed where the solver can't melt the body (liquids and
//! the Position Based method). Edits go through `ContinuumEdit::Melts` and
//! `ContinuumEdit::Melting`, as `operandi.physics.continuum.set` does.
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_continua::{ContinuumEdit, ContinuumMethod, ContinuumSettings};
use operandi_core::physics_continua_melting::{
    ContinuumMelting, MAX_HEAT_RATE, MAX_MELT_VISCOSITY, MAX_MELTING_POINT, MeltingEdit,
};

const NOT_SOLID: &str = "Only sand, snow, soil and jelly melt";
const PB_CANT_MELT: &str = "Melting needs the MLS method";
const MELTS_OFF: &str = "Switch Melts on first";

/// The Melting rows, edited into `next.melting`.
pub(crate) fn melting_rows(ui: &mut Ui, next: &mut ContinuumSettings) {
    let why = if !next.kind.is_mpm_solid() {
        Some(NOT_SOLID)
    } else {
        (next.method == ContinuumMethod::PositionBased).then_some(PB_CANT_MELT)
    };
    ui.gated_ui(why, |ui| {
        let mut melts = next.melting.is_some();
        crate::option_row::check(ui, "Melts", &mut melts).on_hover_text(
            "It softens and flows when fire or hot smoke heats it past its melting point, \
             and sets again in its new shape when it cools. Each point's start temperature \
             is its \"temperature\" value",
        );
        if melts != next.melting.is_some() {
            next.melting = melts.then(ContinuumMelting::default);
        }
        let mut shown = next.melting.unwrap_or_default();
        ui.gated_ui((!melts).then_some(MELTS_OFF), |ui| {
            value_rows(ui, &mut shown)
        });
        if melts {
            next.melting = Some(shown);
        }
    });
}

fn value_rows(ui: &mut Ui, m: &mut ContinuumMelting) {
    let rows: [(&str, &mut f64, f64, f64, &str, &str); 5] = [
        (
            "Melting Point",
            &mut m.melting_point,
            1.0,
            MAX_MELTING_POINT,
            " K",
            "Kelvin above the air, as the smoke's temperature: half molten here",
        ),
        (
            "Softening Range",
            &mut m.softening,
            1.0,
            MAX_MELTING_POINT,
            " K",
            "How many kelvin it takes to go from solid to fully molten; 0 melts at once",
        ),
        (
            "Melt Viscosity",
            &mut m.viscosity,
            0.01,
            MAX_MELT_VISCOSITY,
            " Pa·s",
            "How thick the melt is: wax about 0.01, honey 10",
        ),
        (
            "Heat Exchange",
            &mut m.heat_exchange,
            0.01,
            MAX_HEAT_RATE,
            " /s",
            "How fast it takes on the temperature of the fire, smoke or air around it",
        ),
        (
            "Heat Conduction",
            &mut m.conduction,
            0.01,
            MAX_HEAT_RATE,
            " /s",
            "How fast heat spreads from point to point inside it",
        ),
    ];
    for (label, value, speed, hi, unit, tip) in rows {
        crate::option_row::field_row(ui, label, |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(value)
                    .speed(speed)
                    .range(0.0..=hi)
                    .max_decimals(4)
                    .suffix(unit),
            )
            .on_hover_text(tip);
        });
    }
}

/// The one melting edit between `old` and `new`, if any.
pub(crate) fn melting_change(
    old: &ContinuumSettings,
    new: &ContinuumSettings,
) -> Option<ContinuumEdit> {
    match (old.melting, new.melting) {
        (None, None) => None,
        (Some(_), None) => Some(ContinuumEdit::Melts(false)),
        (None, Some(_)) => Some(ContinuumEdit::Melts(true)),
        (Some(a), Some(b)) => [
            (a.melting_point != b.melting_point)
                .then_some(MeltingEdit::MeltingPoint(b.melting_point)),
            (a.softening != b.softening).then_some(MeltingEdit::Softening(b.softening)),
            (a.viscosity != b.viscosity).then_some(MeltingEdit::Viscosity(b.viscosity)),
            (a.heat_exchange != b.heat_exchange)
                .then_some(MeltingEdit::HeatExchange(b.heat_exchange)),
            (a.conduction != b.conduction).then_some(MeltingEdit::Conduction(b.conduction)),
        ]
        .into_iter()
        .flatten()
        .next()
        .map(ContinuumEdit::Melting),
    }
}
