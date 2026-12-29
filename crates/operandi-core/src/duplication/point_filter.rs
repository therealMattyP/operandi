//! Only Where: a filter that keeps the points whose value of one name is
//! in a range, so several looks come from one point source. An Instancer
//! reads the value from its Point Source mesh's weight map of that name;
//! a Particle Surface from its particles' simulation values (which show
//! as the same weight maps). A point without the value counts as 0.
//!
//! Whitewater points carry `kind` (0 spray, 1 foam, 2 bubble), so one
//! Instancer can copy droplets onto the spray while a Particle Surface
//! wraps only the foam. Names and behaviour are Operandi's own and
//! *provisional* (PHYS-Q27).
use serde::{Deserialize, Serialize};

use crate::Result;

/// Keeps the points whose `value` is from `from` to `to`, both included.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PointFilter {
    /// The weight map's (or simulation value's) name.
    pub value: String,
    pub from: f64,
    pub to: f64,
}

impl Default for PointFilter {
    fn default() -> Self {
        Self {
            value: String::new(),
            from: 0.5,
            to: 1.0,
        }
    }
}

impl PointFilter {
    /// Whether a point with `v` is kept.
    pub fn keeps(&self, v: f64) -> bool {
        v >= self.from && v <= self.to
    }

    /// Refuses a filter without a name, or with an end that isn't a number.
    pub fn validate(&self) -> Result<()> {
        if self.value.trim().is_empty() {
            return Err("Only Where needs a value's name".into());
        }
        if self.from.is_nan() || self.to.is_nan() {
            return Err("Only Where's From and To must be numbers".into());
        }
        Ok(())
    }

    /// Which of `n` points are kept, by `values` (one per point; missing
    /// ones are 0).
    pub fn keep_mask(&self, n: usize, values: Option<&[f32]>) -> Vec<bool> {
        (0..n)
            .map(|i| {
                let v = values.and_then(|v| v.get(i)).copied().unwrap_or(0.0);
                self.keeps(f64::from(v))
            })
            .collect()
    }
}

/// Sets a filter's From (nothing without a filter); its To moves up with
/// it when they would cross.
pub(crate) fn set_from(only: &mut Option<PointFilter>, v: f64) {
    if let Some(f) = only {
        f.from = v;
        f.to = f.to.max(v);
    }
}

/// Sets a filter's To (nothing without a filter); its From moves down
/// with it when they would cross.
pub(crate) fn set_to(only: &mut Option<PointFilter>, v: f64) {
    if let Some(f) = only {
        f.to = v;
        f.from = f.from.min(v);
    }
}

/// Whether a scene has an Instancer or Particle Surface with Only Where
/// (`point_filter.feature`).
pub(crate) fn has_point_filters(scene: &crate::Scene) -> bool {
    scene.items.iter().any(|i| {
        i.replicator.as_deref().is_some_and(|r| r.only.is_some())
            || i.particle_surface().is_some_and(|s| s.only.is_some())
    })
}
