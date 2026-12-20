//! Bend as a Mesh Stack deformer (`deform.bend.item`, Operandi's own id),
//! DI-10: curls the points into an arc. Its effector item is the bend's
//! base (DVM-02, MFP-05, EFX-05): its position is where the bend starts
//! and its rotation turns the bend's frame; its scale changes nothing.
//!
//! EFX-10/11 (measured): the Axis is the direction the mesh runs along,
//! and a positive Angle curls it towards the next axis round, X to +Y,
//! Y to +Z, Z to +X (a negative Angle the other way). From the effector
//! along the Axis the mesh follows a circular arc of radius
//! Length ÷ Angle (Use Length on) or Radius (Use Length off), for the arc
//! length Angle × radius; the rest of the mesh beyond carries on straight
//! in the bent direction. With Angle at 0° nothing changes.
//!
//! Provisional (EFX-Q2): points behind the effector's origin along the
//! Axis don't move (measured only for points below a raised effector).
//! While Use Length is on, Radius is greyed and unused.
//!
//! Version 3: the effector item replaces the Center rows; older steps open
//! with an effector item at their Center ([`from_v2`]). Steps saved before
//! EFX-10 curled the other way round (an Axis up Y towards +X): they now
//! curl the measured way.
use crate::mesh_stack_builtin::{check, choice, distance};
use crate::meshop_deformer_common::{FOLDER, axis_of, deform, strength};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::meshops::meshop_effector::Placement;
use crate::{Mesh, Result};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const BEND_ID: &str = "deform.bend.item";
/// Version 3: driven by an effector item (version 2 had Center rows).
pub const BEND_VERSION: u32 = 3;

/// Shorter lengths and radii than this count as none.
const MIN_LENGTH: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct BendOp {
    /// The direction the bend runs along, in the effector's space: 0 X,
    /// 1 Y, 2 Z.
    pub axis: u32,
    /// Radians.
    pub angle: f64,
    pub use_length: bool,
    pub length: f64,
    pub radius: f64,
    pub strength: f64,
}
impl Default for BendOp {
    fn default() -> Self {
        Self {
            axis: 1,
            angle: 0.,
            use_length: true,
            length: 1.,
            radius: 1.,
            strength: 1.,
        }
    }
}

/// Version 1 and 2 values, before the effector item: with a Center.
#[derive(Deserialize)]
#[serde(from = "BendSaved")]
struct BendV2 {
    /// The direction the bend runs along: 0 X, 1 Y, 2 Z.
    axis: u32,
    /// Radians.
    angle: f64,
    use_length: bool,
    length: f64,
    radius: f64,
    center_x: f64,
    center_y: f64,
    center_z: f64,
    strength: f64,
}
impl Default for BendV2 {
    fn default() -> Self {
        Self {
            axis: 1,
            angle: 0.,
            use_length: true,
            length: 1.,
            radius: 1.,
            center_x: 0.,
            center_y: 0.,
            center_z: 0.,
            strength: 1.,
        }
    }
}

/// Bend values as saved: this version's, or version 1's.
#[derive(Deserialize)]
#[serde(untagged)]
enum BendSaved {
    Now(BendNow),
    V1(BendV1),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct BendNow {
    axis: u32,
    angle: f64,
    use_length: bool,
    length: f64,
    radius: f64,
    center_x: f64,
    center_y: f64,
    center_z: f64,
    strength: f64,
}
/// Version 1: a Spine vector and the axis the bend turned around.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct BendV1 {
    angle: f64,
    center_x: f64,
    center_y: f64,
    center_z: f64,
    spine_x: f64,
    spine_y: f64,
    spine_z: f64,
    #[allow(dead_code)]
    axis: u32,
    #[allow(dead_code)]
    both_sides: bool,
    strength: f64,
}
impl From<BendSaved> for BendV2 {
    fn from(saved: BendSaved) -> Self {
        match saved {
            BendSaved::Now(n) => Self {
                axis: n.axis,
                angle: n.angle,
                use_length: n.use_length,
                length: n.length,
                radius: n.radius,
                center_x: n.center_x,
                center_y: n.center_y,
                center_z: n.center_z,
                strength: n.strength,
            },
            // Provisional: the Spine's longest direction becomes the Axis
            // and its length the Length. The old turn axis and Both Sides
            // have no row now, so the lean may change.
            BendSaved::V1(v) => {
                let spine = DVec3::new(v.spine_x, v.spine_y, v.spine_z);
                let a = spine.abs();
                let axis = if a.x >= a.y && a.x >= a.z {
                    0
                } else if a.y >= a.z {
                    1
                } else {
                    2
                };
                Self {
                    axis,
                    angle: v.angle,
                    length: if spine.length() > MIN_LENGTH {
                        spine.length()
                    } else {
                        1.
                    },
                    center_x: v.center_x,
                    center_y: v.center_y,
                    center_z: v.center_z,
                    strength: v.strength,
                    ..Self::default()
                }
            }
        }
    }
}

impl TypedOp for BendOp {
    const VERSION: u32 = BEND_VERSION;
    fn field_unavailable(key: &str, values: &serde_json::Value) -> Option<String> {
        (key == "radius" && values["useLength"].as_bool().unwrap_or(true))
            .then(|| "Radius follows Length while Use Length is on".into())
    }
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let along = axis_of(self.axis, "Bend")?;
        crate::mesh_stack_builtin::finite(&[self.angle, self.length, self.radius], "Bend values")?;
        let range = if self.use_length {
            self.length
        } else {
            self.radius * self.angle.abs()
        };
        if self.use_length && self.length <= MIN_LENGTH {
            return Err("Bend Length must be more than 0".into());
        }
        if !self.use_length && self.radius <= MIN_LENGTH {
            return Err("Bend Radius must be more than 0".into());
        }
        if self.angle.abs() < 1e-12 || range <= MIN_LENGTH {
            return Ok(ctx.input.clone());
        }
        let frame = ctx.effector.ok_or("The Bend needs its effector")?;
        let (turn, at) = frame.pose();
        if !turn.is_finite() || !at.is_finite() {
            return Err("The effector's placement can't be read".into());
        }
        // EFX-10: X curls to +Y, Y to +Z, Z to +X; a negative Angle the
        // other way.
        let toward = axis_of((self.axis + 1) % 3, "Bend")? * self.angle.signum();
        let arc = BendArc {
            along,
            toward,
            radius: range / self.angle.abs(),
            length: range,
        };
        let back = turn.inverse();
        deform(ctx, self.strength, |p| {
            at + turn * arc.place(back * (p - at))
        })
    }
}

/// A bend in the effector's own space (EFX-11): the mesh runs along
/// `along` and curls towards `toward` on a circle of `radius`, for
/// `length` along the Axis.
struct BendArc {
    along: DVec3,
    toward: DVec3,
    radius: f64,
    length: f64,
}
impl BendArc {
    /// Where point `p` goes.
    fn place(&self, p: DVec3) -> DVec3 {
        let u = p.dot(self.along);
        if u <= 0. {
            // EFX-Q2: behind the effector nothing moves.
            return p;
        }
        let w = p.dot(self.toward);
        let across = p - self.along * u - self.toward * w;
        let phi = u.min(self.length) / self.radius;
        let (s, c) = phi.sin_cos();
        let spine = self.along * (self.radius * s) + self.toward * (self.radius * (1. - c));
        // Inward (towards the circle's centre) and along the bent spine.
        let inward = self.toward * c - self.along * s;
        let tangent = self.along * c + self.toward * s;
        across + spine + inward * w + tangent * (u - self.length).max(0.)
    }
}

/// A version 1 or 2 step: its own values without the Center, and an
/// effector resting at the Center, unturned.
pub(crate) fn from_v2(v: &serde_json::Value) -> Result<(Placement, serde_json::Value)> {
    let old: BendV2 = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
    let at = DMat4::from_translation(DVec3::new(old.center_x, old.center_y, old.center_z));
    let now = BendOp {
        axis: old.axis,
        angle: old.angle,
        use_length: old.use_length,
        length: old.length,
        radius: old.radius,
        strength: old.strength,
    };
    let values = serde_json::to_value(now).map_err(|e| e.to_string())?;
    Ok((Placement::new(at, at), values))
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(Typed::<BendOp>::new(
        BEND_ID,
        "Bend",
        FOLDER,
        false,
        vec![
            choice("axis", "Axis", &["X", "Y", "Z"]),
            Field::new("angle", "Angle", FieldKind::Angle),
            check("useLength", "Use Length"),
            distance("length", "Length"),
            distance("radius", "Radius"),
            strength(),
        ],
    ))])
}
