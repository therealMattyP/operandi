//! Flame Speed: a flame creeps into the cold fuel next to it.
//!
//! Fuel catches where it is at the ignition temperature, and only the air
//! carries heat to it. A flame lit at one end of a layer of gas then stood
//! where it was lit: its heat rose with the plume, and the air it drew in
//! from the sides was cold, so the fuel beside it never caught (3 % of a
//! layer burnt in three seconds). In a real flame the burning gas heats the
//! fuel just ahead of it, by conduction and radiation over a fraction of a
//! millimetre, and the front moves into it at the flame speed (Nguyen,
//! Fedkiw and Jensen 2002, the speed their blue core moves at). A voxel is
//! far too coarse to resolve that, so each step a voxel of cold fuel next
//! to one that burns is heated towards the ignition temperature at the rate
//! that gets it there in the time the front takes to cross the gap: from
//! ambient, `distance / flame_speed` seconds. Once there it burns as any hot
//! fuel does. The heat goes only into fuel, so smoke and bare air beside a
//! flame stay as they are.

use crate::smoke::FireSettings;
use crate::smoke_advect::{Dims, par_map};
use crate::smoke_world::SmokeGrid;

/// Fuel thinner than this doesn't carry a flame on: a voxel the front
/// would heat only for a trace of fuel would only waste heat.
const LEAST_FUEL: f32 = 1.0e-4;

/// The front heats fuel this far past the ignition temperature (as a share
/// of it). Heated to the ignition temperature exactly, the step's cooling
/// and the carrying's blur left the fuel just short of it every step, and
/// the flame never moved on.
const OVERSHOOT: f32 = 0.1;

/// Heats the cold fuel next to fuel that `burning` (burnt a second this
/// step, per voxel) towards the ignition temperature, over `h` seconds.
/// Does nothing without a `flame_speed`.
pub(crate) fn spread(d: &Dims, fire: &FireSettings, grid: &mut SmokeGrid, burning: &[f32], h: f32) {
    if fire.flame_speed <= 0.0 || burning.len() != grid.fuel.len() {
        return;
    }
    let ignition = fire.ignition_temperature;
    let target = ignition * (1.0 + OVERSHOOT);
    let (fuel, temperature) = (&grid.fuel, &grid.temperature);
    let heated = par_map(d.cells(), |c| {
        if fuel[c] < LEAST_FUEL || temperature[c] >= ignition || burning[c] > 0.0 {
            return None;
        }
        let gap = nearest_burning(d, burning, c)?;
        // From ambient past ignition in gap / flame_speed seconds.
        let rise = target * fire.flame_speed * h / gap;
        Some((temperature[c] + rise).min(target))
    });
    for (c, t) in heated.into_iter().enumerate() {
        if let Some(t) = t {
            grid.temperature[c] = t;
        }
    }
}

/// The distance in metres to the nearest of the 26 voxels around `c` that
/// burns (a face, an edge or a corner away), if any does.
fn nearest_burning(d: &Dims, burning: &[f32], c: usize) -> Option<f32> {
    let [i, j, k] = d.ijk(c);
    let mut nearest: Option<usize> = None;
    for dk in -1i64..=1 {
        for dj in -1i64..=1 {
            for di in -1i64..=1 {
                let steps = (di != 0) as usize + (dj != 0) as usize + (dk != 0) as usize;
                if steps == 0 || nearest.is_some_and(|n| n <= steps) {
                    continue;
                }
                let Some(n) = neighbour(d, [i, j, k], [di, dj, dk]) else {
                    continue;
                };
                if burning[n] > 0.0 {
                    nearest = Some(steps);
                }
            }
        }
    }
    // A face away is one voxel, an edge √2, a corner √3.
    nearest.map(|steps| d.dx * (steps as f32).sqrt())
}

/// The voxel `by` away from `at`, if it is in the grid.
fn neighbour(d: &Dims, at: [usize; 3], by: [i64; 3]) -> Option<usize> {
    let mut p = [0usize; 3];
    for a in 0..3 {
        let q = at[a] as i64 + by[a];
        if q < 0 || q >= d.n[a] as i64 {
            return None;
        }
        p[a] = q as usize;
    }
    Some(d.cell(p[0], p[1], p[2]))
}
