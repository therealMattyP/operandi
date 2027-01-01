//! A liquid's particle values while it steps. The values come off the
//! particles before the frame's steps (`flip_values.rs`), because particles
//! come and go inside them; what reads a value during a step finds it here
//! by particle id. A particle made during the frame has the liquid's given
//! value, or the name's default.
//!
//! Each step works on voxels, so a value is read as the mean over the
//! particles in a voxel. A voxel with liquid but no particle (deep under a
//! narrow band) reads the liquid's given value.
//!
//! Forces with Scale by Value read it on liquid (PHYS-Q42); per-particle
//! density and viscosity are meant to read it too. *Provisional*.

use std::collections::HashMap;

use crate::flip_values::Kin;

use crate::flip::FlipFrame;
use crate::flip_grid::cell_of;
use crate::smoke_advect::Dims;
use crate::values::{Channel, Values, default_of};

/// The values of one liquid's particles as the frame began.
pub(crate) struct StepValues<'a> {
    at: HashMap<u64, usize>,
    values: &'a Values,
    given: &'a [(String, f32)],
}

impl<'a> StepValues<'a> {
    /// `values` belong to the particles `ids`; `given` are the liquid's
    /// own, for particles made later.
    pub(crate) fn new(ids: &[u64], values: &'a Values, given: &'a [(String, f32)]) -> Self {
        let at = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        StepValues { at, values, given }
    }

    /// Whether some particle has `name` (or particles made later get it).
    pub(crate) fn has(&self, name: &str) -> bool {
        self.values.get(name).is_some() || self.given.iter().any(|(n, _)| n == name)
    }

    /// What a particle made during the frame has.
    fn fresh(&self, name: &str) -> f32 {
        (self.given.iter())
            .find(|(n, _)| n == name)
            .map_or_else(|| default_of(name), |g| g.1)
    }

    /// The particle `id`'s value of `name`; a particle made during the
    /// frame beside another (`kin`) has that one's.
    pub(crate) fn value(&self, name: &str, id: u64, kin: &Kin) -> f32 {
        let id = kin.root(id, |k| self.at.contains_key(&k)).unwrap_or(id);
        match (self.at.get(&id), self.values.get(name)) {
            (Some(&i), Some(data)) => data[i],
            (Some(_), None) => default_of(name),
            (None, _) => self.fresh(name),
        }
    }

    /// For each of `cells` (voxels of `d`), the mean of `map(value)` of
    /// each name over the particles in it, as one channel per name in
    /// `cells` order.
    pub(crate) fn cell_means(
        &self,
        d: &Dims,
        particles: &FlipFrame,
        cells: &[usize],
        names: &[&str],
        map: impl Fn(f32) -> f32,
    ) -> Values {
        let slot: HashMap<usize, usize> = cells.iter().enumerate().map(|(k, &c)| (c, k)).collect();
        let mut count = vec![0u32; cells.len()];
        let mut sums = vec![vec![0.0f32; cells.len()]; names.len()];
        for (p, id) in particles.positions.iter().zip(&particles.ids) {
            let Some(&k) = slot.get(&cell_of(d, *p)) else {
                continue;
            };
            count[k] += 1;
            for (sum, name) in sums.iter_mut().zip(names) {
                sum[k] += map(self.value(name, *id, &particles.kin));
            }
        }
        let channels = (names.iter().zip(sums))
            .map(|(name, mut data)| {
                let empty = map(self.fresh(name));
                for (v, &n) in data.iter_mut().zip(&count) {
                    *v = if n == 0 { empty } else { *v / n as f32 };
                }
                Channel {
                    name: name.to_string(),
                    data,
                }
            })
            .collect();
        Values { channels }
    }
}
