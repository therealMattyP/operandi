//! A Particle Surface carries its particles' simulation values (physics
//! plan section 13, derived output): every value of the source's shown
//! points (`physics_point_values.rs`) becomes a weight map of the same
//! name on the surface's points, so a Vertex Map texture can colour a
//! liquid by how hot it is or blend two liquids by which one they are.
//!
//! - A surface point takes the weighted mean of its particles' values
//!   (`physics_surface_near.rs`), like its velocity for motion blur.
//! - The maps are built with the surface and cached with it: the cache
//!   key hashes the values too.
//! - A Vertex Map texture reads a weight between 0 and 1 (GQ-5), so a
//!   value meant for one is scaled by a rule, e.g. `clamp((@temp - 300) /
//!   900, 0, 1)`.
//! - The maps list (`Scene::vertex_maps`) offers the values the sources
//!   are given, so a texture can pick one before anything is simulated.
//!
//! *Provisional* (PHYS-Q46).

use std::collections::{BTreeMap, BTreeSet};
use std::hash::Hasher;

use glam::DVec3;
use rayon::prelude::*;

use crate::Scene;
use crate::fxhash::FxHasher;
use crate::physics::physics_surface_near::NearPoints;

/// Below this many surface points one thread samples them.
const PARALLEL_POINTS: usize = 4096;

/// `key` with `values` mixed in, so the same surface with other values
/// is another cache entry.
pub(crate) fn with_values_key(key: u64, values: &[(String, Vec<f32>)]) -> u64 {
    if values.is_empty() {
        return key;
    }
    let mut h = FxHasher::default();
    h.write_u64(key);
    for (name, data) in values {
        h.write(name.as_bytes());
        h.write_usize(data.len());
        for v in data {
            h.write_u32(v.to_bits());
        }
    }
    h.finish()
}

/// One weight map per value, at the surface points `at` (world), from
/// the particles at `positions` (world) within `reach`.
pub(crate) fn value_weights(
    positions: &[DVec3],
    values: &[(String, Vec<f32>)],
    reach: f64,
    at: &[DVec3],
) -> BTreeMap<String, BTreeMap<u32, f64>> {
    if values.is_empty() {
        return BTreeMap::new();
    }
    let near = NearPoints::new(positions, reach);
    let sample = |x: &DVec3| -> Vec<f64> {
        let weights = near.weights(*x);
        let total: f64 = weights.iter().map(|w| w.1).sum();
        (values.iter())
            .map(|(_, data)| {
                let sum: f64 = (weights.iter())
                    .map(|&(n, w)| w * f64::from(data.get(n as usize).copied().unwrap_or(0.0)))
                    .sum();
                if total > 0.0 { sum / total } else { 0.0 }
            })
            .collect()
    };
    let sampled: Vec<Vec<f64>> = if at.len() >= PARALLEL_POINTS {
        at.par_iter().map(sample).collect()
    } else {
        at.iter().map(sample).collect()
    };
    (values.iter().enumerate())
        .map(|(k, (name, _))| {
            let map = (sampled.iter().enumerate())
                .map(|(p, v)| (p as u32, v[k]))
                .collect();
            (name.clone(), map)
        })
        .collect()
}

impl Scene {
    /// The values Particle Surfaces carry as weight maps: those given to
    /// their sources (a Particles item's emitters, a material body) and
    /// those their sources show now.
    pub(crate) fn surface_value_names(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for source in self
            .particle_surfaces()
            .filter_map(|s| s.particle_surface()?.source)
        {
            let points = &self.particle_points;
            if let Some(shown) = points.held(source).or_else(|| points.get(source)) {
                out.extend(shown.data.values.iter().map(|(name, _)| name.clone()));
            }
            if let Some(c) = self.item(source).and_then(|i| i.continuum()) {
                out.extend(c.values.keys().cloned());
            }
            for e in self.particle_emitters() {
                if self.system_of_emitter(e) == Some(source)
                    && let Some(given) = e.particle_emitter()
                {
                    out.extend(given.values.keys().cloned());
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_surface_point_takes_the_values_around_it() {
        let positions = [DVec3::ZERO, DVec3::X];
        let values = vec![
            ("phase".to_string(), vec![0.0, 1.0]),
            ("temp".to_string(), vec![100.0, 300.0]),
        ];
        let at = [DVec3::new(0.5, 0.0, 0.0), DVec3::new(0.1, 0.0, 0.0)];
        let maps = value_weights(&positions, &values, 2.0, &at);
        assert_eq!(maps.keys().collect::<Vec<_>>(), ["phase", "temp"]);
        assert!(
            (maps["temp"][&0] - 200.0).abs() < 1e-9,
            "half way: the mean"
        );
        assert!((maps["phase"][&0] - 0.5).abs() < 1e-9);
        let nearer = maps["temp"][&1];
        assert!(
            nearer > 100.0 && nearer < 200.0,
            "nearer the first: {nearer}"
        );
        assert!(value_weights(&positions, &[], 2.0, &at).is_empty());
    }

    #[test]
    fn other_values_give_another_key() {
        let a = vec![("temp".to_string(), vec![1.0])];
        let b = vec![("temp".to_string(), vec![2.0])];
        assert_ne!(with_values_key(7, &a), with_values_key(7, &b));
        assert_eq!(with_values_key(7, &a), with_values_key(7, &a));
        assert_eq!(with_values_key(7, &[]), 7, "no values: the key as it was");
    }
}
