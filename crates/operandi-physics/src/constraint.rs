//! Constraints between bodies (stage 2): fixed (glue), ball, hinge,
//! slider, spring and custom (six-axis) joints, with limits, motors and a break force.
//!
//! Plain data like the rest of the setup. Each solver builds them its own
//! way (Rapier's impulse joints, AVBD's joint rows in `avbd_joints.rs`),
//! and both pass the same tests (`constraint_tests.rs`).
//!
//! A joint has one frame, given in world space at the start frame: both
//! bodies keep it where it was relative to themselves. A hinge turns about
//! the frame's X axis and a slider slides along it, so the frame's
//! rotation says which way. Angles, slides, limits and motors measure body
//! A against body B (or the world), so a body jointed to the world turns
//! and slides the way the frame's axis points. Every name here is provisional until the
//! Dynamics behaviour spec lands (PHYS-Q11).

use serde::{Deserialize, Serialize};

use crate::error::{PhysicsError, Result};
use crate::joint_axes::JointAxes;
use crate::setup::{BodyId, Pose, Vec3};

/// A constraint's identity: core derives it from the constraint item and
/// keeps it stable. Constraints are always processed in ascending order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ConstraintId(pub u64);

/// A motor on a hinge or slider: it drives the joint at `velocity` (rad/s
/// for a hinge, m/s for a slider, body A against body B about or along
/// the frame's X axis) with at most `max_force` (N·m for a hinge, N for a
/// slider).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motor {
    pub velocity: f32,
    pub max_force: f32,
}

/// What a constraint holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
#[non_exhaustive]
pub enum ConstraintKind {
    /// Holds the bodies together as they were: glue.
    Fixed,
    /// A breakable bond between two pieces of a shattered object (stage
    /// 8b). On the Rapier solver, dynamic bodies joined by bonds move as
    /// one rigid compound, and a hit whose force reaches a bond's break
    /// force breaks it there and splits the compound
    /// (`rapier_bonds.rs`); only the break force counts. Elsewhere (a bond
    /// to a static or kinematic body or the world, or on AVBD) it is a
    /// fixed joint.
    Bond,
    /// Holds the frame's origin together; the bodies turn freely about it.
    Ball,
    /// Turns about the frame's X axis only. `limits` are the lowest and
    /// highest angle of A against B in radians, 0 as it starts.
    Hinge {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limits: Option<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        motor: Option<Motor>,
    },
    /// Slides along the frame's X axis only, without turning. `limits` are
    /// how far A is from where it started against B, in metres.
    Slider {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limits: Option<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        motor: Option<Motor>,
    },
    /// A spring between the frame's origin (on A) and `anchor_b` (on B,
    /// world space at the start frame). It pulls them towards
    /// `rest_length` metres apart with `stiffness` N/m, and `damping`
    /// N·s/m slows the stretching. Nothing else is held.
    Spring {
        anchor_b: Vec3,
        rest_length: f32,
        stiffness: f32,
        damping: f32,
    },
    /// Each of the six axes set on its own (joint_axes.rs): free, locked
    /// or limited, with an optional motor or spring.
    Custom { axes: JointAxes },
}

impl ConstraintKind {
    /// The limits and motor of a hinge or slider.
    pub fn limits_and_motor(&self) -> (Option<[f32; 2]>, Option<Motor>) {
        match *self {
            ConstraintKind::Hinge { limits, motor } | ConstraintKind::Slider { limits, motor } => {
                (limits, motor)
            }
            _ => (None, None),
        }
    }
}

/// One constraint (one constraint item).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConstraintDesc {
    pub id: ConstraintId,
    pub body_a: BodyId,
    /// The second body; `None` holds body A to the world.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_b: Option<BodyId>,
    /// The joint's frame in world space at the start frame.
    pub frame: Pose,
    pub kind: ConstraintKind,
    /// Above this force (N) the constraint breaks for good.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub break_force: Option<f32>,
    /// Above this torque (N·m) the constraint breaks for good.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub break_torque: Option<f32>,
    /// Whether the two bodies still collide with each other.
    #[serde(default)]
    pub collide_connected: bool,
    /// Its motion follows another joint's by a factor (joint_couple.rs):
    /// gears, racks, pulleys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<crate::joint_couple::Follow>,
}

impl ConstraintDesc {
    /// Whether the joint can break at all.
    pub fn breakable(&self) -> bool {
        self.break_force.is_some() || self.break_torque.is_some()
    }

    /// The force and torque past which it breaks (infinite when not set).
    pub fn break_limits(&self) -> (f32, f32) {
        (
            self.break_force.unwrap_or(f32::INFINITY),
            self.break_torque.unwrap_or(f32::INFINITY),
        )
    }

    /// Whether this constraint keeps `a` and `b` from colliding.
    pub fn keeps_apart(&self, a: BodyId, b: BodyId) -> bool {
        !self.collide_connected
            && self.body_b.is_some_and(|other| {
                (self.body_a == a && other == b) || (self.body_a == b && other == a)
            })
    }
}

fn invalid<T>(message: String) -> Result<T> {
    Err(PhysicsError::InvalidSetup(message))
}

fn finite(values: &[f32]) -> bool {
    values.iter().all(|v| v.is_finite())
}

/// Checks one constraint; `body_ok` says whether a body is in the setup.
pub(crate) fn validate_constraint(
    c: &ConstraintDesc,
    body_ok: impl Fn(BodyId) -> bool,
    pose_ok: impl Fn(&Pose) -> bool,
) -> Result<()> {
    let id = c.id.0;
    if !body_ok(c.body_a) || c.body_b.is_some_and(|b| !body_ok(b)) {
        return invalid(format!("constraint {id} names a missing body"));
    }
    if c.body_b == Some(c.body_a) {
        return invalid(format!("constraint {id} joins a body to itself"));
    }
    if !pose_ok(&c.frame) {
        return invalid(format!("constraint {id} has a bad frame"));
    }
    let positive = |v: Option<f32>| v.is_none_or(|v| v.is_finite() && v > 0.0);
    if !positive(c.break_force) || !positive(c.break_torque) {
        return invalid(format!(
            "constraint {id} needs a break force and torque above zero"
        ));
    }
    let (limits, motor) = c.kind.limits_and_motor();
    if let Some([lo, hi]) = limits
        && !(finite(&[lo, hi]) && lo <= hi)
    {
        return invalid(format!(
            "constraint {id} has its lower limit above its upper"
        ));
    }
    if let Some(m) = motor
        && !(finite(&[m.velocity, m.max_force]) && m.max_force >= 0.0)
    {
        return invalid(format!("constraint {id} has a bad motor"));
    }
    if let ConstraintKind::Spring {
        anchor_b,
        rest_length,
        stiffness,
        damping,
    } = c.kind
    {
        let numbers = [rest_length, stiffness, damping];
        if !finite(&anchor_b) || !finite(&numbers) || numbers.iter().any(|&n| n < 0.0) {
            return invalid(format!("constraint {id} has a bad spring"));
        }
    }
    if let ConstraintKind::Custom { axes } = &c.kind
        && let Some((k, problem)) =
            (axes.iter().enumerate()).find_map(|(k, a)| a.problem().map(|p| (k, p)))
    {
        return invalid(format!("constraint {id}: axis {k} {problem}"));
    }
    Ok(())
}

/// A constraint's settings at every frame of the range, when they are
/// animated: from `first_frame` on, the last held. Each entry keeps the
/// constraint's own type; only its numbers and modes change, and whether
/// it acts (constraint_drive.rs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConstraintTrack {
    pub constraint: ConstraintId,
    pub first_frame: i32,
    pub kinds: Vec<ConstraintKind>,
    /// Whether it acts at each frame; empty while it always does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enabled: Vec<bool>,
}

impl ConstraintTrack {
    /// Its settings at `frame`, held at either end, and whether it acts.
    pub fn at(&self, frame: i32) -> (ConstraintKind, bool) {
        let pick = |len: usize| {
            let i = i64::from(frame) - i64::from(self.first_frame);
            i.clamp(0, len.saturating_sub(1) as i64) as usize
        };
        let kind = self.kinds[pick(self.kinds.len())].clone();
        let enabled = self.enabled.is_empty() || self.enabled[pick(self.enabled.len())];
        (kind, enabled)
    }
}

/// Every track names a constraint (not a bond) once and keeps its type,
/// and every setting it gives is one the constraint could have.
pub(crate) fn validate_constraint_tracks(
    tracks: &[ConstraintTrack],
    constraints: &[ConstraintDesc],
) -> Result<()> {
    for (n, track) in tracks.iter().enumerate() {
        let id = track.constraint.0;
        let Some(c) = constraints.iter().find(|c| c.id == track.constraint) else {
            return invalid(format!("a constraint track names missing constraint {id}"));
        };
        if c.kind == ConstraintKind::Bond {
            return invalid(format!("constraint {id} is a bond and can't change"));
        }
        if tracks[..n].iter().any(|t| t.constraint == track.constraint) {
            return invalid(format!("constraint {id} has two tracks"));
        }
        if track.kinds.is_empty() {
            return invalid(format!("the track of constraint {id} is empty"));
        }
        for kind in &track.kinds {
            if std::mem::discriminant(kind) != std::mem::discriminant(&c.kind) {
                return invalid(format!("the track of constraint {id} changes its type"));
            }
            let at = ConstraintDesc {
                kind: kind.clone(),
                ..c.clone()
            };
            validate_constraint(&at, |_| true, |_| true)?;
        }
    }
    Ok(())
}

/// Pairs of bodies whose bounding boxes (grown by `tolerance` metres)
/// touch: the pairs Glue joins with fixed constraints. Each box is
/// `(id, min, max)` in world space; pairs come lower id first, sorted.
///
/// Ported from aisPhysics (`constraints.py`, `neighbor_pairs`) under the
/// MIT licence; its notice is in LICENSES/MIT-aisPhysics.txt.
pub fn touching_pairs(boxes: &[(BodyId, Vec3, Vec3)], tolerance: f32) -> Vec<[BodyId; 2]> {
    let mut sorted: Vec<&(BodyId, Vec3, Vec3)> = boxes.iter().collect();
    sorted.sort_by_key(|b| b.0);
    let mut pairs = Vec::new();
    for (i, (a, lo_a, hi_a)) in sorted.iter().map(|b| (b.0, b.1, b.2)).enumerate() {
        for (b, lo_b, hi_b) in sorted[i + 1..].iter().map(|b| (b.0, b.1, b.2)) {
            let meet = (0..3).all(|k| {
                lo_a[k] - tolerance <= hi_b[k] + tolerance
                    && lo_b[k] - tolerance <= hi_a[k] + tolerance
            });
            if meet && a != b {
                pairs.push([a, b]);
            }
        }
    }
    pairs
}
