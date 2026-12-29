//! How fine a new simulation starts out: the Resolution (and the domain's
//! margin) of a new material body and the voxels of a Smoke Domain made
//! around a source, from the size of the mesh they are made from. A fixed
//! 5 cm gave a 10 cm glass two voxels and a pool millions of particles.
//!
//! Only making something new asks here: a body or domain that is there
//! keeps its numbers, however its mesh is edited or scaled later. A 1 m
//! cube gets the 5 cm new ones always had. The numbers are provisional
//! (PHYS-Q36).
use glam::DVec3;

use crate::physics_continua::{ContinuumKind, ContinuumSettings};
use crate::physics_estimate::LIQUID_PER_VOXEL;
use crate::physics_smoke::SmokeDomain;
use crate::{Item, Scene};

/// Grains along the side of a cube as big as the mesh's bounding box.
const GRAINS_A_SIDE: f64 = 20.0;
/// A liquid's voxels along it, at least and at most, with 5 cm where that
/// fits. Eight particles start in a voxel, so 10 are as many as 20 grains;
/// and small liquid is slow: a splash spreads as far as it would at any
/// size, over far more voxels (a 10 cm cube of water with 20 took eight
/// times as long as with 10).
const LIQUID_VOXELS: (f64, f64) = (10.0, 20.0);
/// Grains, and voxels, across the mesh's thinnest side, at least.
const GRAINS_ACROSS: f64 = 4.0;
const LIQUID_ACROSS: f64 = 2.0;
/// Grains or particles a thin mesh's box may hold for that (a wide, flat
/// one would take millions).
const MOST_GRAINS: f64 = 200_000.0;
/// The automatic domain's margin in grains: 1 m at 5 cm.
const MARGIN_GRAINS: f64 = 20.0;
/// Voxels across a smoke source's longest side, at least and at most.
const SOURCE_VOXELS: (f64, f64) = (10.0, 20.0);
/// A mesh source's shell and a ball source's radius, in voxels: 10 cm and
/// 25 cm at 5 cm.
const SHELL_VOXELS: f64 = 2.0;
const BALL_VOXELS: f64 = 5.0;
/// What the Resolution and Voxel Size rows take.
const RANGE: (f64, f64) = (0.0001, 10.0);

/// `v` to two figures, so a row shows "0.014 m", not "0.013572 m".
fn two_figures(v: f64) -> f64 {
    let digits = 1 - v.log10().floor() as i32;
    // Through the decimal text: 0.05 stays exactly 0.05.
    format!("{v:.*}", digits.max(0) as usize)
        .parse()
        .unwrap_or(v)
}

fn in_range(v: f64) -> f64 {
    two_figures(v.clamp(RANGE.0, RANGE.1))
}

/// 5 cm, or as near it as gives `longest` that many voxels.
fn voxel(usual: f64, longest: f64, (least, most): (f64, f64)) -> f64 {
    usual.clamp(longest / most, longest / least)
}

/// The Resolution and Domain Margin of a new material body of `kind`
/// whose mesh is `size` big (world space); `None` when the mesh has no
/// size.
pub fn material(kind: ContinuumKind, size: DVec3) -> Option<(f64, f64)> {
    let longest = size.max_element();
    if !(size.is_finite() && longest > 0.0) {
        return None;
    }
    let size = size.max(DVec3::splat(longest * 1.0e-3));
    let volume = size.element_product();
    let side = volume.cbrt();
    let (fine, across, each) = if kind.is_flip() {
        let usual = ContinuumSettings::default().resolution;
        (
            voxel(usual, side, LIQUID_VOXELS),
            LIQUID_ACROSS,
            LIQUID_PER_VOXEL as f64,
        )
    } else {
        (side / GRAINS_A_SIDE, GRAINS_ACROSS, 1.0)
    };
    let fine = fine.min(size.min_element() / across);
    let resolution = in_range(fine.max((volume * each / MOST_GRAINS).cbrt()));
    Some((resolution, two_figures(resolution * MARGIN_GRAINS)))
}

/// The domain made around a new smoke source whose mesh is `size` big
/// (world space): the usual box, bigger or smaller with its voxels.
pub fn domain(size: Option<DVec3>) -> SmokeDomain {
    let usual = SmokeDomain::default();
    let longest = size.map_or(0.0, |s| s.max_element());
    if !(longest.is_finite() && longest > 0.0) {
        return usual;
    }
    let voxel_size = in_range(voxel(usual.voxel_size, longest, SOURCE_VOXELS));
    SmokeDomain {
        voxel_size,
        size: (usual.size * (voxel_size / usual.voxel_size))
            .to_array()
            .map(two_figures)
            .into(),
        ..usual
    }
}

/// The Thickness and Radius of a new source in a domain of `voxel_size`:
/// thinner than a voxel or two it would miss them.
pub fn source(voxel_size: f64) -> (f64, f64) {
    let voxels = |n: f64| two_figures((voxel_size * n).clamp(RANGE.0, 1.0e3));
    (voxels(SHELL_VOXELS), voxels(BALL_VOXELS))
}

impl Scene {
    /// How big `item`'s own mesh is in the world, along its axes; `None`
    /// without points.
    pub fn mesh_world_size(&self, item: &Item) -> Option<DVec3> {
        let world = self.world_matrix(item.id).ok()?;
        let (lo, hi) = item.mesh.vertices.iter().fold(
            (DVec3::INFINITY, DVec3::NEG_INFINITY),
            |(lo, hi), p| {
                let w = world.transform_point3(*p);
                (lo.min(w), hi.max(w))
            },
        );
        let size = hi - lo;
        (size.is_finite() && size.min_element() >= 0.0).then_some(size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::dvec3;

    fn sand(size: DVec3) -> Option<(f64, f64)> {
        material(ContinuumKind::Sand, size)
    }
    fn liquid(size: DVec3) -> Option<(f64, f64)> {
        material(ContinuumKind::Liquid, size)
    }

    #[test]
    fn a_metre_cube_keeps_the_usual_numbers() {
        assert_eq!(sand(DVec3::ONE), Some((0.05, 1.0)));
        assert_eq!(liquid(DVec3::ONE), Some((0.05, 1.0)));
        assert_eq!(liquid(DVec3::splat(0.5)), Some((0.05, 1.0)));
        assert_eq!(domain(Some(DVec3::ONE)), SmokeDomain::default());
        assert_eq!(domain(Some(DVec3::splat(0.5))), SmokeDomain::default());
        assert_eq!(domain(None), SmokeDomain::default());
        assert_eq!(source(0.05), (0.1, 0.25));
    }

    #[test]
    fn small_and_big_things_get_as_many_grains() {
        assert_eq!(sand(DVec3::splat(0.1)), Some((0.005, 0.1)));
        assert_eq!(sand(DVec3::splat(10.0)), Some((0.5, 10.0)));
        assert_eq!(liquid(DVec3::splat(0.1)), Some((0.01, 0.2)));
        assert_eq!(liquid(DVec3::splat(10.0)), Some((0.5, 10.0)));
        let small = domain(Some(DVec3::splat(0.1)));
        assert_eq!((small.voxel_size, small.size), (0.01, dvec3(0.4, 0.6, 0.4)));
        assert_eq!(small.dims(), SmokeDomain::default().dims());
        let big = domain(Some(DVec3::splat(20.0)));
        assert_eq!((big.voxel_size, big.size), (1.0, dvec3(40., 60., 40.)));
    }

    #[test]
    fn a_thin_sheet_gets_grains_across_it_but_not_millions() {
        // 1 m × 1 m, 2 cm thick: four grains across.
        assert_eq!(sand(dvec3(1.0, 0.02, 1.0)).unwrap().0, 0.005);
        // Water in it: two voxels, 80,000 particles at half that size.
        assert_eq!(liquid(dvec3(1.0, 0.02, 1.0)).unwrap().0, 0.01);
        // 1 mm thick: that would be 16 million.
        let (r, _) = sand(dvec3(1.0, 0.001, 1.0)).unwrap();
        assert!((0.0015..0.002).contains(&r), "{r}");
    }

    #[test]
    fn no_size_and_no_number_is_left_to_the_defaults() {
        assert_eq!(sand(DVec3::ZERO), None);
        assert_eq!(sand(DVec3::splat(f64::NAN)), None);
        assert_eq!(domain(Some(DVec3::ZERO)), SmokeDomain::default());
        // Never outside what the rows take.
        assert_eq!(sand(DVec3::splat(1.0e-4)).unwrap().0, 0.0001);
        assert_eq!(sand(DVec3::splat(1.0e5)).unwrap().0, 10.0);
    }
}
