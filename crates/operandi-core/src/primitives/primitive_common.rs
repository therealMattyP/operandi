//! The options every primitive shares (spec transform-parity-2026-12-03,
//! PR-02..PR-04): Flip Plane, UV Distortion Compensation and UV Gaps, and
//! the helpers that apply the two UV options to a generated "Texture" map.
//!
//! - **Gaps** (PR-03) maps the whole layout from 0..1 into g..1−g:
//!   u' = g + u·(1 − 2g), the same for v. Points never move.
//! - **Distortion Compensation** (PR-04) gives U and V the same scale (real
//!   proportions) instead of stretching each piece to its cell, then fits
//!   the layout into the 0..1 square by its longer side, anchored at (0, 0).
//!   The Cube and Cylinder lay their pieces out again in world units
//!   (`primitive_uv.rs`, `radial.rs`); the round shapes whose map is one
//!   wrapped sheet (Sphere, Torus, Capsule) scale U and V by the sheet's
//!   real width and height ([`compensate_sheet`]).
//! - **Flip Plane** (PR-02) only matters when drawing on the work plane; it
//!   changes nothing in typed creation, so it is stored and nothing more.
use crate::{Mesh, PRIMITIVE_UV_MAP, Result};
use glam::DVec2;

/// Largest Gaps value, in percent: at 50% the layout is a single point.
pub const MAX_UV_GAPS: f64 = 50.;

/// Flip Plane, Distortion Compensation and Gaps, as every primitive tool and
/// its MeshOp carry them.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PrimitiveCommon {
    /// Which side of the work plane a drawn shape grows to (PR-02).
    /// Provisional: no effect on typed creation, as measured.
    pub flip_plane: bool,
    /// Equal U and V scale (PR-04).
    pub uv_compensation: bool,
    /// Margin around the layout, in percent of the 0..1 square (PR-03).
    pub uv_gaps: f64,
}

impl PrimitiveCommon {
    /// Refuses a Gaps value no layout can take.
    pub fn validate(&self) -> Result<()> {
        if !self.uv_gaps.is_finite() || !(0. ..=MAX_UV_GAPS).contains(&self.uv_gaps) {
            return Err(format!("Gaps must be from 0% to {MAX_UV_GAPS}%"));
        }
        Ok(())
    }
    /// Applies Gaps to the mesh's primitive map (Compensation is applied by
    /// the layouts themselves, before this).
    pub fn finish_uvs(&self, mesh: &mut Mesh) -> Result<()> {
        self.validate()?;
        apply_uv_gaps(mesh, self.uv_gaps);
        Ok(())
    }
}

/// PR-03: u' = g + u·(1 − 2g) on every corner of the primitive map.
pub fn apply_uv_gaps(mesh: &mut Mesh, gaps_percent: f64) {
    if gaps_percent == 0. {
        return;
    }
    let g = gaps_percent / 100.;
    map_uvs(mesh, |uv| DVec2::splat(g) + uv * (1. - 2. * g));
}

/// PR-04 for a layout that is one wrapped sheet, U across `extent.x` metres
/// of surface and V across `extent.y`: both get the same scale, fitted by
/// the longer side. A sheet with no length one way is left as it is.
pub fn compensate_sheet(mesh: &mut Mesh, extent: DVec2) {
    let longer = extent.max_element();
    if !(longer.is_finite() && longer > 0. && extent.min_element() > 0.) {
        return;
    }
    let scale = extent / longer;
    map_uvs(mesh, |uv| uv * scale);
}

/// An ellipse's perimeter from its semiaxes (Ramanujan's second
/// approximation, well under 0.01% off for any shape the tools make).
pub fn ellipse_perimeter(a: f64, b: f64) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    if a + b == 0. {
        return 0.;
    }
    let h = ((a - b) / (a + b)).powi(2);
    std::f64::consts::PI * (a + b) * (1. + 3. * h / (10. + (4. - 3. * h).sqrt()))
}

fn map_uvs(mesh: &mut Mesh, f: impl Fn(DVec2) -> DVec2) {
    let Some(uvs) = mesh.uv_maps.get_mut(PRIMITIVE_UV_MAP) else {
        return;
    };
    for uv in uvs.iter_mut().flatten().flatten() {
        *uv = f(*uv);
    }
}

/// A unit-circle coordinate this small is on the other axis (rounding of
/// cos and sin at quarter turns).
const ON_AXIS: f64 = 1e-12;

/// PR-06 Cylinder Bulge: a ring point at angle t (given as cos t, sin t on
/// the unit circle) moves onto the superellipse with exponent n = 2 + bulge:
/// (sgn(cos t)·|cos t|^(2/n), sgn(sin t)·|sin t|^(2/n)). Points on the axes
/// stay where they are; Bulge 0 is the circle.
pub fn superellipse_point(cos: f64, sin: f64, bulge: f64) -> DVec2 {
    let e = 2. / (2. + bulge);
    let power = |x: f64| {
        // cos 90° is 6e-17, not 0; raised to a small power that would move
        // an on-axis point by nanometres.
        if x.abs() < ON_AXIS {
            0.
        } else {
            x.signum() * x.abs().powf(e)
        }
    };
    DVec2::new(power(cos), power(sin))
}

/// Lowest Cylinder Bulge, as the Torus and Capsule clamp theirs, so the
/// exponent stays positive.
pub const MIN_CYLINDER_BULGE: f64 = -1.5;

/// Samples for [`superellipse_perimeter`]: the chord sum is then within
/// 0.001% of the true length for every Bulge the tool takes.
const PERIMETER_SAMPLES: u32 = 1024;

/// The perimeter of a Bulge outline with semiaxes `a` and `b` (the circle
/// or ellipse at Bulge 0), as the Cylinder's compensated wall width.
pub fn superellipse_perimeter(a: f64, b: f64, bulge: f64) -> f64 {
    if bulge == 0. {
        return ellipse_perimeter(a, b);
    }
    let at = |k: u32| {
        let t = std::f64::consts::TAU * f64::from(k) / f64::from(PERIMETER_SAMPLES);
        superellipse_point(t.cos(), t.sin(), bulge) * DVec2::new(a, b)
    };
    (0..PERIMETER_SAMPLES)
        .map(|k| at(k).distance(at(k + 1)))
        .sum()
}
