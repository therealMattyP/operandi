//! What a simulation will take, before it runs: about how many grains,
//! particles or voxels a material body or Smoke Domain starts with, and
//! how much memory its frames take in the cache. Shown on their tabs and
//! on the Dynamics Solver's (PHYS-Q36, provisional), so a resolution that
//! is far too fine shows before Simulate, not after.
use glam::DVec3;

use crate::persistence::size_text;
use crate::physics_continua::ContinuumKind;
use crate::physics_items::solver_range;
use crate::{Item, Scene};

/// The solvers' limits (the physics crate's, checked in the adapter, so a
/// build without physics has them too).
pub(crate) const MAX_GRAINS: u64 = 2_000_000;
pub(crate) const MAX_LIQUID_PARTICLES: u64 = 4_000_000;
/// Liquid particles a voxel starts with (`FlipDesc::particles_per_cell`).
pub(crate) const LIQUID_PER_VOXEL: u64 = 8;

/// Bytes the cache keeps per grain, particle and voxel each frame: id,
/// position, velocity, the solver's matrices; a voxel's four channels.
const LIQUID_BYTES: u64 = 8 + 12 + 12;
const GRAIN_BYTES: u64 = 4 + 12 + 12 + 36 + 4;
const MATRIX_BYTES: u64 = 36;
const VOXEL_BYTES: u64 = 16;
/// The most voxels the solver works in at once, in boxes round the smoke:
/// what a frame of a finer domain can hold.
pub(crate) const MAX_BUSY_VOXELS: u64 = 1 << 24;

/// What a material body or Smoke Domain is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Grains,
    Particles,
    Voxels,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Estimate {
    pub count: u64,
    pub unit: Unit,
    /// The most the solver takes.
    pub limit: u64,
    /// Bytes a simulated frame takes in the cache.
    pub frame_bytes: u64,
}

impl Estimate {
    pub fn too_many(&self) -> bool {
        self.count > self.limit
    }

    /// "64,000 particles": short enough for a row of a narrow panel.
    pub fn amount(&self) -> String {
        let unit = match self.unit {
            Unit::Grains => "grains",
            Unit::Particles => "particles",
            Unit::Voxels => "voxels",
        };
        format!("{} {unit}", count_text(self.count))
    }

    /// "4.2 MB": what a simulated frame takes.
    pub fn frame_size(&self) -> String {
        size_text(self.frame_bytes)
    }

    /// "about 64,000 particles, 4.2 MB a frame".
    pub fn text(&self) -> String {
        let amount = self.amount();
        if self.too_many() {
            let limit = count_text(self.limit);
            return format!("about {amount}, more than the {limit} it may have");
        }
        format!("about {amount}, {} a frame", self.frame_size())
    }
}

/// "850", "64,000", "2.3 million": two or three figures, as an estimate is.
fn count_text(n: u64) -> String {
    if n >= 1_000_000 {
        let millions = format!("{:.1}", n as f64 / 1.0e6);
        return format!("{} million", millions.trim_end_matches(".0"));
    }
    let step = match n {
        0..1_000 => 10,
        1_000..10_000 => 100,
        _ => 1_000,
    };
    let n = if n < 100 {
        n
    } else {
        (n + step / 2) / step * step
    };
    crate::polygon_subdivide::group_thousands(n)
}

/// The volume `item`'s mesh encloses in the world (nonsense for an open
/// one, which the solver refuses).
fn world_volume(scene: &Scene, item: &Item) -> Option<f64> {
    let world = scene.world_matrix(item.id).ok()?;
    let points: Vec<DVec3> = (item.mesh.vertices.iter())
        .map(|p| world.transform_point3(*p))
        .collect();
    // From a point of the mesh, not the origin: far away the terms would
    // be huge and cancel badly.
    let from = *points.first()?;
    let mut six = 0.0_f64;
    for face in &item.mesh.faces {
        let Some((&first, rest)) = face.vertices.split_first() else {
            continue;
        };
        for pair in rest.windows(2) {
            let [a, b, c] = [first, pair[0], pair[1]].map(|i| points[i as usize] - from);
            six += a.dot(b.cross(c));
        }
    }
    Some((six / 6.0).abs()).filter(|v| v.is_finite())
}

/// What material body `item` starts with; `None` for any other item or
/// one without a volume.
pub fn material(scene: &Scene, item: &Item) -> Option<Estimate> {
    let c = item.continuum()?;
    let places = world_volume(scene, item)? / c.resolution.powi(3);
    if !(places.is_finite() && places > 0.0) {
        return None;
    }
    let places = places.round() as u64;
    Some(if c.kind.is_flip() {
        let count = places.saturating_mul(LIQUID_PER_VOXEL);
        let each = LIQUID_BYTES + if c.apic { MATRIX_BYTES } else { 0 };
        Estimate {
            count,
            unit: Unit::Particles,
            limit: MAX_LIQUID_PARTICLES,
            frame_bytes: count.saturating_mul(each),
        }
    } else {
        // A slurry keeps no deformation.
        let solid = c.kind != ContinuumKind::Slurry;
        let each = GRAIN_BYTES + if solid { MATRIX_BYTES } else { 0 };
        Estimate {
            count: places,
            unit: Unit::Grains,
            limit: MAX_GRAINS,
            frame_bytes: places.saturating_mul(each),
        }
    })
}

/// The voxels of Smoke Domain `item`'s box and what they take once smoke
/// fills it (or as much of it as the solver holds, [`MAX_BUSY_VOXELS`]); a
/// frame keeps only the part with smoke in it. With Grow the
/// smoke may leave the box and take more.
pub fn smoke(scene: &Scene, item: &Item) -> Option<Estimate> {
    let (scale, ..) = scene
        .world_matrix(item.id)
        .ok()?
        .to_scale_rotation_translation();
    let count = (item.smoke_domain()?.scaled(scale).dims())
        .into_iter()
        .fold(1, u64::saturating_mul);
    Some(Estimate {
        count,
        unit: Unit::Voxels,
        limit: crate::physics_smoke::MAX_VOXELS,
        frame_bytes: count.min(MAX_BUSY_VOXELS) * VOXEL_BYTES,
    })
}

/// About how much cache solver `solver`'s materials and smoke take over
/// its whole range: "about 1.2 GB for 250 frames". `None` when it has
/// neither, or one of them won't run at all.
pub fn cache_text(scene: &Scene, solver: u64) -> Option<String> {
    let settings = scene.item(solver)?.dynamics_solver()?;
    let materials = (scene.continua())
        .filter(|i| i.continuum().is_some_and(|c| c.enabled))
        .filter(|i| scene.solver_of_continuum(i) == Some(solver))
        .filter_map(|i| material(scene, i));
    let domains = (scene.smoke_domains())
        .filter(|i| i.smoke_domain().is_some_and(|d| d.enabled))
        .filter(|i| scene.solver_of_smoke(i) == Some(solver))
        .filter_map(|i| smoke(scene, i));
    let all: Vec<Estimate> = materials.chain(domains).collect();
    if all.is_empty() || all.iter().any(Estimate::too_many) {
        return None;
    }
    let a_frame = all.iter().map(|e| e.frame_bytes).sum::<u64>();
    let (start, end) = solver_range(scene, settings);
    let frames = (end - start).max(0) as u64;
    Some(format!(
        "about {} for {frames} frames",
        size_text(a_frame.saturating_mul(frames))
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_read_as_estimates() {
        for (n, text) in [
            (0, "0"),
            (64, "64"),
            (854, "850"),
            (996, "1,000"),
            (8_049, "8,000"),
            (64_310, "64,000"),
            (1_000_000, "1 million"),
            (2_340_000, "2.3 million"),
        ] {
            assert_eq!(count_text(n), text);
        }
    }
}
