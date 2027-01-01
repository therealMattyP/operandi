//! Solid soft bodies (stage 6c): a closed cloth filled with tetrahedra,
//! so it has real volume inside (flesh, rubber, foam) instead of only a
//! skin. Plain data for the setup; the filling is `solid_fill.rs`, the
//! material `solid_tets.rs`.
//!
//! A solid is still a cloth (`ClothDesc::solid`): its triangles are its
//! surface for collisions and every coupling cloth has, its points are
//! the surface's corners, and the solver adds interior points after them.
//! The tetrahedra carry its elasticity, so its stretch and bend springs
//! are left out. The material is fixed corotated elasticity (Stomakhin et
//! al. 2012, the same model as the Jelly material body): stiffness is
//! Young's modulus and how it bulges when squeezed is Poisson's ratio.
//!
//! Names and defaults are Operandi's own and provisional (PHYS-Q15).

use serde::{Deserialize, Serialize};

use crate::error::{PhysicsError, Result};
use crate::setup::Vec3;

/// How a closed cloth is filled.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SolidDesc {
    /// About how far apart the interior points are, metres. The surface's
    /// own points are always corners as well.
    pub cell: f32,
    /// kg per cubic metre (the cloth's mass per area is not used).
    pub density: f32,
    /// Young's modulus, pascals: about 1e4 for jelly, 1e5 for soft foam
    /// and flesh, 1e6 and up for rubber.
    pub stiffness: f32,
    /// Poisson's ratio, 0 to below 0.5: 0 squeezes without bulging, 0.45
    /// keeps nearly all of its volume.
    pub poisson: f32,
    /// Fill a coarse cage of tetrahedra round the surface instead: a grid
    /// of cubes `cell` apart covering it, each split into six
    /// tetrahedra, with the surface's points riding inside them (embedding:
    /// a detailed mesh costs no more than its cage). Off: the surface's own points are corners.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cage: bool,
    /// Interior points the setup gives itself, in world space at the start
    /// frame, after the cloth's points (index `points.len()` onwards).
    /// Empty: the solver fills the surface at `cell`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interior: Vec<Vec3>,
    /// Tetrahedra over the cloth's points and then `interior`, given with
    /// `interior`. Empty: the solver makes them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tets: Vec<[u32; 4]>,
}

impl SolidDesc {
    /// A soft rubbery solid with points about `cell` apart.
    pub fn new(cell: f32) -> SolidDesc {
        SolidDesc {
            cell,
            density: DEFAULT_DENSITY,
            stiffness: DEFAULT_STIFFNESS,
            poisson: DEFAULT_POISSON,
            cage: false,
            interior: Vec::new(),
            tets: Vec::new(),
        }
    }

    /// The Lamé parameters (μ, λ) of its stiffness and Poisson's ratio.
    pub(crate) fn lame(&self) -> (f32, f32) {
        let (e, nu) = (self.stiffness, self.poisson);
        let mu = e / (2.0 * (1.0 + nu));
        let lambda = e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
        (mu, lambda)
    }
}

/// Water's density: flesh and wet foam are close.
pub const DEFAULT_DENSITY: f32 = 1000.0;
/// Soft rubber, a squash toy: a 10 cm ball sags visibly under its weight.
pub const DEFAULT_STIFFNESS: f32 = 1.0e5;
/// Rubber-like: keeps most of its volume.
pub const DEFAULT_POISSON: f32 = 0.4;
/// The most a Poisson's ratio may be: at 0.5 λ is infinite.
pub const MAX_POISSON: f32 = 0.49;
/// Cells smaller than this share of the body's size make too many points.
const MAX_CELLS_ACROSS: f32 = 400.0;

/// Checks a cloth's filling; `points` is the cloth's point count and
/// `size` the largest side of its box.
pub(crate) fn validate(id: u64, s: &SolidDesc, points: usize, size: f32) -> Result<()> {
    let bad = |m: &str| Err(PhysicsError::InvalidSetup(format!("cloth {id}: {m}")));
    if !(s.cell.is_finite() && s.cell > 0.0) || s.cell * MAX_CELLS_ACROSS < size {
        return bad("the tetrahedron size is above 0 and at least 1/400 of the body");
    }
    if !(s.density.is_finite() && s.density > 0.0) {
        return bad("density is above 0");
    }
    if !(s.stiffness.is_finite() && s.stiffness > 0.0) {
        return bad("stiffness is above 0");
    }
    if !(0.0..=MAX_POISSON).contains(&s.poisson) {
        return bad("Poisson's ratio is 0 to 0.49");
    }
    if !s.interior.iter().flatten().all(|v| v.is_finite()) {
        return bad("an interior point isn't finite");
    }
    let all = points + s.interior.len();
    let in_range = |t: &[u32; 4]| t.iter().all(|&v| (v as usize) < all);
    let distinct = |t: &[u32; 4]| (0..4).all(|a| (a + 1..4).all(|b| t[a] != t[b]));
    if !s.tets.iter().all(|t| in_range(t) && distinct(t)) {
        return bad("a tetrahedron names a point it hasn't");
    }
    if s.tets.is_empty() && !s.interior.is_empty() {
        return bad("interior points come with their tetrahedra");
    }
    Ok(())
}

/// The largest side of the box round `points`.
pub(crate) fn size_of(points: &[Vec3]) -> f32 {
    (0..3)
        .map(|k| {
            let (lo, hi) = (points.iter())
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(p[k]), hi.max(p[k]))
                });
            hi - lo
        })
        .fold(0.0, f32::max)
}
