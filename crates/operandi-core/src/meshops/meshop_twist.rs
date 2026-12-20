//! Twist as a Mesh Stack deformer (`deform.twist.item`, Operandi's own
//! id), DI-08/09: turns the points about a line through the Center along
//! the Axis. Twist Per Unit turns them more the further along the axis
//! they are; Taper Per Unit widens or narrows them along it; Spiral Amount
//! turns them more the further they are from the axis (the old Vortex
//! deformer, now part of Twist). With every value at its default a new
//! Twist changes nothing.
//!
//! Provisional (DI-Q1, the curve shapes): at a distance h along the axis
//! from the Center and d from the axis, a point turns by
//! `Twist Per Unit · h + Spiral Amount · d / Spiral Radius` (the spiral
//! term times `exp(-|h| / Spiral Radius)` with Spiral Decay on), and its
//! distance from the axis is scaled by `max(0, 1 + Taper Per Unit · h)`.
//! Points behind the effector turn and taper the other way.
//!
//! Version 3: its effector item is the twist's base (DVM-02, MFP-05): the
//! line runs through the effector's position along the Axis turned by the
//! effector; the effector's scale changes nothing. Older steps open with an
//! effector item at their Center ([`from_v2`]).
use crate::mesh_stack_builtin::{check, choice, distance};
use crate::meshop_deformer_common::{FOLDER, axis_of, deform, strength};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::meshops::meshop_effector::Placement;
use crate::{Mesh, Result};
use glam::{DMat4, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const TWIST_ID: &str = "deform.twist.item";
/// Version 3: driven by an effector item (version 2 had Center rows,
/// version 1 Angle and Length).
pub const TWIST_VERSION: u32 = 3;
/// The version whose values [`from_vortex`] makes.
pub const TWIST_CENTER_VERSION: u32 = 2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct TwistOp {
    /// 0 X, 1 Y, 2 Z, in the effector's space.
    pub axis: u32,
    /// Radians per metre along the axis.
    pub twist_per_unit: f64,
    /// Fraction of the radius per metre along the axis.
    pub taper_per_unit: f64,
    /// Radians at Spiral Radius from the axis.
    pub spiral_amount: f64,
    pub spiral_radius: f64,
    pub spiral_decay: bool,
    pub strength: f64,
}
impl Default for TwistOp {
    fn default() -> Self {
        let v = TwistV2::default();
        Self {
            axis: v.axis,
            twist_per_unit: v.twist_per_unit,
            taper_per_unit: v.taper_per_unit,
            spiral_amount: v.spiral_amount,
            spiral_radius: v.spiral_radius,
            spiral_decay: v.spiral_decay,
            strength: v.strength,
        }
    }
}

/// Version 1 and 2 values, before the effector item: with a Center.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "TwistSaved")]
struct TwistV2 {
    /// 0 X, 1 Y, 2 Z.
    axis: u32,
    /// Radians per metre along the axis.
    twist_per_unit: f64,
    /// Fraction of the radius per metre along the axis.
    taper_per_unit: f64,
    /// Radians at Spiral Radius from the axis.
    spiral_amount: f64,
    spiral_radius: f64,
    spiral_decay: bool,
    center_x: f64,
    center_y: f64,
    center_z: f64,
    strength: f64,
}
impl Default for TwistV2 {
    fn default() -> Self {
        Self {
            axis: 1,
            twist_per_unit: 0.,
            taper_per_unit: 0.,
            spiral_amount: 0.,
            spiral_radius: 1.,
            spiral_decay: false,
            center_x: 0.,
            center_y: 0.,
            center_z: 0.,
            strength: 1.,
        }
    }
}

/// Twist values as saved: this version's, or version 1's.
#[derive(Deserialize)]
#[serde(untagged)]
enum TwistSaved {
    Now(TwistNow),
    V1(TwistV1),
}
/// [`TwistOp`]'s own saved form.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct TwistNow {
    axis: u32,
    twist_per_unit: f64,
    taper_per_unit: f64,
    spiral_amount: f64,
    spiral_radius: f64,
    spiral_decay: bool,
    center_x: f64,
    center_y: f64,
    center_z: f64,
    strength: f64,
}
/// Version 1: the full Angle reached at Length along the axis.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct TwistV1 {
    angle: f64,
    center_x: f64,
    center_y: f64,
    center_z: f64,
    axis: u32,
    length: f64,
    strength: f64,
}
impl From<TwistSaved> for TwistV2 {
    fn from(saved: TwistSaved) -> Self {
        match saved {
            TwistSaved::Now(n) => Self {
                axis: n.axis,
                twist_per_unit: n.twist_per_unit,
                taper_per_unit: n.taper_per_unit,
                spiral_amount: n.spiral_amount,
                spiral_radius: n.spiral_radius,
                spiral_decay: n.spiral_decay,
                center_x: n.center_x,
                center_y: n.center_y,
                center_z: n.center_z,
                strength: n.strength,
            },
            // Provisional: the same turn per metre. Version 1 stopped
            // turning beyond Length and behind the Center; this keeps on.
            TwistSaved::V1(v) => Self {
                axis: v.axis,
                twist_per_unit: if v.length.abs() > MIN_LENGTH {
                    v.angle / v.length
                } else {
                    0.
                },
                center_x: v.center_x,
                center_y: v.center_y,
                center_z: v.center_z,
                strength: v.strength,
                ..Self::default()
            },
        }
    }
}

/// Shorter lengths and radii than this count as none.
const MIN_LENGTH: f64 = 1e-9;

/// An old Vortex step's values (Angle, Center, Axis, Radius, Strength) as
/// Twist's (DI-08, provisional): its turn becomes the Spiral Amount at
/// Radius. Vortex turned points near the axis most; the spiral turns
/// points further out more, so the look changes.
pub(crate) fn from_vortex(values: &serde_json::Value) -> serde_json::Value {
    let num = |k: &str, d: f64| values.get(k).and_then(|v| v.as_f64()).unwrap_or(d);
    let twist = TwistV2 {
        axis: num("axis", 1.) as u32,
        spiral_amount: num("angle", 90f64.to_radians()),
        spiral_radius: num("radius", 1.),
        center_x: num("centerX", 0.),
        center_y: num("centerY", 0.),
        center_z: num("centerZ", 0.),
        strength: num("strength", 1.),
        ..TwistV2::default()
    };
    serde_json::to_value(twist).unwrap_or(serde_json::Value::Null)
}

impl TwistOp {
    /// Where `p` goes (see the module notes).
    fn place(&self, axis: DVec3, c: DVec3, p: DVec3) -> DVec3 {
        let rel = p - c;
        let h = rel.dot(axis);
        let radial = rel - axis * h;
        let d = radial.length();
        let mut turn = self.twist_per_unit * h;
        if self.spiral_amount != 0. {
            let decay = if self.spiral_decay {
                (-h.abs() / self.spiral_radius).exp()
            } else {
                1.
            };
            turn += self.spiral_amount * d / self.spiral_radius * decay;
        }
        let scale = (1. + self.taper_per_unit * h).max(0.);
        c + axis * h + DQuat::from_axis_angle(axis, turn) * (radial * scale)
    }
}

impl TypedOp for TwistOp {
    const VERSION: u32 = TWIST_VERSION;
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let axis = axis_of(self.axis, "Twist")?;
        crate::mesh_stack_builtin::finite(
            &[
                self.twist_per_unit,
                self.taper_per_unit,
                self.spiral_amount,
                self.spiral_radius,
            ],
            "Twist values",
        )?;
        if self.spiral_radius <= MIN_LENGTH {
            return Err("Twist Spiral Radius must be more than 0".into());
        }
        let frame = ctx.effector.ok_or("The Twist needs its effector")?;
        let (turn, c) = frame.pose();
        if !turn.is_finite() || !c.is_finite() {
            return Err("The effector's placement can't be read".into());
        }
        deform(ctx, self.strength, |p| self.place(turn * axis, c, p))
    }
}

/// A version 1 or 2 step: its own values without the Center, and an
/// effector resting at the Center, unturned.
pub(crate) fn from_v2(v: &serde_json::Value) -> Result<(Placement, serde_json::Value)> {
    let old: TwistV2 = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
    let at = DMat4::from_translation(DVec3::new(old.center_x, old.center_y, old.center_z));
    let now = TwistOp {
        axis: old.axis,
        twist_per_unit: old.twist_per_unit,
        taper_per_unit: old.taper_per_unit,
        spiral_amount: old.spiral_amount,
        spiral_radius: old.spiral_radius,
        spiral_decay: old.spiral_decay,
        strength: old.strength,
    };
    let values = serde_json::to_value(now).map_err(|e| e.to_string())?;
    Ok((Placement::new(at, at), values))
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(Typed::<TwistOp>::new(
        TWIST_ID,
        "Twist",
        FOLDER,
        false,
        vec![
            choice("axis", "Axis", &["X", "Y", "Z"]),
            Field::new("twistPerUnit", "Twist Per Unit", FieldKind::Angle),
            Field::new("taperPerUnit", "Taper Per Unit", FieldKind::Percent),
            Field::new("spiralAmount", "Spiral Amount", FieldKind::Angle),
            distance("spiralRadius", "Spiral Radius"),
            check("spiralDecay", "Spiral Decay"),
            strength(),
        ],
    ))])
}
