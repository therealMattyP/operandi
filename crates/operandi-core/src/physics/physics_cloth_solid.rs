//! Solid soft bodies (core side): a closed cloth mesh filled with
//! tetrahedra, so it has volume inside (flesh, rubber, foam) instead of
//! only a skin. The Solid block of a cloth (`ClothSettings::solid`); the
//! solver fills the mesh and simulates it (`operandi_physics::SolidDesc`).
//!
//! The mesh's own points stay the solid's surface corners, so the mesh
//! moves with the simulation like any cloth; the interior points the
//! solver adds are not shown. With the fill on, the cloth's Stretch, Bend
//! and Mass rows don't apply: the solid's Stiffness, Poisson's Ratio and
//! Density take their place.
//!
//! Scene data only, like `physics_cloth.rs`. Names, defaults and ranges
//! are Operandi's own and *provisional* (PHYS-Q15).
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::physics_cloth::{ClothMethod, ClothSettings};
use crate::scene::{Item, Scene};

/// From this many mesh points Make Solid Body starts with Cage on: a fill
/// with every point a corner gets slow past it (a few thousand points of
/// a 40 cm ball took seconds a frame).
pub const CAGE_FROM_POINTS: usize = 1000;

impl ClothSettings {
    /// A solid body's start for a mesh of `points` points: filled with
    /// tetrahedra and solved with VBD, which keeps stiff solids stiff at
    /// few substeps; caged when the mesh is detailed (Make Solid Body).
    pub fn solid_body(points: usize) -> Self {
        Self {
            method: ClothMethod::Vbd,
            solid: SolidFill {
                on: true,
                cage: points >= CAGE_FROM_POINTS,
                ..SolidFill::default()
            },
            ..Self::default()
        }
    }
}

/// A cloth's solid fill. Left out of the file while it is the default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SolidFill {
    /// Filled with tetrahedra; off, the cloth is a skin.
    pub on: bool,
    /// About how far apart the interior points are, metres.
    pub tet_size: f64,
    /// kg per cubic metre.
    pub density: f64,
    /// Young's modulus, pascals.
    pub stiffness: f64,
    /// How much it bulges when squeezed, 0 to 0.49.
    pub poisson: f64,
    /// Simulate a coarse cage of tetrahedra round the mesh, Tetrahedron
    /// Size apart, and carry the mesh inside it: a detailed mesh costs no
    /// more than its cage. Off: the mesh's own points are corners.
    pub cage: bool,
}

/// 5 cm: a fist-sized body gets a few points across.
pub const TET_SIZE: f64 = 0.05;
/// Water's.
pub const DENSITY: f64 = 1000.0;
/// Soft rubber.
pub const STIFFNESS: f64 = 1.0e5;
pub const POISSON: f64 = 0.4;
/// The highest Poisson's ratio (at 0.5 it couldn't change volume at all).
pub const MAX_POISSON: f64 = 0.49;

impl Default for SolidFill {
    fn default() -> Self {
        Self {
            on: false,
            tet_size: TET_SIZE,
            density: DENSITY,
            stiffness: STIFFNESS,
            poisson: POISSON,
            cage: false,
        }
    }
}

impl SolidFill {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// One change to a cloth's solid fill.
#[derive(Clone, Debug, PartialEq)]
pub enum SolidEdit {
    On(bool),
    TetSize(f64),
    Density(f64),
    Stiffness(f64),
    Poisson(f64),
    Cage(bool),
}

impl SolidEdit {
    pub fn label(&self) -> &'static str {
        match self {
            SolidEdit::On(_) => "Solid Fill",
            SolidEdit::TetSize(_) => "Tetrahedron Size",
            SolidEdit::Density(_) => "Solid Density",
            SolidEdit::Stiffness(_) => "Solid Stiffness",
            SolidEdit::Poisson(_) => "Poisson's Ratio",
            SolidEdit::Cage(_) => "Solid Cage",
        }
    }

    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        let between = |name: &str, v: f64, lo: f64, hi: f64| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be between {lo} and {hi}"))
            }
        };
        match self {
            SolidEdit::On(_) | SolidEdit::Cage(_) => Ok(()),
            SolidEdit::TetSize(v) => between("Tetrahedron Size", *v, 1.0e-4, 100.0),
            SolidEdit::Density(v) => between("Density", *v, 1.0, 1.0e5),
            SolidEdit::Stiffness(v) => between("Stiffness", *v, 1.0, 1.0e10),
            SolidEdit::Poisson(v) => between("Poisson's Ratio", *v, 0.0, MAX_POISSON),
        }
    }

    pub fn apply(&self, s: &mut SolidFill) {
        match self {
            SolidEdit::On(v) => s.on = *v,
            SolidEdit::TetSize(v) => s.tet_size = *v,
            SolidEdit::Density(v) => s.density = *v,
            SolidEdit::Stiffness(v) => s.stiffness = *v,
            SolidEdit::Poisson(v) => s.poisson = *v,
            SolidEdit::Cage(v) => s.cage = *v,
        }
    }

    /// The fill as `operandi.physics.cloth.list` shows it.
    pub fn json(s: &SolidFill) -> serde_json::Value {
        serde_json::json!({
            "solid": s.on,
            "tetSize": s.tet_size,
            "density": s.density,
            "stiffness": s.stiffness,
            "poisson": s.poisson,
            "cage": s.cage,
        })
    }
}

/// Whether the scene has a cloth with a solid fill set
/// (`scene-features/solid_cloth.feature`).
pub(crate) fn has_solid_cloth(scene: &Scene) -> bool {
    scene
        .cloths()
        .filter_map(Item::cloth)
        .any(|c| !c.solid.is_default())
}
