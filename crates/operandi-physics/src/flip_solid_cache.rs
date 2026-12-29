//! Bodies that stand still give the liquid the same solid voxels and the
//! same distances to their surfaces every step. Under pouring syrup a
//! plate and a stack of pancakes took over a third of each step to work
//! them out again: the voxels inside each body, and every grid point near
//! one projected onto its surface (`flip_level.rs` `node_distances`).
//!
//! While no body moves, this keeps both for the whole domain (or, in a
//! big domain, a region well past the step's box, `FlipRun::cut_to`) and
//! cuts each later box out of them; a box that reaches past the region
//! (the liquid spread) gets a new region. Which grid points count as
//! near a body still comes from the box's own solid voxels, as before, so
//! a box gets the numbers it would have worked out itself, to rounding (a
//! point's place is reckoned from the region's corner, not the box's).
//! Once a body moves (or has any velocity), every step works them out
//! anew, as before.

use std::sync::{Arc, Mutex};

use crate::MAX_FLIP_VOXELS;
use crate::flip_level::{NodeDistance, node_distances, node_distances_by};
use crate::flip_seed::PlacedCollider;
use crate::particle_world::blend;
use crate::results::FrameState;
use crate::smoke_advect::Dims;
use crate::smoke_window::Window;
use crate::smoke_world::{SmokeCollider, Solids, mark_solids};

/// A domain of at most this many voxels is kept whole: worked out once
/// for a scene whose bodies never move. (Pouring syrup grows its box
/// every step, and regions around it were worked out again and again.)
/// About 25 bytes a voxel, so 100 MB at most.
/// The tests' small domains take regions too.
const WHOLE_DOMAIN: usize = if cfg!(test) { 4096 } else { 1 << 22 };
/// In a bigger domain, the voxels a region reaches past the box each way,
/// at least, and as a share of the box's longest side.
const REGION_MARGIN: usize = if cfg!(test) { 2 } else { 16 };
const REGION_SHARE: usize = 2;

/// The solid voxels and grid point distances of one domain, while its
/// bodies stand where they stood.
pub(crate) struct Still {
    /// Which bodies, and where: every collider's body and pose.
    key: Key,
    /// The domain, and the region of it kept.
    domain: Dims,
    region: Window,
    /// The region's grid.
    d: Dims,
    solids: Solids,
    nodes: Vec<NodeDistance>,
}

/// Each collider's body id and pose (translation, then rotation), as bit
/// patterns.
type Key = Vec<(u64, [u32; 7])>;

/// The last [`Still`], shared by the steps of a world.
#[derive(Default)]
pub(crate) struct SolidCache(Mutex<Kept>);

#[derive(Default)]
struct Kept {
    still: Option<Arc<Still>>,
    /// Whether the last step's bodies stood still: what
    /// [`SolidCache::kept`] goes by for the rest of that step.
    live: bool,
}

/// The bodies' key, or `None` while any of them moves: at the two frames
/// a step lies between, every collider's body stands at the same pose
/// with no velocity. Taken from the frames and not from the step's blended
/// pose, which rounds a little differently from one `t` to the next
/// (slerp) and so never matched.
fn key_of(at: &At) -> Option<Key> {
    let still = |v: [f32; 3]| v == [0.0; 3];
    at.colliders
        .iter()
        .filter_map(|c| {
            let now = at.now.body(c.body)?;
            Some((c, now, at.before.body(c.body).unwrap_or(now)))
        })
        .map(|(c, now, before)| {
            let moving = before.pose != now.pose
                || !still(now.velocity.linear)
                || !still(now.velocity.angular);
            if moving {
                return None;
            }
            let pose = blend(now, now, 0.0) * c.offset;
            let (t, q) = (pose.translation, pose.rotation);
            let bits = [t.x, t.y, t.z, q.x, q.y, q.z, q.w].map(f32::to_bits);
            Some((c.body.0, bits))
        })
        .collect()
}

/// Where a step stands: its bodies between two frames, `t` of the way.
pub(crate) struct At<'a> {
    pub colliders: &'a [SmokeCollider],
    pub before: &'a FrameState,
    pub now: &'a FrameState,
    pub t: f32,
}

/// The region of `domain` to keep for box `window`: the whole domain when
/// it is small enough, otherwise the box and a margin; `None` when that
/// is bigger than a liquid's grid may be.
fn region_around(domain: &Dims, window: &Window) -> Option<Window> {
    let whole = Window::whole(domain);
    if whole.cells() <= WHOLE_DOMAIN {
        return Some(whole);
    }
    let longest = window.n.into_iter().max().unwrap_or(0);
    let grow = REGION_MARGIN.max(longest / REGION_SHARE);
    let hi = [0, 1, 2].map(|a| window.lo[a] + window.n[a]);
    let region = Window::around(domain, window.lo, hi, grow);
    (region.cells() as u64 <= MAX_FLIP_VOXELS).then_some(region)
}

/// Whether box `inner` lies inside box `outer` (both in the domain).
fn inside(inner: &Window, outer: &Window) -> bool {
    (0..3)
        .all(|a| inner.lo[a] >= outer.lo[a] && inner.lo[a] + inner.n[a] <= outer.lo[a] + outer.n[a])
}

impl SolidCache {
    /// The still solids and distances around box `window` of `domain` for
    /// bodies `placed` at `at`: kept from an earlier step when nothing
    /// moved since and the box lies in the kept region, worked out for a
    /// region around the box otherwise; `None` while any body moves, or
    /// when the region would be bigger than a liquid's grid may be.
    pub fn still(
        &self,
        domain: &Dims,
        window: &Window,
        placed: &[PlacedCollider],
        at: &At,
    ) -> Option<Arc<Still>> {
        let mut kept = self.0.lock().ok()?;
        kept.live = false;
        let key = key_of(at)?;
        if let Some(still) = kept.still.clone()
            && still.key == key
            && still.holds(domain, window)
        {
            kept.live = true;
            return Some(still);
        }
        let region = region_around(domain, window)?;
        let d = region.dims(domain);
        let mut solids = Solids {
            solid: vec![false; d.cells()],
            velocity: vec![[0.0; 3]; d.cells()],
            matter: Vec::new(),
        };
        mark_solids(at.colliders, &d, at.before, at.now, at.t, &mut solids);
        let nodes = node_distances(&d, &solids.solid, placed);
        let still = Arc::new(Still {
            key,
            domain: *domain,
            region,
            d,
            solids,
            nodes,
        });
        *kept = Kept {
            still: Some(Arc::clone(&still)),
            live: true,
        };
        Some(still)
    }

    /// What the step's [`SolidCache::still`] left for box `window` of
    /// `domain`, for the rest of that step; `None` when its bodies moved.
    pub fn kept(&self, domain: &Dims, window: &Window) -> Option<Arc<Still>> {
        let kept = self.0.lock().ok()?;
        let still = kept
            .still
            .as_ref()
            .filter(|s| kept.live && s.holds(domain, window));
        still.map(Arc::clone)
    }
}

impl Still {
    fn holds(&self, domain: &Dims, window: &Window) -> bool {
        self.domain == *domain && inside(window, &self.region)
    }

    /// Where box `window` starts in the region.
    fn offset(&self, window: &Window) -> [usize; 3] {
        [0, 1, 2].map(|a| window.lo[a] - self.region.lo[a])
    }

    /// The solid voxels of box `window` of the domain.
    pub fn solids(&self, window: &Window) -> Solids {
        let (lo, n) = (self.offset(window), window.n);
        let cells = n[0] * n[1] * n[2];
        let mut solid = Vec::with_capacity(cells);
        let mut velocity = Vec::with_capacity(cells);
        for k in 0..n[2] {
            for j in 0..n[1] {
                let from = self.d.cell(lo[0], lo[1] + j, lo[2] + k);
                solid.extend_from_slice(&self.solids.solid[from..from + n[0]]);
                velocity.extend_from_slice(&self.solids.velocity[from..from + n[0]]);
            }
        }
        Solids {
            solid,
            velocity,
            matter: Vec::new(),
        }
    }

    /// The grid point distances of box `window` (whose grid is `b`), with
    /// `solid` its solid voxels.
    pub fn nodes(&self, b: &Dims, window: &Window, solid: &[bool]) -> Vec<NodeDistance> {
        let lo = self.offset(window);
        let nn = self.d.n.map(|v| v + 1);
        node_distances_by(b, solid, true, |ijk| {
            let [i, j, k] = [0, 1, 2].map(|a| ijk[a] + lo[a]);
            self.nodes[i + nn[0] * (j + nn[1] * k)]
        })
    }
}
