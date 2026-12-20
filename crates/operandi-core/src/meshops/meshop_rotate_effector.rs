//! Rotation Effector (`deform.rotate.item`, Operandi's own id): turns the
//! points by how far its effector item has turned from its rest pose,
//! about the effector's position (MFP-08, DVM-03; meshop_effector.rs).
//! Moving or scaling the effector alone changes nothing.
//!
//! Version 2: the effector item is the input. Version 1 steps had their
//! own Angle, Center and Axis (MOQ-68); they open with an effector item
//! placed to give the same result ([`from_v1`]).
use crate::meshop_deformer_common::{FOLDER, axis_of, deform, strength};
use crate::meshop_types::{OpContext, OpDef, Typed, TypedOp};
use crate::meshops::meshop_effector::{Placement, old_number, without};
use crate::{Mesh, Result};
use glam::{DMat4, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const ROTATE_EFFECTOR_ID: &str = "deform.rotate.item";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
// Older steps may lack Strength: it starts at 100%.
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct RotateEffectorOp {
    pub strength: f64,
}
impl Default for RotateEffectorOp {
    fn default() -> Self {
        Self { strength: 1. }
    }
}
impl TypedOp for RotateEffectorOp {
    const VERSION: u32 = 2;
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let frame = ctx
            .effector
            .ok_or("The Rotation Effector needs its effector")?;
        let (c, turn) = (frame.position(), frame.turn());
        if !c.is_finite() || !turn.is_finite() {
            return Err("The effector's placement can't be read".into());
        }
        deform(ctx, self.strength, |p| c + turn * (p - c))
    }
}

/// A version 1 step: Angle (default 90°) about a line through its Center
/// along its Axis (default Y). As an effector: resting at the Center,
/// turned by Angle about that axis.
pub(crate) fn from_v1(v: &serde_json::Value) -> Result<(Placement, serde_json::Value)> {
    let n = |k: &str, d: f64| old_number(v, k, d);
    let c = DVec3::new(n("centerX", 0.)?, n("centerY", 0.)?, n("centerZ", 0.)?);
    let axis = axis_of(n("axis", 1.)? as u32, "Rotation Effector")?;
    let turn = DQuat::from_axis_angle(axis, n("angle", 90f64.to_radians())?);
    let rest = DMat4::from_translation(c);
    let now = DMat4::from_rotation_translation(turn, c);
    let old = ["angle", "centerX", "centerY", "centerZ", "axis"];
    Ok((Placement::new(rest, now), without(v, &old)))
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(
        Typed::<RotateEffectorOp>::new(
            ROTATE_EFFECTOR_ID,
            // MFP-08: the reference's name (was "Rotate Effector").
            "Rotation Effector",
            FOLDER,
            true,
            vec![strength()],
        ),
    )])
}
