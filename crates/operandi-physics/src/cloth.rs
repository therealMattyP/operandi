//! Cloth (stage 6, deformables): plain-data descriptions of cloth pieces
//! and the per-frame state that comes back.
//!
//! A cloth is a triangle mesh whose points move: its edges resist
//! stretching, the pairs of points across each inner edge resist bending,
//! pinned points follow their frame (the item's animation), and the rest
//! fall, flutter in forces and the air, collide with the rigid bodies
//! (and, with `push_bodies`, push them back) and, when asked, with itself.
//! A closed cloth can hold a pressure (a balloon or a soft cushion).
//!
//! The same model makes ropes and soft bodies: a rope is a chain of
//! two-point lines (stretch along it, bend at each point between two
//! lines), and a soft body is a closed cloth that also keeps its shape
//! (shape matching: Müller, Heidelberger, Teschner and Gross 2005), with
//! pressure for its volume.
//!
//! The model is XPBD in the "small steps" form (many substeps, one
//! projection each), ported from aisPhysics (`cloth.py`, XPBDCloth and its
//! long-range attachments, strain limit, pressure, aerodynamics and
//! self-collision) under the MIT licence; its copyright and permission
//! notice is in LICENSES/MIT-aisPhysics.txt. Names and defaults are
//! provisional (PHYS-Q15 on the core side).

use serde::{Deserialize, Serialize};

use crate::error::{PhysicsError, Result};
use crate::setup::{BodyId, Pose, Vec3};
use crate::values::Values;

/// A cloth's identity: core derives it from the item, in the same number
/// space as bodies, particle systems and forces (a force's body list can
/// name it).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct ClothId(pub u64);

/// Points of a cloth held to a body (cloth_attach.rs): each keeps its
/// place on the body, and on a dynamic body the pull goes both ways.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClothAttachment {
    pub body: BodyId,
    pub points: Vec<u32>,
}

/// One piece of cloth.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClothDesc {
    pub id: ClothId,
    /// The points in world space at the start frame: also the rest shape
    /// (edge and bend lengths are measured here).
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    /// Rope segments: they resist stretching, and each point joining two
    /// of them resists bending. A cloth may have triangles, lines or both.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<[u32; 2]>,
    /// Points that follow their frame instead of the simulation, in
    /// ascending order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned: Vec<u32>,
    /// The frame pinned points ride on: its pose at the start frame, and
    /// per whole frame from `track_first_frame` when it moves.
    pub frame: Pose,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub track: Vec<Pose>,
    #[serde(default)]
    pub track_first_frame: i32,
    /// kg per square metre of cloth.
    pub mass_per_area: f32,
    /// kg per metre of rope (the lines).
    #[serde(default = "default_mass_per_length")]
    pub mass_per_length: f32,
    /// How much of the way back to its rest shape (turned and moved to
    /// where it is now) the cloth goes each frame, 0 to 1: a soft body
    /// keeps its shape; 0 is off.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub shape_stiffness: f32,
    /// How far an edge gives under a newton, m/N (0: it doesn't stretch).
    pub stretch_compliance: f32,
    /// The same across inner edges (0: it doesn't bend).
    pub bend_compliance: f32,
    /// No edge grows past this share of its rest length (0.1: +10 %);
    /// `None` for no limit.
    #[serde(default)]
    pub strain_limit: Option<f32>,
    /// Points never get further from their nearest pin than along the
    /// cloth (long-range attachments): a hanging cloth doesn't sag long.
    #[serde(default)]
    pub tethers: bool,
    /// A closed cloth keeps this many times its start volume (1: as it
    /// is, above 1 inflates); `None` for no pressure.
    #[serde(default)]
    pub pressure: Option<f32>,
    /// Air drag on each triangle across it (lift, flutter) and along it,
    /// per square metre (N·s/m³).
    pub drag_normal: f32,
    pub drag_tangent: f32,
    /// Velocity lost per second to damping (0 to keep it all).
    pub damping: f32,
    pub gravity_scale: f32,
    /// Collide with the rigid bodies, keeping this far from them, metres.
    pub collide: bool,
    pub thickness: f32,
    pub friction: f32,
    /// Points keep `thickness` apart from points they don't share an
    /// edge with.
    #[serde(default)]
    pub self_collide: bool,
    /// The cloth pushes the dynamic bodies it touches back
    /// (`cloth_couple.rs`): a sheet that falls on a box nudges it, a soft
    /// body knocks others over. Off: the bodies don't feel the cloth.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub push_bodies: bool,
    /// The cloth meets other cloths that meet cloths (`cloth_cloth.rs`):
    /// a sheet lies on a hammock, two soft balls bounce apart. `None`
    /// follows `push_bodies`, as it did before this had its own switch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meet_cloths: Option<bool>,
    /// Points held to bodies (cloth_attach.rs). Left out while empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<ClothAttachment>,
    /// Small steps per frame (each one projection).
    pub substeps: u32,
    /// How the springs are solved each substep: XPBD projections (the
    /// default) or Vertex Block Descent (`cloth_vbd.rs`).
    #[serde(default, skip_serializing_if = "ClothSolver::is_default")]
    pub solver: ClothSolver,
    /// Simulation values every point starts with (values.rs); the rest
    /// start at their defaults. A point whose `remove` is above 0.5 is
    /// burnt away: the triangles and lines on it go, and it stays where
    /// it was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<(String, f32)>,
    /// What the lines do as strands: hair, fur, cables, grass
    /// (`strands.rs`). Left out when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strands: Option<crate::strands::StrandDesc>,
    /// Pinned points that ride on a surface changing shape
    /// (`cloth_surface.rs`). Left out when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<crate::cloth_surface::SurfaceTrack>,
    /// Solvers that add to this cloth (`cloth_extension.rs`), in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<crate::cloth_extension::ClothExtensionDesc>,
    /// m/s every free point starts with (a thrown soft ball); pinned and
    /// attached points follow their frame or body instead. Left out while
    /// still.
    #[serde(default, skip_serializing_if = "is_still")]
    pub start_velocity: Vec3,
}

fn is_still(v: &Vec3) -> bool {
    *v == [0.0; 3]
}

/// How a cloth's stretch and bend springs are solved each substep.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ClothSolver {
    /// One XPBD projection of each spring (Macklin et al. 2016, "small
    /// steps"): fast, softer as stiffness or resolution goes up.
    #[default]
    Xpbd,
    /// Vertex Block Descent (Chen et al. 2024): `passes` Newton sweeps
    /// over the points minimise the implicit Euler energy; stiff cloth
    /// stays stiff at fewer substeps.
    Vbd { passes: u32 },
}

impl ClothSolver {
    /// VBD with the provisional default number of passes.
    pub const VBD: ClothSolver = ClothSolver::Vbd {
        passes: DEFAULT_VBD_PASSES,
    };

    pub fn is_default(&self) -> bool {
        *self == ClothSolver::Xpbd
    }
}

/// Sweeps per substep for VBD. Provisional: the paper's cloth examples
/// converge visibly within 5-10 at a few substeps a frame.
pub const DEFAULT_VBD_PASSES: u32 = 8;

impl ClothDesc {
    /// Whether the cloth meets other cloths (`meet_cloths`, else
    /// `push_bodies`); it must collide too.
    pub fn meets_cloths(&self) -> bool {
        self.collide && self.meet_cloths.unwrap_or(self.push_bodies)
    }

    /// A cloth of these points and triangles with the provisional defaults
    /// (PHYS-Q15): light cotton, no stretch, soft bending, a little air
    /// drag, colliding with bodies at 1 cm, 20 substeps.
    pub fn new(id: ClothId, points: Vec<Vec3>, triangles: Vec<[u32; 3]>) -> ClothDesc {
        ClothDesc {
            id,
            points,
            triangles,
            lines: Vec::new(),
            pinned: Vec::new(),
            frame: Pose::IDENTITY,
            track: Vec::new(),
            track_first_frame: 0,
            mass_per_area: 0.2,
            mass_per_length: default_mass_per_length(),
            shape_stiffness: 0.0,
            stretch_compliance: 0.0,
            bend_compliance: 0.01,
            strain_limit: None,
            tethers: false,
            pressure: None,
            drag_normal: 0.2,
            drag_tangent: 0.02,
            damping: 0.1,
            gravity_scale: 1.0,
            collide: true,
            thickness: 0.01,
            friction: 0.3,
            self_collide: false,
            push_bodies: false,
            meet_cloths: None,
            attachments: Vec::new(),
            substeps: 20,
            solver: ClothSolver::Xpbd,
            values: Vec::new(),
            strands: None,
            surface: None,
            extensions: Vec::new(),
            start_velocity: [0.0; 3],
        }
    }

    /// Each point's velocity at the start frame: `start_velocity`, but
    /// still where the point is pinned or attached to a body.
    pub(crate) fn start_velocities(&self) -> Vec<Vec3> {
        let mut out = vec![self.start_velocity; self.points.len()];
        if is_still(&self.start_velocity) {
            return out;
        }
        let held = (self.pinned.iter()).chain(self.attachments.iter().flat_map(|a| &a.points));
        for &p in held {
            if let Some(v) = out.get_mut(p as usize) {
                *v = [0.0; 3];
            }
        }
        out
    }
}

/// A thin rope: 50 g a metre.
fn default_mass_per_length() -> f32 {
    0.05
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

/// A cloth at the end of one frame: its whole state (a cached frame is
/// also the cloth's checkpoint).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClothFrame {
    pub cloth: ClothId,
    /// World space, one per point.
    pub positions: Vec<Vec3>,
    pub velocities: Vec<Vec3>,
    /// Each point's simulation values (values.rs). Format 2 of the cache's
    /// cloth chunk; format 1 has none.
    #[serde(default)]
    pub values: Values,
    /// The springs torn so far (`breakStretch`), each as its two points,
    /// lower first, sorted: the triangles and lines on them are out of the
    /// cloth. Format 3 of the cache's cloth chunk; the formats before have
    /// none.
    #[serde(default)]
    pub torn: Vec<[u32; 2]>,
    /// Per point, the turn (a unit quaternion, x y z w) of the rope piece
    /// it keeps as a Cosserat rod (`cloth_rod.rs`), and its spin (rad/s);
    /// empty for a cloth without lines. Format 4 of the cache's cloth
    /// chunk; the formats before have none (the ropes start at rest).
    #[serde(default)]
    pub turns: Vec<[f32; 4]>,
    #[serde(default)]
    pub spins: Vec<Vec3>,
}

impl ClothFrame {
    /// Whether every list has one entry per point.
    pub(crate) fn is_consistent(&self) -> bool {
        let n = self.positions.len();
        let torn = (self.torn.iter()).all(|&[i, j]| i < j && (j as usize) < n);
        let turns = (self.turns.is_empty() || self.turns.len() == n)
            && self.spins.len() == self.turns.len();
        self.velocities.len() == n && self.values.is_consistent(n) && torn && turns
    }

    /// Which points are burnt away (`remove` above 0.5); empty when none.
    pub fn removed(&self) -> Vec<bool> {
        match self.values.get(crate::values::REMOVE) {
            Some(r) if r.iter().any(|&v| v > 0.5) => r.iter().map(|&v| v > 0.5).collect(),
            _ => Vec::new(),
        }
    }
}

/// Things core may not ask for.
const MAX_POINTS: usize = 2_000_000;
const MAX_SUBSTEPS: u32 = 400;

fn bad<T>(message: String) -> Result<T> {
    Err(PhysicsError::InvalidSetup(message))
}

/// Checks a cloth.
/// Every attachment names a body of the setup (`bodies` in order) and
/// points of the cloth, none of them pinned.
pub(crate) fn validate_attachments(c: &ClothDesc, bodies: &[BodyId]) -> Result<()> {
    let id = c.id.0;
    let n = c.points.len();
    let mut seen = std::collections::BTreeSet::new();
    for a in &c.attachments {
        if let Some(p) = a.points.iter().find(|&&p| !seen.insert(p)) {
            return bad(format!("point {p} of cloth {id} is attached twice"));
        }
        if bodies.binary_search(&a.body).is_err() {
            return bad(format!(
                "cloth {id} is attached to missing body {}",
                a.body.0
            ));
        }
        if let Some(p) = a.points.iter().find(|&&p| p as usize >= n) {
            return bad(format!("cloth {id} has no point {p} to attach"));
        }
        if let Some(p) = a.points.iter().find(|p| c.pinned.contains(p)) {
            return bad(format!(
                "point {p} of cloth {id} is both pinned and attached"
            ));
        }
    }
    Ok(())
}

pub(crate) fn validate_cloth(c: &ClothDesc, pose_ok: impl Fn(&Pose) -> bool) -> Result<()> {
    let id = c.id.0;
    let n = c.points.len();
    if !(2..=MAX_POINTS).contains(&n) || (c.triangles.is_empty() && c.lines.is_empty()) {
        return bad(format!("cloth {id} needs at least one triangle or line"));
    }
    if c.lines
        .iter()
        .any(|l| l.iter().any(|&v| v as usize >= n) || l[0] == l[1])
    {
        return bad(format!("cloth {id} has a bad line"));
    }
    if !(c.mass_per_length > 0.0 && c.mass_per_length.is_finite())
        || !(0.0..=1.0).contains(&c.shape_stiffness)
    {
        return bad(format!(
            "cloth {id}: mass per length is above 0, keep shape 0 to 1"
        ));
    }
    if !c.points.iter().flatten().all(|v| v.is_finite()) {
        return bad(format!("cloth {id} has a bad point"));
    }
    if !c.start_velocity.iter().all(|v| v.is_finite()) {
        return bad(format!("cloth {id} has a bad start velocity"));
    }
    if c.triangles
        .iter()
        .any(|t| t.iter().any(|&v| v as usize >= n) || t[0] == t[1] || t[1] == t[2] || t[0] == t[2])
    {
        return bad(format!("cloth {id} has a bad triangle"));
    }
    if c.pinned.windows(2).any(|w| w[0] >= w[1]) || c.pinned.iter().any(|&p| p as usize >= n) {
        return bad(format!(
            "cloth {id}: pinned points must be in order and exist"
        ));
    }
    if !pose_ok(&c.frame) || c.track.iter().any(|p| !pose_ok(p)) {
        return bad(format!("cloth {id} has a bad frame"));
    }
    crate::values::validate_given(&c.values, &format!("cloth {id}"))?;
    if let Some(strands) = &c.strands {
        crate::strands::validate(id, strands)?;
    }
    if let Some(surface) = &c.surface {
        crate::cloth_surface::validate(id, surface, n, &c.pinned)?;
    }
    let numbers = [
        c.mass_per_area,
        c.stretch_compliance,
        c.bend_compliance,
        c.drag_normal,
        c.drag_tangent,
        c.damping,
        c.gravity_scale,
        c.thickness,
        c.friction,
    ];
    if !numbers.iter().all(|v| v.is_finite())
        || c.mass_per_area <= 0.0
        || [
            c.stretch_compliance,
            c.bend_compliance,
            c.drag_normal,
            c.drag_tangent,
            c.damping,
            c.thickness,
            c.friction,
        ]
        .iter()
        .any(|&v| v < 0.0)
    {
        return bad(format!("cloth {id} has a setting out of range"));
    }
    if c.strain_limit.is_some_and(|s| !(s >= 0.0 && s.is_finite()))
        || c.pressure.is_some_and(|p| !(p > 0.0 && p.is_finite()))
    {
        return bad(format!(
            "cloth {id}: strain limit is 0 or more, pressure above 0"
        ));
    }
    if c.substeps == 0 || c.substeps > MAX_SUBSTEPS {
        return bad(format!("cloth {id}: substeps are 1 to {MAX_SUBSTEPS}"));
    }
    Ok(())
}
