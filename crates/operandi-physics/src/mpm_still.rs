//! Grid nodes against surface colliders that stand still through a frame
//! (stage 8, `mpm_world.rs`): a triangle mesh's contact test is a search
//! of its triangles, and a node meets it again every substep at the same
//! place, so its answer is kept for the frame. A narrow mesh glass made
//! the material two to three times slower without it.
//!
//! Each kept answer is worked out the first time a node asks, exactly as
//! without the store, so results don't change; only the searches go.
//!
//! Points ask too: whether one may have ended up behind such a surface.
//! The node nearest a point keeps its signed distance from the surface;
//! a point near a node that far in front of it can't be behind it, so
//! only the points in a thin shell along the surface search for it.

use std::sync::OnceLock;

use parry3d::math::Vector;

use super::MpmCollider;
use crate::results::FrameState;

/// The most lattice nodes the store keeps answers for (each answer takes
/// about 24 bytes a collider); past that every node asks again.
const MAX_STILL_NODES: usize = 4 * 1024 * 1024;

/// A node's contact with one collider: its outward normal and its signed
/// distance from the surface, or `None` when the node is clear of it.
pub(super) type NodeContact = Option<(Vector, f32)>;

/// The answers of a frame, one slot per still surface collider.
pub(super) struct StillContacts {
    /// Each collider's slot, when it is a still surface.
    slot_of: Vec<Option<usize>>,
    slots: usize,
    dims: [usize; 3],
    answers: Vec<OnceLock<NodeContact>>,
    /// Each node's signed distance from each still surface (positive in
    /// front, infinite when further than the search went).
    clearance: Vec<OnceLock<f32>>,
}

impl StillContacts {
    /// For the colliders as they stand at `before` and `now`, on a lattice
    /// of `dims` nodes. `None` when no surface collider stands still or
    /// the lattice is too big to keep.
    pub fn new(
        colliders: &[MpmCollider],
        (before, now): (&FrameState, &FrameState),
        dims: [usize; 3],
    ) -> Option<StillContacts> {
        let mut slots = 0;
        let slot_of: Vec<Option<usize>> = colliders
            .iter()
            .map(|c| {
                let b = now.body(c.body)?;
                let a = before.body(c.body).unwrap_or(b);
                let still = c.thin && a.pose == b.pose && b.velocity.angular == [0.0; 3];
                still.then(|| {
                    slots += 1;
                    slots - 1
                })
            })
            .collect();
        let nodes = dims.iter().try_fold(1usize, |acc, &n| acc.checked_mul(n))?;
        let count = nodes.checked_mul(slots)?;
        if slots == 0 || count > MAX_STILL_NODES {
            return None;
        }
        Some(StillContacts {
            slot_of,
            slots,
            dims,
            answers: (0..count).map(|_| OnceLock::new()).collect(),
            clearance: (0..count).map(|_| OnceLock::new()).collect(),
        })
    }

    fn index(&self, collider: usize, node: [usize; 3]) -> Option<usize> {
        let slot = (*self.slot_of.get(collider)?)?;
        let [nx, ny, nz] = self.dims;
        if node[0] >= nx || node[1] >= ny || node[2] >= nz {
            return None;
        }
        Some(((node[2] * ny + node[1]) * nx + node[0]) * self.slots + slot)
    }

    /// Collider `collider`'s signed distance at lattice node `node`, from
    /// `find` the first time and kept after; `None` when the collider
    /// isn't kept here.
    pub fn clearance(
        &self,
        collider: usize,
        node: [usize; 3],
        find: impl FnOnce() -> f32,
    ) -> Option<f32> {
        let index = self.index(collider, node)?;
        Some(*self.clearance[index].get_or_init(find))
    }

    /// Collider `collider`'s contact with lattice node `node`, from
    /// `find` the first time and kept after; `None` when the collider
    /// isn't kept here.
    pub fn get(
        &self,
        collider: usize,
        node: [usize; 3],
        find: impl FnOnce() -> NodeContact,
    ) -> Option<NodeContact> {
        let index = self.index(collider, node)?;
        Some(*self.answers[index].get_or_init(find))
    }
}
