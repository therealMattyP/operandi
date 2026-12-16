//! Remap Weight as a Mesh Stack op (`setvmap.remap`): remaps the weights
//! of weight map Map Name, writing them to Target Map (Map Name itself
//! when blank). Measured spec meshops-weight-poly-bezier-2026-12-16,
//! WPB-RW-01..08.
//!
//! - Use Inputs "Gradient" (the default): 1 - w, with w held to 0..1; the
//!   ranges and Automatic Input are ignored (RW-01).
//! - "Inputs": the straight line Input Min..Max -> Output Min..Max, not
//!   held (RW-02). "Both": that line, held to 0..1, then 1 - it (RW-03).
//! - Automatic Input Min / Max use the lowest / highest weight in the map
//!   (Inputs and Both only; RW-04, RW-Q1 open for a Selection).
//! - Every (selected) point is written; a point with no value reads as 0
//!   (RW-05, RW-07). Target Map is made when missing and the source stays
//!   as it was (RW-06).
//! - Falloff Type None ignores a linked falloff; Before multiplies each
//!   weight by it before remapping, After multiplies the result (RW-08).
//!
//! Not built: the Gradient curve (only its default, the straight 1 - w),
//! Target Map Types other than a weight map, Map Type containers. A blank
//! or missing Map Name changes nothing (not measured, RW-Q3).
use crate::mesh_stack_builtin::{check, choice};
use crate::mesh_stack_tools::hidden;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, SelElement, Typed, TypedOp};
use crate::meshop_vertex_map_common::chosen_points;
use crate::meshops::meshop_weight_common::{dense, existing_map, write_scaled};
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemapWeightOp {
    #[serde(rename = "MapName")]
    pub map_name: String,
    #[serde(rename = "TargetMap")]
    pub target_map: String,
    #[serde(rename = "UseWeightContainer")]
    pub use_weight_container: u32,
    #[serde(rename = "TargetUseWeightContainer")]
    pub target_use_weight_container: u32,
    #[serde(rename = "falloffType")]
    pub falloff_type: u32,
    #[serde(rename = "useInputs")]
    pub use_inputs: u32,
    #[serde(rename = "inputMin")]
    pub input_min: f64,
    #[serde(rename = "inputMax")]
    pub input_max: f64,
    #[serde(rename = "outputMin")]
    pub output_min: f64,
    #[serde(rename = "outputMax")]
    pub output_max: f64,
    #[serde(rename = "autoMin")]
    pub auto_min: bool,
    #[serde(rename = "autoMax")]
    pub auto_max: bool,
}
impl Default for RemapWeightOp {
    fn default() -> Self {
        Self {
            map_name: String::new(),
            target_map: String::new(),
            use_weight_container: 0,
            target_use_weight_container: 0,
            falloff_type: 0,
            use_inputs: 0,
            input_min: 0.,
            input_max: 1.,
            output_min: 0.,
            output_max: 1.,
            auto_min: false,
            auto_max: false,
        }
    }
}

/// Falloff Type values: 0 None, 1 Before, 2 After.
const FALLOFF_BEFORE: u32 = 1;
const FALLOFF_AFTER: u32 = 2;

/// Which parts of the remap run (Use Inputs).
#[derive(Clone, Copy, Debug, PartialEq)]
enum UseInputs {
    Gradient,
    Inputs,
    Both,
}

/// The default Gradient curve: 1 - x, x held to 0..1 (WPB-RW-01).
pub(crate) fn gradient(x: f64) -> f64 {
    1. - x.clamp(0., 1.)
}

/// `w` on the straight line from `lo..hi` onto `out_lo..out_hi`, not
/// held (WPB-RW-02).
pub(crate) fn line(w: f64, (lo, hi): (f64, f64), (out_lo, out_hi): (f64, f64)) -> f64 {
    out_lo + (w - lo) / (hi - lo) * (out_hi - out_lo)
}

impl RemapWeightOp {
    fn use_inputs(&self) -> Result<UseInputs> {
        match self.use_inputs {
            0 => Ok(UseInputs::Gradient),
            1 => Ok(UseInputs::Inputs),
            2 => Ok(UseInputs::Both),
            _ => Err("Use Inputs must be 0 (Gradient), 1 (Inputs) or 2 (Both)".into()),
        }
    }

    /// The input range, with Automatic Input from the map (WPB-RW-04).
    fn input_range(&self, map: &BTreeMap<u32, f64>) -> Result<(f64, f64)> {
        let lowest = map.values().copied().reduce(f64::min);
        let highest = map.values().copied().reduce(f64::max);
        let lo = match lowest {
            Some(l) if self.auto_min => l,
            _ => self.input_min,
        };
        let hi = match highest {
            Some(h) if self.auto_max => h,
            _ => self.input_max,
        };
        if lo == hi {
            return Err("Input Minimum and Input Maximum must differ".into());
        }
        Ok((lo, hi))
    }
}

impl TypedOp for RemapWeightOp {
    fn validate(&self) -> Result<()> {
        let all = [
            self.input_min,
            self.input_max,
            self.output_min,
            self.output_max,
        ];
        if !all.iter().all(|v| v.is_finite()) {
            return Err("The input and output ranges must be numbers".into());
        }
        if self.falloff_type > 2 {
            return Err("Falloff Type must be 0 (None), 1 (Before) or 2 (After)".into());
        }
        self.use_inputs().map(|_| ())
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let mode = self.use_inputs()?;
        let mut out = ctx.input.clone();
        let Some(name) = existing_map(ctx.input, &self.map_name) else {
            return Ok(out);
        };
        let map = &ctx.input.attributes.point_weights[&name];
        let output = (self.output_min, self.output_max);
        let range = match mode {
            UseInputs::Gradient => None,
            _ => Some(self.input_range(map)?),
        };
        let mut weights = dense(ctx.input, &name);
        // Falloff Type Before scales the input, After the result
        // (WPB-RW-08 v1.1); None ignores the falloff.
        if self.falloff_type == FALLOFF_BEFORE
            && let Some(f) = ctx.point_weights()
        {
            for (w, f) in weights.iter_mut().zip(f) {
                *w *= f;
            }
        }
        let new: BTreeMap<u32, f64> = chosen_points(ctx)
            .into_iter()
            .map(|v| {
                let w = weights[v as usize];
                let value = match (mode, range) {
                    (UseInputs::Inputs, Some(r)) => line(w, r, output),
                    (UseInputs::Both, Some(r)) => gradient(line(w, r, output)),
                    _ => gradient(w),
                };
                (v, value)
            })
            .collect();
        let target = match self.target_map.trim() {
            "" => name,
            t => t.to_owned(),
        };
        write_scaled(
            ctx,
            &mut out,
            &target,
            &new,
            self.falloff_type == FALLOFF_AFTER,
        );
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshop_types::with_element(
        vec![Arc::new(
            Typed::<RemapWeightOp>::new(
                "setvmap.remap",
                "Remap Weight",
                "Vertex Map",
                true,
                vec![
                    Field::new("MapName", "Map Name", FieldKind::Text),
                    Field::new("TargetMap", "Target Map", FieldKind::Text),
                    choice("useInputs", "Use Inputs", &["Gradient", "Inputs", "Both"]),
                    Field::new("inputMin", "Input Minimum", FieldKind::Number),
                    Field::new("inputMax", "Input Maximum", FieldKind::Number),
                    Field::new("outputMin", "Output Minimum", FieldKind::Number),
                    Field::new("outputMax", "Output Maximum", FieldKind::Number),
                    check("autoMin", "Automatic Input: Min"),
                    check("autoMax", "Automatic Input: Max"),
                    choice("falloffType", "Falloff Type", &["None", "Before", "After"]),
                    hidden("UseWeightContainer"),
                    hidden("TargetUseWeightContainer"),
                ],
            )
            .with_falloff_weights(),
        )],
        SelElement::Point,
    )
}
