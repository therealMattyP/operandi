//! Where a Smoke Flow force reads the air for cloth, particles, material
//! points and liquid (`ForceKind::Flow`, PHYS-Q50).
//!
//! With Collide on, the matter of a smoke domain fills its voxels and
//! moves them at its own speed (`smoke_matter.rs`). Read at the point
//! itself, the air would be the point's own velocity, and the wind
//! wouldn't push it. So a point in a voxel that matter fills reads the
//! air beyond the matter instead, the way `SmokeWorld::air_around` reads
//! past a body: along each axis, on either side, it looks for the first
//! voxel the matter doesn't fill within [`REACH`] voxels and reads the
//! air one voxel past it (where neither face of the voxel touches the
//! matter); the mean of what it finds. A point with no free voxel that
//! near on any side (deep inside a liquid) feels no wind, as the wind
//! can't reach it. A point in a voxel the matter leaves free reads the
//! air where it is, as before.
//!
//! The voxels are those the matter filled at the smoke's last step (the
//! end of the frame before), from the elements where that frame left
//! them; bodies aren't counted (they read `air_around`). Leo's choice,
//! 2026-12-24 (PR 2197). Own design.

use crate::results::FrameState;
use crate::setup::Vec3;
use crate::smoke::SmokeId;
use crate::smoke_window::Window;
use crate::smoke_world::{SmokeGrid, SmokeWorld, Solids};

/// Voxels a point looks out along each axis for air the matter doesn't
/// fill.
const REACH: i64 = 4;

/// The voxels of each domain's boxes that matter fills, for the domains
/// where it does (Collide on and matter in them).
#[derive(Default)]
pub(crate) struct FreeAir {
    runs: Vec<Option<Vec<Filled>>>,
}

/// One box of a domain and which of its voxels the matter fills.
struct Filled {
    window: Window,
    filled: Vec<bool>,
}

impl SmokeWorld {
    /// The voxels the matter of `now` fills in the boxes `grids` hold:
    /// the end of the frame `grids` were stepped to.
    pub(crate) fn free_air(&self, grids: &[Vec<SmokeGrid>], now: &FrameState) -> FreeAir {
        let runs = (self.runs.iter().enumerate())
            .map(|(k, run)| {
                (run.desc.collide && !run.matter.is_empty()).then(|| {
                    let boxes = grids.get(k).map_or(&[][..], |b| &b[..]);
                    (boxes.iter())
                        .map(|grid| {
                            let d = grid.window.dims(&run.d);
                            let mut solids = Solids {
                                solid: vec![false; d.cells()],
                                velocity: vec![[0.0; 3]; d.cells()],
                                matter: Vec::new(),
                            };
                            run.matter.mark(&d, now, 0.0, &mut solids);
                            Filled {
                                window: grid.window,
                                filled: solids.solid,
                            }
                        })
                        .collect()
                })
            })
            .collect();
        FreeAir { runs }
    }
}

impl FreeAir {
    /// How the air of domain `id` moves for a point at `at` (m/s, world),
    /// past the matter where matter fills the point's voxel. `None`
    /// outside the domain's box, or inside matter with no free air near.
    pub(crate) fn flow(
        &self,
        world: &SmokeWorld,
        grids: &[Vec<SmokeGrid>],
        id: SmokeId,
        at: Vec3,
    ) -> Option<Vec3> {
        let Some(past) = self.past(world, id, at) else {
            return world.flow(grids, id, at);
        };
        let (mut sum, mut count) = ([0.0f32; 3], 0.0f32);
        for a in past.into_iter().filter_map(|p| world.flow(grids, id, p)) {
            (0..3).for_each(|c| sum[c] += a[c]);
            count += 1.0;
        }
        (count > 0.0).then(|| sum.map(|v| v / count))
    }

    /// What domain `id` holds for `read` for a point at `at`, past the
    /// matter where matter fills the point's voxel, the way [`FreeAir::flow`]
    /// reads the air: a rule on a particle in the flame reads the flame,
    /// not the particle's own empty voxel. 0 inside matter with no free
    /// air near.
    pub(crate) fn sample(
        &self,
        world: &SmokeWorld,
        grids: &[Vec<SmokeGrid>],
        id: SmokeId,
        read: crate::expr::FieldRead,
        at: Vec3,
    ) -> f32 {
        let Some(past) = self.past(world, id, at) else {
            return world.sample(grids, id, read, at);
        };
        let n = past.len();
        let sum: f32 = past
            .into_iter()
            .map(|p| world.sample(grids, id, read, p))
            .sum();
        if n == 0 { 0.0 } else { sum / n as f32 }
    }

    /// Where a point at `at` reads domain `id` past the matter: one point
    /// a voxel beyond the first free voxel along each axis and side
    /// within [`REACH`]. `None` where the matter doesn't fill the point's
    /// voxel (or outside the domain, or without matter): it reads in
    /// place.
    fn past(&self, world: &SmokeWorld, id: SmokeId, at: Vec3) -> Option<Vec<Vec3>> {
        let k = world.runs.iter().position(|r| r.desc.id == id)?;
        let Some(Some(boxes)) = self.runs.get(k) else {
            return None;
        };
        let d = &world.runs[k].d;
        let voxel: [i64; 3] = [0, 1, 2].map(|a| ((at[a] - d.origin[a]) / d.dx).floor() as i64);
        let inside = |v: [i64; 3]| (0..3).all(|a| v[a] >= 0 && v[a] < d.n[a] as i64);
        let filled = |v: [i64; 3]| {
            let v = v.map(|c| c as usize);
            boxes.iter().find(|b| b.window.holds(v)).is_some_and(|b| {
                let local = [0, 1, 2].map(|a| v[a] - b.window.lo[a]);
                let n = b.window.n;
                b.filled[local[0] + n[0] * (local[1] + n[1] * local[2])]
            })
        };
        if !inside(voxel) || !filled(voxel) {
            return None;
        }
        let mut points = Vec::new();
        for axis in 0..3 {
            for side in [-1i64, 1] {
                let Some(free) = (1..=REACH)
                    .map(|s| {
                        let mut v = voxel;
                        v[axis] += side * s;
                        v
                    })
                    .take_while(|&v| inside(v))
                    .find(|&v| !filled(v))
                else {
                    continue;
                };
                // One voxel past the first free one: both its faces are
                // air, so the matter's own speed doesn't leak in.
                let mut past = at;
                past[axis] = d.origin[axis] + (free[axis] + side) as f32 * d.dx + 0.5 * d.dx;
                points.push(past);
            }
        }
        Some(points)
    }
}
