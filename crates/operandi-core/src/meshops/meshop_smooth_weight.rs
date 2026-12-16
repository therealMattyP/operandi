//! Smooth Weight as a Mesh Stack op (`setvmap.smooth`): smooths the
//! weights of weight map Map Name, Count times. Measured spec
//! meshops-weight-poly-bezier-2026-12-16, WPB-SW-01..06.
//!
//! - Polygon weighting (SW-01): new = (k w + S) / (k + C), where S sums
//!   the other points' weights of every polygon around the point (a point
//!   sharing two polygons counts twice), C counts them, and k = the number
//!   of polygons around the point + 1 / Weight.
//! - Vertex weighting (SW-02): new = (w / Weight + sum of edge
//!   neighbours) / (1 / Weight + their number).
//! - Pass 1 reads only the old weights; passes 2..Count update in place
//!   in point-index order (SW-03). Count 0 or Weight 0: no change.
//! - A point with no value reads as 0 and every (selected) point gets a
//!   value; unselected points still count as neighbours (SW-04, SW-05).
//! - A falloff multiplies the smoothed result (SW-06).
//!
//! Not measured, so provisional: a blank or missing Map Name changes
//! nothing (RW-Q3). Map Type is kept, not shown.
use crate::mesh_stack_builtin::{choice, count};
use crate::mesh_stack_tools::hidden;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, SelElement, Typed, TypedOp};
use crate::meshops::meshop_weight_common::{
    Connection, chosen_flags, dense, existing_map, neighbours, write_scaled,
};
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The most passes one op runs (as the Smooth op's Smoothing Iterations).
const MAX_PASSES: u32 = 10_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SmoothWeightOp {
    #[serde(rename = "MapName")]
    pub map_name: String,
    #[serde(rename = "UseWeightContainer")]
    pub use_weight_container: u32,
    #[serde(rename = "Count")]
    pub count: u32,
    #[serde(rename = "Weight")]
    pub weight: f64,
    /// 0 Polygon, 1 Vertex.
    #[serde(rename = "WeightingType")]
    pub weighting_type: u32,
}
impl Default for SmoothWeightOp {
    fn default() -> Self {
        Self {
            map_name: String::new(),
            use_weight_container: 0,
            count: 1,
            weight: 1.,
            weighting_type: 0,
        }
    }
}

/// What one point is averaged with.
#[derive(Clone, Debug, Default)]
pub(crate) struct Around {
    /// The point's own share (k in WPB-SW-01).
    own: f64,
    /// Neighbouring points, repeated once per polygon they share.
    near: Vec<u32>,
}

/// Each point's `Around` for `how` and `weight` (WPB-SW-01, WPB-SW-02).
pub(crate) fn surroundings(mesh: &Mesh, how: Connection, weight: f64) -> Vec<Around> {
    let n = mesh.vertices.len();
    let mut out = vec![Around::default(); n];
    match how {
        Connection::Polygon => {
            for f in &mesh.faces {
                for &p in &f.vertices {
                    let a = &mut out[p as usize];
                    a.own += 1.;
                    a.near
                        .extend(f.vertices.iter().copied().filter(|&q| q != p));
                }
            }
        }
        Connection::Edge => {
            for (p, near) in neighbours(mesh, how).into_iter().enumerate() {
                out[p].near = near;
            }
        }
    }
    for a in &mut out {
        a.own += 1. / weight;
    }
    out
}

/// One point's smoothed weight read from `w`.
fn smoothed(a: &Around, own: f64, w: &[f64]) -> f64 {
    let sum: f64 = a.near.iter().map(|&q| w[q as usize]).sum();
    (a.own * own + sum) / (a.own + a.near.len() as f64)
}

/// `weights` after `passes` passes on the points flagged in `chosen`:
/// pass 1 all at once from the old weights, later passes in place in
/// point order (WPB-SW-03).
pub(crate) fn smooth_passes(
    weights: &[f64],
    around: &[Around],
    chosen: &[bool],
    passes: u32,
) -> Vec<f64> {
    let mut now = weights.to_vec();
    if passes == 0 {
        return now;
    }
    for v in 0..now.len() {
        if chosen[v] {
            now[v] = smoothed(&around[v], weights[v], weights);
        }
    }
    for _ in 1..passes {
        for v in 0..now.len() {
            if chosen[v] {
                now[v] = smoothed(&around[v], now[v], &now);
            }
        }
    }
    now
}

impl TypedOp for SmoothWeightOp {
    fn validate(&self) -> Result<()> {
        if !self.weight.is_finite() || self.weight < 0. {
            return Err("Weight must be 0% or more".into());
        }
        if self.count > MAX_PASSES {
            return Err(format!("Count must be at most {MAX_PASSES}"));
        }
        Connection::from_index(self.weighting_type, "Weighting Type").map(|_| ())
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let how = Connection::from_index(self.weighting_type, "Weighting Type")?;
        let mut out = ctx.input.clone();
        let Some(name) = existing_map(ctx.input, &self.map_name) else {
            return Ok(out);
        };
        if self.count == 0 || self.weight == 0. {
            return Ok(out);
        }
        let chosen = chosen_flags(ctx);
        let after = smooth_passes(
            &dense(ctx.input, &name),
            &surroundings(ctx.input, how, self.weight),
            &chosen,
            self.count,
        );
        let new = after
            .into_iter()
            .enumerate()
            .filter(|(v, _)| chosen[*v])
            .map(|(v, w)| (v as u32, w))
            .collect();
        write_scaled(ctx, &mut out, &name, &new, true);
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshop_types::with_element(
        vec![Arc::new(
            Typed::<SmoothWeightOp>::new(
                "setvmap.smooth",
                "Smooth Weight",
                "Vertex Map",
                true,
                vec![
                    Field::new("MapName", "Map Name", FieldKind::Text),
                    count("Count", "Count", 0, MAX_PASSES),
                    Field::new("Weight", "Weight", FieldKind::Percent),
                    choice("WeightingType", "Weighting Type", &["Polygon", "Vertex"]),
                    hidden("UseWeightContainer"),
                ],
            )
            .with_falloff_weights(),
        )],
        SelElement::Point,
    )
}
