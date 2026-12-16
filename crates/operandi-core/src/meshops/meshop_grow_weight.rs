//! Grow Weight as a Mesh Stack op (`setvmap.grow`): grows the highest
//! weights of weight map Map Name out ring by ring for Steps rings
//! (Grow), or fades the map in from the selected points (Shrink).
//! Measured spec meshops-weight-poly-bezier-2026-12-16, WPB-GW-01..11.
//!
//! - Seeds (Grow): points whose weight is at least the map's highest
//!   weight x (1 - Start Threshold); they keep their value (GW-01).
//! - Ring d (d = 1..ceil(Steps)) gets Linear: 1, a fractional last ring
//!   its fraction; Gradient: max(0, 1 - d / Steps); Linear Gradient: as
//!   Linear, but a fractional last ring gets 1 - fraction. The Gradient
//!   curve isn't built: its default straight line is used. A ring point
//!   keeps the larger of its old and new weight; unset points get one
//!   (GW-02, 03, 05).
//! - Connection Type: Polygon = shares a polygon, Vertex = shares an edge
//!   (GW-04).
//! - A point whose Border Map Name weight is 1 is written, but the rings
//!   stop there; lower values don't block. With Flood Border the rings
//!   carry on past it, each point beyond counting 2 rings more (GW-06;
//!   measured on strips, 2D regions open, GW-Q2b).
//! - Save Step Map writes map "StepMap": ring d gets d - 1 (GW-07).
//! - Shrink needs a Selection: selected points become seeds set to 1.0,
//!   rings get Linear 0 (a fractional last ring 1 - fraction) or
//!   Gradient 1 - d / Steps, keeping the smaller weight (GW-08).
//! - On Grow a Selection protects the selected points: never written, the
//!   rings still pass through them (GW-09).
//! - A falloff multiplies each written ring value, except rings at or
//!   below Falloff Start Percent x Steps (GW-10).
//!
//! Provisional where nothing was measured (GW-Q3): with a falloff, the
//! falloff scales the value after the keep-larger/smaller step; Shrink
//! honours the border map and writes the step map the same way Grow does,
//! and treats Linear Gradient as Linear.
use crate::mesh_stack_builtin::{check, choice};
use crate::mesh_stack_tools::hidden;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, SelElement, Typed, TypedOp};
use crate::meshop_vertex_map_common::chosen_points;
use crate::meshops::meshop_weight_common::{Connection, existing_map, neighbours};
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrowWeightOp {
    #[serde(rename = "Steps")]
    pub steps: f64,
    #[serde(rename = "MapName")]
    pub map_name: String,
    #[serde(rename = "BorderMapName")]
    pub border_map_name: String,
    #[serde(rename = "BreakBorder")]
    pub break_border: bool,
    /// 0 Shrink, 1 Grow.
    #[serde(rename = "GrowShrink")]
    pub grow_shrink: u32,
    #[serde(rename = "UseWeightContainer")]
    pub use_weight_container: u32,
    /// 0 Polygon, 1 Vertex.
    #[serde(rename = "connectedVerts")]
    pub connected_verts: u32,
    #[serde(rename = "StartFalloff")]
    pub start_falloff: f64,
    #[serde(rename = "HighWeightThreshhold")]
    pub high_weight_threshold: f64,
    #[serde(rename = "SaveStepMap")]
    pub save_step_map: bool,
    /// 0 Gradient, 1 Linear, 2 Linear Gradient.
    #[serde(rename = "GrowMethod")]
    pub grow_method: u32,
}
impl Default for GrowWeightOp {
    fn default() -> Self {
        Self {
            steps: 0.,
            map_name: String::new(),
            border_map_name: String::new(),
            break_border: false,
            grow_shrink: 1,
            use_weight_container: 0,
            connected_verts: 0,
            start_falloff: 0.,
            high_weight_threshold: 0.,
            save_step_map: false,
            grow_method: 1,
        }
    }
}

/// How each ring's weight is worked out (Method).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Method {
    Gradient,
    Linear,
    /// Linear, except a fractional last ring gets Gradient(fraction) =
    /// 1 - fraction with the default curve (WPB-GW-02 v1.1).
    LinearGradient,
}

/// The weight map the op writes ring numbers to (WPB-GW-07).
pub(crate) const STEP_MAP: &str = "StepMap";

/// A border map weight at or above this stops the rings: only 1.0 blocks,
/// lower values don't (WPB-GW-06 v1.1; above 1 is not measured, GW-Q2b).
const BORDER_STOPS_AT: f64 = 1.;

/// With Flood Border, each point past the border counts this many rings
/// more (measured on strips, WPB-GW-06 v1.1; 2D regions are GW-Q2b).
const FLOOD_EXTRA_RINGS: usize = 2;

impl GrowWeightOp {
    fn method(&self) -> Result<Method> {
        match self.grow_method {
            0 => Ok(Method::Gradient),
            1 => Ok(Method::Linear),
            2 => Ok(Method::LinearGradient),
            _ => Err("Method must be 0 (Gradient), 1 (Linear) or 2 (Linear Gradient)".into()),
        }
    }

    /// The weight ring `d` (1 = next to the seeds) gets (WPB-GW-02,
    /// WPB-GW-08).
    fn ring_value(&self, method: Method, d: usize, grow: bool) -> f64 {
        let d = d as f64;
        match method {
            Method::Linear => {
                let reach = (self.steps - (d - 1.)).clamp(0., 1.);
                if grow { reach } else { 1. - reach }
            }
            Method::LinearGradient => {
                let reach = (self.steps - (d - 1.)).clamp(0., 1.);
                // Shrink with Linear Gradient isn't measured: as Linear.
                if grow && reach >= 1. { 1. } else { 1. - reach }
            }
            Method::Gradient => (1. - d / self.steps).max(0.),
        }
    }

    /// The points the rings start from, or None when there are none.
    fn seeds(&self, ctx: &OpContext, map: &BTreeMap<u32, f64>, grow: bool) -> Vec<u32> {
        if !grow {
            // Shrink: the selected points (WPB-GW-08); none without one.
            return match ctx.selection {
                Some(_) => chosen_points(ctx),
                None => Vec::new(),
            };
        }
        let Some(top) = map.values().copied().reduce(f64::max) else {
            return Vec::new();
        };
        let floor = top * (1. - self.high_weight_threshold);
        let n = ctx.input.vertices.len() as u32;
        map.iter()
            .filter(|&(&v, &w)| v < n && w >= floor)
            .map(|(&v, _)| v)
            .collect()
    }

    /// The points a Grow must not write (the Selection, WPB-GW-09).
    fn protected(&self, ctx: &OpContext, grow: bool) -> Vec<bool> {
        let mut out = vec![false; ctx.input.vertices.len()];
        if grow && ctx.selection.is_some() {
            for v in chosen_points(ctx) {
                out[v as usize] = true;
            }
        }
        out
    }

    /// Border map points that stop the rings (WPB-GW-06).
    fn borders(&self, mesh: &Mesh) -> Vec<bool> {
        let mut out = vec![false; mesh.vertices.len()];
        let name = self.border_map_name.trim();
        if let Some(map) = mesh.attributes.point_weights.get(name) {
            for (&v, &b) in map {
                if b >= BORDER_STOPS_AT
                    && let Some(slot) = out.get_mut(v as usize)
                {
                    *slot = true;
                }
            }
        }
        out
    }
}

impl TypedOp for GrowWeightOp {
    fn validate(&self) -> Result<()> {
        if !self.steps.is_finite() || self.steps < 0. {
            return Err("Steps must be 0 or more".into());
        }
        if !self.start_falloff.is_finite() || !self.high_weight_threshold.is_finite() {
            return Err("Falloff Start Percent and Start Threshold must be numbers".into());
        }
        if self.grow_shrink > 1 {
            return Err("Grow / Shrink must be 0 (Shrink) or 1 (Grow)".into());
        }
        Connection::from_index(self.connected_verts, "Connection Type")?;
        self.method().map(|_| ())
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let method = self.method()?;
        let how = Connection::from_index(self.connected_verts, "Connection Type")?;
        let mut out = ctx.input.clone();
        let rings_wanted = self.steps.ceil() as usize;
        let Some(name) = existing_map(ctx.input, &self.map_name) else {
            return Ok(out);
        };
        if rings_wanted == 0 {
            return Ok(out);
        }
        let grow = self.grow_shrink == 1;
        let map = &ctx.input.attributes.point_weights[&name];
        let seeds = self.seeds(ctx, map, grow);
        if seeds.is_empty() {
            return Ok(out);
        }
        let ring = rings(&Rings {
            seeds: &seeds,
            near: &neighbours(ctx.input, how),
            border: &self.borders(ctx.input),
            flood: self.break_border,
            count: rings_wanted,
        });
        let protected = self.protected(ctx, grow);
        let falloff = ctx.point_weights();
        let unscaled_up_to = self.start_falloff * self.steps;
        let target = out.attributes.point_weights.entry(name).or_default();
        if !grow {
            for &v in &seeds {
                target.insert(v, 1.);
            }
        }
        for (v, d) in ring.iter().enumerate() {
            let Some(d) = *d else { continue };
            if d == 0 || protected[v] {
                continue;
            }
            let new = self.ring_value(method, d, grow);
            let kept = match target.get(&(v as u32)) {
                Some(&old) if grow => old.max(new),
                Some(&old) => old.min(new),
                None => new,
            };
            let scale = match &falloff {
                Some(f) if d as f64 > unscaled_up_to => f.get(v).copied().unwrap_or(1.),
                _ => 1.,
            };
            target.insert(v as u32, kept * scale);
        }
        if self.save_step_map {
            let steps = out
                .attributes
                .point_weights
                .entry(STEP_MAP.into())
                .or_default();
            for (v, d) in ring.iter().enumerate() {
                if let Some(d) = d.filter(|&d| d > 0) {
                    steps.insert(v as u32, d as f64 - 1.);
                }
            }
        }
        Ok(out)
    }
}

/// What one ring walk reads.
struct Rings<'a> {
    seeds: &'a [u32],
    near: &'a [Vec<u32>],
    /// Points the walk writes but does not step past (unless `flood`).
    border: &'a [bool],
    /// Flood Border: carry on past the border, FLOOD_EXTRA_RINGS later.
    flood: bool,
    count: usize,
}

/// Each point's ring number out from the seeds (0 for a seed), or None
/// beyond the last ring.
fn rings(r: &Rings) -> Vec<Option<usize>> {
    let mut ring: Vec<Option<usize>> = vec![None; r.near.len()];
    // Rings by cost: one step normally, FLOOD_EXTRA_RINGS more for a step
    // from a border point out to a non-border point (WPB-GW-06).
    let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); r.count + 1];
    for &v in r.seeds {
        ring[v as usize] = Some(0);
        buckets[0].push(v);
    }
    for d in 0..=r.count {
        let todo = std::mem::take(&mut buckets[d]);
        for v in todo {
            if ring[v as usize] != Some(d) {
                continue;
            }
            let on_border = d > 0 && r.border[v as usize];
            if on_border && !r.flood {
                continue;
            }
            for &n in &r.near[v as usize] {
                let extra = if on_border && !r.border[n as usize] {
                    FLOOD_EXTRA_RINGS
                } else {
                    0
                };
                let at = d + 1 + extra;
                if at <= r.count && ring[n as usize].is_none_or(|old| at < old) {
                    ring[n as usize] = Some(at);
                    buckets[at].push(n);
                }
            }
        }
    }
    ring
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshop_types::with_element(
        vec![Arc::new(
            Typed::<GrowWeightOp>::new(
                "setvmap.grow",
                "Grow Weight",
                "Vertex Map",
                true,
                vec![
                    Field::new("MapName", "Map Name", FieldKind::Text),
                    choice("GrowShrink", "Grow / Shrink", &["Shrink", "Grow"]),
                    Field::new("Steps", "Steps", FieldKind::Number),
                    choice(
                        "GrowMethod",
                        "Method",
                        &["Gradient", "Linear", "Linear Gradient"],
                    ),
                    Field::new("StartFalloff", "Falloff Start Percent", FieldKind::Percent),
                    Field::new(
                        "HighWeightThreshhold",
                        "Start Threshold",
                        FieldKind::Percent,
                    ),
                    choice("connectedVerts", "Connection Type", &["Polygon", "Vertex"]),
                    Field::new("BorderMapName", "Border Map Name", FieldKind::Text),
                    check("BreakBorder", "Flood Border"),
                    check("SaveStepMap", "Save Step Map"),
                    hidden("UseWeightContainer"),
                ],
            )
            .with_falloff_weights(),
        )],
        SelElement::Point,
    )
}
