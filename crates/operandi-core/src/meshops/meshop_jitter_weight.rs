//! Jitter Weight as a Mesh Stack op (`setvmap.jitter`): replaces the
//! weights of weight map Map Name with random ones. Measured spec
//! meshops-weight-poly-bezier-2026-12-16, WPB-JW-01..06.
//!
//! - Each changed point gets a fresh random weight, whatever it had
//!   before (JW-01).
//! - Points at 0 or with no value are left alone and use up no random
//!   number (JW-02).
//! - One random stream per Seed, taken in point-index order over the
//!   changed points, so the same Seed gives the same weights (JW-03).
//!   The numbers are Operandi's own.
//! - With a Selection only the selected points change (JW-04).
//! - A falloff can be linked but changes nothing (JW-05).
//! - A blank or missing map: no change, no map made (JW-06).
//!
//! - Min + random x (Max - Min) (JW-01 v1.1). The reference stores Min and
//!   Max as curves but reads them only at 1.0, so they are plain numbers
//!   here, Min 0% and Max 100%. Map Type is kept, not shown.
use crate::mesh_stack_builtin::count;
use crate::mesh_stack_tools::hidden;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, SelElement, Typed, TypedOp};
use crate::meshop_vertex_map_common::chosen_points;
use crate::meshops::meshop_weight_common::existing_map;
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JitterWeightOp {
    #[serde(rename = "Seed")]
    pub seed: u32,
    #[serde(rename = "MapName")]
    pub map_name: String,
    #[serde(rename = "UseWeightContainer")]
    pub use_weight_container: u32,
    /// The lowest weight a point can get (WPB-JW-01 v1.1).
    #[serde(rename = "Min")]
    pub min: f64,
    /// The highest weight a point can get.
    #[serde(rename = "Max")]
    pub max: f64,
}
impl Default for JitterWeightOp {
    fn default() -> Self {
        Self {
            seed: 1,
            map_name: String::new(),
            use_weight_container: 0,
            min: 0.,
            max: 1.,
        }
    }
}

/// The `k`th number (from 0) of Seed `seed`'s random stream, in [0, 1).
pub(crate) fn jitter_weight(seed: u32, k: u32) -> f64 {
    crate::vertex_map_texture::random01((u64::from(seed) << 32) | u64::from(k))
}

impl TypedOp for JitterWeightOp {
    fn validate(&self) -> Result<()> {
        if self.min.is_finite() && self.max.is_finite() {
            Ok(())
        } else {
            Err("Min and Max must be numbers".into())
        }
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let mut out = ctx.input.clone();
        let Some(name) = existing_map(ctx.input, &self.map_name) else {
            return Ok(out);
        };
        let map = out.attributes.point_weights.entry(name).or_default();
        let mut order = chosen_points(ctx);
        order.sort_unstable();
        order.dedup();
        let mut k = 0;
        for v in order {
            let Some(w) = map.get_mut(&v) else { continue };
            if *w == 0. {
                continue;
            }
            *w = self.min + jitter_weight(self.seed, k) * (self.max - self.min);
            k += 1;
        }
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshop_types::with_element(
        vec![Arc::new(
            Typed::<JitterWeightOp>::new(
                "setvmap.jitter",
                "Jitter Weight",
                "Vertex Map",
                true,
                vec![
                    Field::new("MapName", "Map Name", FieldKind::Text),
                    count("Seed", "Seed", 0, u32::MAX),
                    Field::new("Min", "Min", FieldKind::Percent),
                    Field::new("Max", "Max", FieldKind::Percent),
                    hidden("UseWeightContainer"),
                ],
            )
            .with_falloff_weights(),
        )],
        SelElement::Point,
    )
}
