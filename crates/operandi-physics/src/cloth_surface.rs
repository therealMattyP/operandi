//! Points of a cloth that ride on a surface that changes shape (a skinned
//! or morphed head the hair grows from, a body a dress is stitched to).
//! The host evaluates the surface each frame and gives each point its
//! place there and how far the surface under it has turned since the
//! first frame; the solver moves the points there through each step and
//! turns held strand roots with it.
use crate::particle_world::blend_poses;
use crate::setup::Pose;
use crate::{PhysicsError, Result};
use rapier3d::math::{Pose as RPose, Rotation};
use serde::{Deserialize, Serialize};

/// Per whole frame from `first_frame`, a pose for each of `points`:
/// where the point is and the surface's turn under it since the first
/// frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SurfaceTrack {
    /// The points that ride on the surface, in order; they must be
    /// pinned.
    pub points: Vec<u32>,
    pub first_frame: i32,
    /// Per frame, one pose per point.
    pub frames: Vec<Vec<Pose>>,
}

impl SurfaceTrack {
    /// Point `points[j]`'s pose `t` through the step into `frame`.
    fn pose(&self, frame: i32, t: f32, j: usize) -> RPose {
        let last = self.frames.len() as i32 - 1;
        let at = |f: i32| self.frames[(f - self.first_frame).clamp(0, last) as usize][j];
        blend_poses(at(frame - 1), at(frame), t)
    }

    /// Moves each riding point of `x` to its place `t` through the step
    /// into `frame`.
    pub(crate) fn place(&self, frame: i32, t: f32, x: &mut [rapier3d::math::Vector]) {
        if self.frames.is_empty() {
            return;
        }
        for (j, &p) in self.points.iter().enumerate() {
            x[p as usize] = self.pose(frame, t, j).translation;
        }
    }

    /// The surface's turn under `point` since the first frame, `t`
    /// through the step into `frame`; `None` when it doesn't ride.
    pub(crate) fn turn(&self, frame: i32, t: f32, point: u32) -> Option<Rotation> {
        if self.frames.is_empty() {
            return None;
        }
        let j = self.points.binary_search(&point).ok()?;
        Some(self.pose(frame, t, j).rotation)
    }
}

/// Checks cloth `id`'s surface track against its `n` points and pinned
/// points.
pub(crate) fn validate(id: u64, s: &SurfaceTrack, n: usize, pinned: &[u32]) -> Result<()> {
    let bad = |why: &str| Err(PhysicsError::InvalidSetup(format!("cloth {id}: {why}")));
    if s.points.windows(2).any(|w| w[0] >= w[1]) || s.points.iter().any(|&p| p as usize >= n) {
        return bad("surface points must be in order and exist");
    }
    if s.points.iter().any(|p| pinned.binary_search(p).is_err()) {
        return bad("surface points must be pinned");
    }
    let finite = |p: &Pose| p.position.iter().chain(&p.rotation).all(|v| v.is_finite());
    if s.frames
        .iter()
        .any(|f| f.len() != s.points.len() || !f.iter().all(finite))
    {
        return bad("each surface frame needs one good pose per point");
    }
    Ok(())
}
