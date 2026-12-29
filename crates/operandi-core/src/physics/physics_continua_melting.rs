//! A material body that melts when hot and sets again when it cools
//! (PHYS-Q63): wax, chocolate, butter, metal. Each point carries a
//! `temperature` simulation value (kelvin above the ambient air, like the
//! smoke's); the fire and smoke around it heat it, the air cools it, and
//! neighbouring points even out. Above the melting point a point loses its
//! shape memory and flows as a viscous melt; below it, it holds the shape
//! it has. A general setting on any MPM solid (sand, snow, soil, jelly),
//! not a scene trick: the start temperature is the `temperature` value.
use serde::{Deserialize, Serialize};

use crate::Result;

/// The melting settings. Their defaults match the physics crate's
/// (`operandi_physics::MpmMelting::default`, checked in the adapter).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ContinuumMelting {
    /// Kelvin above the ambient air: the middle of the softening range.
    pub melting_point: f64,
    /// Kelvin: the softening range's width; 0 melts at once.
    pub softening: f64,
    /// Pa·s: the melt's viscosity.
    pub viscosity: f64,
    /// Per second: how fast a point takes on the temperature around it.
    pub heat_exchange: f64,
    /// Per second: how fast neighbouring points even out.
    pub conduction: f64,
}

pub const DEFAULT_MELTING_POINT: f64 = 300.0;
pub const DEFAULT_SOFTENING: f64 = 40.0;
pub const DEFAULT_MELT_VISCOSITY: f64 = 1.0;
pub const DEFAULT_HEAT_EXCHANGE: f64 = 1.0;
pub const DEFAULT_CONDUCTION: f64 = 2.0;

/// Kelvin: well past any fire the smoke solver makes; a typo guard.
pub const MAX_MELTING_POINT: f64 = 1.0e4;
/// Pa·s: the melt's thickest (pitch is about 1e8; past this the step count
/// a frame needs runs away).
pub const MAX_MELT_VISCOSITY: f64 = 1.0e5;
/// Per second: faster than this, a point's temperature follows its
/// surroundings within one frame anyway.
pub const MAX_HEAT_RATE: f64 = 1.0e3;

impl Default for ContinuumMelting {
    fn default() -> ContinuumMelting {
        ContinuumMelting {
            melting_point: DEFAULT_MELTING_POINT,
            softening: DEFAULT_SOFTENING,
            viscosity: DEFAULT_MELT_VISCOSITY,
            heat_exchange: DEFAULT_HEAT_EXCHANGE,
            conduction: DEFAULT_CONDUCTION,
        }
    }
}

/// One melting setting (`operandi.physics.continuum.set attr:melt...`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MeltingEdit {
    MeltingPoint(f64),
    Softening(f64),
    Viscosity(f64),
    HeatExchange(f64),
    Conduction(f64),
}

impl MeltingEdit {
    /// The command attribute it answers to, or `None`.
    pub fn from_attr(attr: &str, v: f64) -> Option<MeltingEdit> {
        Some(match attr {
            "meltingPoint" => MeltingEdit::MeltingPoint(v),
            "softening" => MeltingEdit::Softening(v),
            "meltViscosity" => MeltingEdit::Viscosity(v),
            "heatExchange" => MeltingEdit::HeatExchange(v),
            "conduction" => MeltingEdit::Conduction(v),
            _ => return None,
        })
    }

    pub fn label(&self) -> &'static str {
        match self {
            MeltingEdit::MeltingPoint(_) => "Melting Point",
            MeltingEdit::Softening(_) => "Softening Range",
            MeltingEdit::Viscosity(_) => "Melt Viscosity",
            MeltingEdit::HeatExchange(_) => "Heat Exchange",
            MeltingEdit::Conduction(_) => "Heat Conduction",
        }
    }

    pub fn check(&self) -> Result<()> {
        let (v, hi) = match *self {
            MeltingEdit::MeltingPoint(v) | MeltingEdit::Softening(v) => (v, MAX_MELTING_POINT),
            MeltingEdit::Viscosity(v) => (v, MAX_MELT_VISCOSITY),
            MeltingEdit::HeatExchange(v) | MeltingEdit::Conduction(v) => (v, MAX_HEAT_RATE),
        };
        if v.is_finite() && (0.0..=hi).contains(&v) {
            Ok(())
        } else {
            Err(format!("{} must be between 0 and {hi}", self.label()))
        }
    }

    pub fn apply(&self, m: &mut ContinuumMelting) {
        match *self {
            MeltingEdit::MeltingPoint(v) => m.melting_point = v,
            MeltingEdit::Softening(v) => m.softening = v,
            MeltingEdit::Viscosity(v) => m.viscosity = v,
            MeltingEdit::HeatExchange(v) => m.heat_exchange = v,
            MeltingEdit::Conduction(v) => m.conduction = v,
        }
    }
}

/// Whether a scene has a material body that melts (scene-features).
pub(crate) fn has_melting(scene: &crate::Scene) -> bool {
    scene
        .continua()
        .any(|i| i.continuum().is_some_and(|c| c.melting.is_some()))
}
