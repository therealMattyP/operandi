//! The particles near a point of a Particle Surface, weighted: what a
//! surface point takes from its particles, for motion blur
//! (`physics_surface_motion.rs`) and for their values
//! (`physics_surface_values.rs`).
//!
//! The particles within the surface's reach count, weighted (1 − d²/r²)³
//! like the mesher's own falloff; a point that smoothing carried beyond
//! that reach takes its nearest particle's alone. *Provisional*
//! (PHYS-Q45).

use glam::DVec3;

use crate::fxhash::FxHashMap;
use crate::physics::physics_surface::ParticleSurface;

/// How far surface `s`'s points look for particles: its reach round its
/// largest particle (`sizes` empty when they don't scale).
pub(crate) fn reach(s: &ParticleSurface, sizes: &[f64]) -> f64 {
    let largest = sizes.iter().copied().fold(1.0, f64::max);
    s.radius * s.reach * largest
}

/// The particles at `positions`, sorted into cells one reach wide.
pub(crate) struct NearPoints<'a> {
    positions: &'a [DVec3],
    reach: f64,
    cells: FxHashMap<[i64; 3], Vec<u32>>,
}

impl<'a> NearPoints<'a> {
    pub(crate) fn new(positions: &'a [DVec3], reach: f64) -> Self {
        let reach = reach.max(f64::MIN_POSITIVE);
        let mut cells: FxHashMap<[i64; 3], Vec<u32>> = FxHashMap::default();
        for (i, p) in positions.iter().enumerate() {
            cells.entry(cell(*p, reach)).or_default().push(i as u32);
        }
        Self {
            positions,
            reach,
            cells,
        }
    }

    /// The particles that count at `x`, each with its weight: those
    /// within reach; else the nearest one in the cells around (weight 1);
    /// else none.
    pub(crate) fn weights(&self, x: DVec3) -> Vec<(u32, f64)> {
        let [cx, cy, cz] = cell(x, self.reach);
        let r2 = self.reach * self.reach;
        let mut out = Vec::new();
        let mut nearest: Option<(f64, u32)> = None;
        for key in (-1..=1).flat_map(|i| {
            (-1..=1).flat_map(move |j| (-1..=1).map(move |k| [cx + i, cy + j, cz + k]))
        }) {
            for &n in self.cells.get(&key).into_iter().flatten() {
                let d2 = self.positions[n as usize].distance_squared(x);
                if nearest.is_none_or(|(d, _)| d2 < d) {
                    nearest = Some((d2, n));
                }
                let q = 1.0 - d2 / r2;
                if q > 0.0 {
                    out.push((n, q * q * q));
                }
            }
        }
        if out.is_empty() {
            out.extend(nearest.map(|(_, n)| (n, 1.0)));
        }
        out
    }

    /// The weighted mean of `value` over the particles that count at `x`;
    /// `T::default()` with none.
    pub(crate) fn blend<T>(&self, x: DVec3, value: impl Fn(usize) -> T) -> T
    where
        T: Default + std::ops::Add<Output = T> + std::ops::Mul<f64, Output = T>,
    {
        let weights = self.weights(x);
        let total: f64 = weights.iter().map(|w| w.1).sum();
        if total <= 0.0 {
            return T::default();
        }
        (weights.into_iter()).fold(T::default(), |sum, (n, w)| {
            sum + value(n as usize) * (w / total)
        })
    }
}

/// The cell `p` falls in, for cells `size` wide.
fn cell(p: DVec3, size: f64) -> [i64; 3] {
    let c = (p / size).floor();
    [c.x as i64, c.y as i64, c.z as i64]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_takes_the_particles_within_reach_or_its_nearest() {
        let positions = [DVec3::ZERO, DVec3::X];
        let near = NearPoints::new(&positions, 2.0);
        let value = |n: usize| [100.0, 300.0][n];
        assert!((near.blend(DVec3::new(0.5, 0.0, 0.0), value) - 200.0).abs() < 1e-9);
        let nearer = near.blend(DVec3::new(0.1, 0.0, 0.0), value);
        assert!(nearer > 100.0 && nearer < 200.0, "{nearer}");
        let beyond = NearPoints::new(&positions, 0.4);
        assert_eq!(beyond.weights(DVec3::new(1.5, 0.0, 0.0)), vec![(1, 1.0)]);
        assert!(beyond.weights(DVec3::new(9.0, 0.0, 0.0)).is_empty());
        assert_eq!(beyond.blend(DVec3::new(9.0, 0.0, 0.0), value), 0.0);
    }
}
