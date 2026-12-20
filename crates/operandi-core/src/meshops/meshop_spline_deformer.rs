//! Spline Deformer as a Mesh Stack deformer (`deform.spline.item`,
//! Operandi's own id): bends the mesh along one of its curves. The
//! distance along Axis (from Start, times Length Scale) becomes the
//! distance along the curve, and the rest of each point's place is laid
//! square to the curve there, so a straight column follows the curve.
//!
//! Provisional (MOQ-68): values and defaults are Operandi's own; Curve
//! Index counts the mesh's own curves (any kind); the curve's own points
//! don't move; past the curve's ends the mesh carries on straight. With
//! no curves the step passes the mesh through.
//!
//! Curve Item (deformer sources step 5): any other mesh item's curves
//! instead of the mesh's own, followed live where that item is and as
//! its own stack shapes it ([`followed`]). 0 (none) keeps the old
//! behaviour, and scenes saved before it load as 0.
use crate::mesh_stack_builtin::{choice, count, distance};
use crate::meshop_curve_deform_common::{CurvePath, followed, square_to};
use crate::meshop_deformer_common::{FOLDER, axis_of, deform_points, strength};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::{CurveKind, Mesh, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;

pub const SPLINE_DEFORMER_ID: &str = "deform.spline.item";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SplineDeformerOp {
    /// The mesh item whose curves it follows; 0 = the mesh's own.
    /// Scenes saved before it read as 0.
    #[serde(default)]
    pub curve_item: u64,
    /// Which of the mesh's curves (or the Curve Item's), counting from 0.
    pub index: u32,
    /// 0 X, 1 Y, 2 Z: the mesh's length runs along it.
    pub axis: u32,
    /// Where along Axis the curve starts.
    pub start: f64,
    pub scale: f64,
    pub strength: f64,
}
impl Default for SplineDeformerOp {
    fn default() -> Self {
        Self {
            curve_item: 0,
            index: 0,
            axis: 1,
            start: 0.,
            scale: 1.,
            strength: 1.,
        }
    }
}

/// Bends `ctx`'s points along `path` (the shared engine), leaving the
/// points in `fixed` where they are.
#[allow(clippy::too_many_arguments)]
pub(crate) fn along(
    ctx: &OpContext,
    path: &CurvePath,
    fixed: &BTreeSet<u32>,
    axis: u32,
    start: f64,
    scale: f64,
    strength: f64,
    what: &str,
) -> Result<Mesh> {
    let a = axis_of(axis, what)?;
    crate::mesh_stack_builtin::finite(&[start, scale], what)?;
    let u = square_to(a);
    let v = a.cross(u);
    deform_points(ctx, strength, |i, p| {
        if fixed.contains(&(i as u32)) {
            return p;
        }
        let (at, [_, n, b]) = path.at((p.dot(a) - start) * scale);
        at + n * p.dot(u) + b * p.dot(v)
    })
}

impl TypedOp for SplineDeformerOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let what = "Spline Deformer";
        let keep = |_: CurveKind| true;
        let Some(f) = followed(ctx, self.curve_item, self.index, keep, what)? else {
            return Ok(ctx.input.clone());
        };
        along(
            ctx,
            &f.path,
            &f.fixed,
            self.axis,
            self.start,
            self.scale,
            self.strength,
            "Spline Deformer",
        )
    }
}

pub(crate) fn fields() -> Vec<Field> {
    vec![
        Field::new("curveItem", "Curve Item", FieldKind::Item),
        count("index", "Curve Index", 0, 100_000),
        choice("axis", "Axis", &["X", "Y", "Z"]),
        distance("start", "Start"),
        Field::new("scale", "Length Scale", FieldKind::Percent),
        strength(),
    ]
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(
        Typed::<SplineDeformerOp>::new(
            SPLINE_DEFORMER_ID,
            "Spline Deformer",
            FOLDER,
            true,
            fields(),
        ),
    )])
}
