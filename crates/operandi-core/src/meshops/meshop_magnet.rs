//! Magnet as a Mesh Stack deformer (`deform.magnet.item`, Operandi's own
//! id): the points within Range of where its effector item rests follow
//! the effector's movement from rest, fully at the rest position and
//! fading smoothly to nothing at Range, as Soft Move does (MFP-05: "pulls
//! points within a range towards the effector's movement"). An effector
//! still at rest changes nothing.
//!
//! Provisional (MOQ-68, EFI-Q6): the fade is (1 - (d / Range)²)²; the
//! points follow the effector's whole change (move, turn and scale, about
//! the effector) scaled by the fade. The reference's Repulsive, Shape,
//! Axis and Solid Core rows aren't built yet.
//!
//! Version 2: the effector item replaces the Center and Offset rows, and
//! Radius is called Range. Version 1 steps open with an effector item
//! resting at their Center and moved by their Offset ([`from_v1`]).
use crate::mesh_stack_builtin::distance;
use crate::meshop_deformer_common::{FOLDER, deform, strength};
use crate::meshop_types::{OpContext, OpDef, Typed, TypedOp};
use crate::meshops::meshop_effector::{Placement, old_number, without};
use crate::{Mesh, Result};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const MAGNET_ID: &str = "deform.magnet.item";

/// Shorter ranges than this count as none.
const MIN_RANGE: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct MagnetOp {
    /// How far from the effector's rest position points follow it.
    pub range: f64,
    pub strength: f64,
}
impl Default for MagnetOp {
    fn default() -> Self {
        Self {
            range: 1.,
            strength: 1.,
        }
    }
}
/// Full at the centre, nothing at `radius` and beyond.
fn magnet_weight(d: f64, radius: f64) -> f64 {
    let t = (d / radius).clamp(0., 1.);
    (1. - t * t).powi(2)
}
impl TypedOp for MagnetOp {
    const VERSION: u32 = 2;
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        crate::mesh_stack_builtin::finite(&[self.range], "Magnet values")?;
        if self.range <= MIN_RANGE {
            return Err("Magnet Range must be more than 0".into());
        }
        let frame = ctx.effector.ok_or("The Magnet needs its effector")?;
        let delta = frame.delta();
        let c = frame.rest.w_axis.truncate();
        if !delta.is_finite() || !c.is_finite() {
            return Err("The effector's placement can't be read".into());
        }
        deform(ctx, self.strength, |p| {
            p + (delta.transform_point3(p) - p) * magnet_weight(p.distance(c), self.range)
        })
    }
}

/// A version 1 step: Offset (default 0.5 m up) for the points near its
/// Center within Radius. As an effector: resting at the Center, moved by
/// the Offset.
pub(crate) fn from_v1(v: &serde_json::Value) -> Result<(Placement, serde_json::Value)> {
    let n = |k: &str, d: f64| old_number(v, k, d);
    let c = DVec3::new(n("centerX", 0.)?, n("centerY", 0.)?, n("centerZ", 0.)?);
    let offset = DVec3::new(n("offsetX", 0.)?, n("offsetY", 0.5)?, n("offsetZ", 0.)?);
    let range = n("radius", 1.)?;
    let old = [
        "centerX", "centerY", "centerZ", "offsetX", "offsetY", "offsetZ", "radius",
    ];
    let mut values = without(v, &old);
    if let Some(map) = values.as_object_mut() {
        map.insert("range".into(), range.into());
    }
    let rest = DMat4::from_translation(c);
    let now = DMat4::from_translation(c + offset);
    Ok((Placement::new(rest, now), values))
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(Typed::<MagnetOp>::new(
        MAGNET_ID,
        "Magnet",
        FOLDER,
        true,
        vec![distance("range", "Range"), strength()],
    ))])
}
