//! Material values of sand, snow, soil and liquids (physics stages 8 and
//! 10): each type's own values, used where a body doesn't give its own,
//! and the material presets that fill a body's settings with a starting
//! point (Material Preset on the Material Body tab,
//! `operandi.physics.continuum.set attr:preset`). A preset only writes
//! numbers; every one of them stays editable afterwards.
//!
//! The types' own values match `operandi-physics`' `MpmMaterial` defaults
//! (`physics_continua_adapter.rs` tests that they agree). The snow presets
//! start from Stomakhin et al. 2013's reference snow and the variations
//! that paper shows (lower Young's modulus, lower critical compression and
//! stretch, lower hardening). Every other value is Operandi's own, chosen
//! so the materials look different from one another on everyday scales,
//! not measured; *provisional* (PHYS-Q20).
use crate::physics_continua::{ContinuumKind, ContinuumSettings};

/// The numbers a material law reads, SI units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialValues {
    /// Pa (sand, snow, soil).
    pub youngs_modulus: f64,
    /// 0 to under 0.5 (sand, snow, soil).
    pub poisson_ratio: f64,
    /// kg/m³ (the MPM types).
    pub density: f64,
    /// Degrees (sand, soil).
    pub friction_angle: f64,
    /// Pa (soil).
    pub cohesion: f64,
    /// Share of 1 (snow).
    pub critical_compression: f64,
    /// Share of 1 (snow).
    pub critical_stretch: f64,
    /// Snow.
    pub hardening: f64,
    /// Pa (slurry).
    pub bulk_modulus: f64,
    /// Pa·s (slurry).
    pub viscosity: f64,
}

/// Stomakhin et al.'s reference snow: critical compression, critical
/// stretch, hardening.
const REFERENCE_SNOW: (f64, f64, f64) = (2.5e-2, 7.5e-3, 10.0);
/// The MPM liquid's bulk modulus before it could be set, Pa.
const SLURRY_BULK_MODULUS: f64 = 2.0e5;

impl ContinuumKind {
    /// The values a body of this type uses where it gives none.
    pub fn own_values(self) -> MaterialValues {
        own(self)
    }
}

/// One material preset: a type and the values it fills in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContinuumPreset {
    /// The word scripts use.
    pub word: &'static str,
    /// What the form shows.
    pub label: &'static str,
    pub kind: ContinuumKind,
    pub values: MaterialValues,
}

/// `kind`'s own values (const, so presets can start from them).
const fn own(kind: ContinuumKind) -> MaterialValues {
    let (youngs_modulus, poisson_ratio, density, friction_angle) = match kind {
        ContinuumKind::Sand => (3.5e5, 0.3, 1600.0, 30.0),
        ContinuumKind::Snow => (1.4e5, 0.2, 400.0, 30.0),
        ContinuumKind::Soil => (5.0e5, 0.3, 1800.0, 35.0),
        ContinuumKind::Slurry | ContinuumKind::Liquid => (0.0, 0.0, 1000.0, 30.0),
        ContinuumKind::Jelly => (5.0e4, 0.4, 1050.0, 30.0),
    };
    MaterialValues {
        youngs_modulus,
        poisson_ratio,
        density,
        friction_angle,
        cohesion: 2000.0,
        critical_compression: REFERENCE_SNOW.0,
        critical_stretch: REFERENCE_SNOW.1,
        hardening: REFERENCE_SNOW.2,
        bulk_modulus: SLURRY_BULK_MODULUS,
        viscosity: 1.0,
    }
}

const fn preset(
    word: &'static str,
    label: &'static str,
    kind: ContinuumKind,
    values: MaterialValues,
) -> ContinuumPreset {
    ContinuumPreset {
        word,
        label,
        kind,
        values,
    }
}

/// Every preset, in menu order: grouped by type, the type's own values
/// first.
pub const CONTINUUM_PRESETS: &[ContinuumPreset] = &[
    preset(
        "drySand",
        "Dry Sand",
        ContinuumKind::Sand,
        own(ContinuumKind::Sand),
    ),
    preset(
        "gravel",
        "Gravel",
        ContinuumKind::Sand,
        MaterialValues {
            youngs_modulus: 1.0e6,
            density: 1800.0,
            friction_angle: 40.0,
            ..own(ContinuumKind::Sand)
        },
    ),
    preset(
        "fineSand",
        "Fine Sand",
        ContinuumKind::Sand,
        MaterialValues {
            density: 1500.0,
            friction_angle: 25.0,
            ..own(ContinuumKind::Sand)
        },
    ),
    preset(
        "packedSnow",
        "Packed Snow",
        ContinuumKind::Snow,
        own(ContinuumKind::Snow),
    ),
    preset(
        "powderSnow",
        "Powder Snow",
        ContinuumKind::Snow,
        MaterialValues {
            youngs_modulus: 4.8e4,
            density: 250.0,
            ..own(ContinuumKind::Snow)
        },
    ),
    preset(
        "wetSnow",
        "Wet Snow",
        ContinuumKind::Snow,
        MaterialValues {
            density: 500.0,
            hardening: 5.0,
            ..own(ContinuumKind::Snow)
        },
    ),
    preset(
        "crustySnow",
        "Crusty Snow",
        ContinuumKind::Snow,
        MaterialValues {
            critical_compression: 1.9e-2,
            critical_stretch: 5.0e-3,
            ..own(ContinuumKind::Snow)
        },
    ),
    preset(
        "dampSoil",
        "Damp Soil",
        ContinuumKind::Soil,
        own(ContinuumKind::Soil),
    ),
    preset(
        "wetSand",
        "Wet Sand",
        ContinuumKind::Soil,
        MaterialValues {
            density: 1900.0,
            friction_angle: 35.0,
            cohesion: 1000.0,
            ..own(ContinuumKind::Soil)
        },
    ),
    preset(
        "clay",
        "Clay",
        ContinuumKind::Soil,
        MaterialValues {
            youngs_modulus: 1.0e6,
            poisson_ratio: 0.35,
            density: 1900.0,
            friction_angle: 25.0,
            cohesion: 10000.0,
            ..own(ContinuumKind::Soil)
        },
    ),
    preset(
        "slurry",
        "Slurry",
        ContinuumKind::Slurry,
        own(ContinuumKind::Slurry),
    ),
    preset(
        "mud",
        "Mud",
        ContinuumKind::Slurry,
        MaterialValues {
            density: 1600.0,
            viscosity: 30.0,
            ..own(ContinuumKind::Slurry)
        },
    ),
    preset(
        "honey",
        "Honey",
        ContinuumKind::Slurry,
        MaterialValues {
            density: 1420.0,
            viscosity: 10.0,
            ..own(ContinuumKind::Slurry)
        },
    ),
    preset(
        "water",
        "Water",
        ContinuumKind::Liquid,
        own(ContinuumKind::Liquid),
    ),
    preset(
        "jelly",
        "Jelly",
        ContinuumKind::Jelly,
        own(ContinuumKind::Jelly),
    ),
    preset(
        "rubber",
        "Rubber",
        ContinuumKind::Jelly,
        MaterialValues {
            youngs_modulus: 1.0e6,
            poisson_ratio: 0.45,
            density: 1100.0,
            ..own(ContinuumKind::Jelly)
        },
    ),
    preset(
        "foam",
        "Foam",
        ContinuumKind::Jelly,
        MaterialValues {
            youngs_modulus: 2.0e4,
            poisson_ratio: 0.2,
            density: 100.0,
            ..own(ContinuumKind::Jelly)
        },
    ),
];

/// The preset named `word` (its word or label, any case).
pub fn continuum_preset(word: &str) -> Option<&'static ContinuumPreset> {
    let word = word.trim();
    CONTINUUM_PRESETS
        .iter()
        .find(|p| p.word.eq_ignore_ascii_case(word) || p.label.eq_ignore_ascii_case(word))
}

impl ContinuumPreset {
    /// Writes the type and every value the type uses into `c`; settings
    /// that aren't material values (resolution, domain, velocity,
    /// collisions, the liquid's own) stay as they are.
    pub fn apply(&self, c: &mut ContinuumSettings) {
        let v = &self.values;
        let solid = self.kind.is_mpm_solid();
        let given = |used: bool, x: f64| used.then_some(x);
        c.kind = self.kind;
        c.friction_angle = v.friction_angle;
        c.cohesion = v.cohesion;
        c.viscosity = v.viscosity;
        // 0 stays "the type's own" for the old two, as before.
        c.stiffness = if solid { v.youngs_modulus } else { 0.0 };
        c.density = if self.kind.is_flip() { 0.0 } else { v.density };
        c.poisson_ratio = given(solid, v.poisson_ratio);
        let snow = self.kind == ContinuumKind::Snow;
        c.critical_compression = given(snow, v.critical_compression);
        c.critical_stretch = given(snow, v.critical_stretch);
        c.hardening = given(snow, v.hardening);
        c.bulk_modulus = given(self.kind == ContinuumKind::Slurry, v.bulk_modulus);
    }
}
