//! Transform Effector (`deform.transform.item`, Operandi's own id): moves,
//! turns and scales the points by how far its effector item has moved
//! from its rest pose (MFP-07, DVM-03; meshop_effector.rs). Turning and
//! scaling pivot at the effector. An effector at rest changes nothing.
//!
//! Version 2: the effector item is the input. Version 1 steps had their
//! own Center, Position, Rotation and Scale numbers (MOQ-68); they open
//! with an effector item placed to give the same result ([`from_v1`]).
use crate::meshop_deformer_common::{FOLDER, deform, strength};
use crate::meshop_types::{OpContext, OpDef, Typed, TypedOp};
use crate::meshops::meshop_effector::{Placement, old_number, without};
use crate::{Mesh, Result};
use glam::{DMat4, DQuat, DVec3, EulerRot};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const TRANSFORM_EFFECTOR_ID: &str = "deform.transform.item";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
// Older steps may lack Strength: it starts at 100%.
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct TransformEffectorOp {
    pub strength: f64,
}
impl Default for TransformEffectorOp {
    fn default() -> Self {
        Self { strength: 1. }
    }
}
impl TypedOp for TransformEffectorOp {
    const VERSION: u32 = 2;
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let frame = ctx
            .effector
            .ok_or("The Transform Effector needs its effector")?;
        let delta = frame.delta();
        if !delta.is_finite() {
            return Err("The effector's rest pose squashes it flat".into());
        }
        deform(ctx, self.strength, |p| delta.transform_point3(p))
    }
}

/// The old saved names of a version 1 step's own placement.
const V1_KEYS: [&str; 12] = [
    "centerX", "centerY", "centerZ", "posX", "posY", "posZ", "rotX", "rotY", "rotZ", "sclX",
    "sclY", "sclZ",
];

/// A version 1 step: scale first, then turn (X, then Y, then Z), all
/// about its Center, then move by Position. As an effector: resting at
/// the Center, placed at Center + Position with that turn and scale.
pub(crate) fn from_v1(v: &serde_json::Value) -> Result<(Placement, serde_json::Value)> {
    let n = |k: &str, d: f64| old_number(v, k, d);
    let c = DVec3::new(n("centerX", 0.)?, n("centerY", 0.)?, n("centerZ", 0.)?);
    let m = DVec3::new(n("posX", 0.)?, n("posY", 0.)?, n("posZ", 0.)?);
    let turn = DQuat::from_euler(
        EulerRot::ZYX,
        n("rotZ", 0.)?,
        n("rotY", 0.)?,
        n("rotX", 0.)?,
    );
    let scale = DVec3::new(n("sclX", 1.)?, n("sclY", 1.)?, n("sclZ", 1.)?);
    let rest = DMat4::from_translation(c);
    let now = DMat4::from_scale_rotation_translation(scale, turn, c + m);
    Ok((Placement::new(rest, now), without(v, &V1_KEYS)))
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(
        Typed::<TransformEffectorOp>::new(
            TRANSFORM_EFFECTOR_ID,
            "Transform Effector",
            FOLDER,
            true,
            vec![strength()],
        ),
    )])
}
