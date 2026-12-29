//! More substeps for a frame in which a small body moves fast near
//! something it could hit, on the AVBD solver.
//!
//! AVBD finds its contacts at the start of each substep and solves them
//! linearised about where the bodies were then. A body that moves or turns
//! by more than its own thickness within one substep can be past a thin
//! wall before the next look. A pebble that lands on a corner does that:
//! the landing rightly sets it spinning fast, the next substep turns it
//! further than the contact rows can follow, and a mesh wall is one
//! triangle thick. A 1.2 cm stone dropped at 1.6 m/s onto a floor of mesh
//! strips fell through at 4 substeps a frame and stayed on it from 8.
//!
//! So each frame, every awake dynamic body that would move more than its
//! own thickness ([`MAX_SHARE`]) in one substep, and whose path over the
//! frame comes near another body's collider, asks for more substeps: the
//! frame's count doubles until that body moves less, up to
//! [`MAX_FACTOR`]. A body far from everything (a stone in free fall) asks
//! for nothing, so a falling scene costs no more.
//!
//! A body that moves more than [`FAST_SHARE`] times its thickness in a
//! substep asks for nothing either: that is a bullet, and the speculative
//! contacts and the stop before the solve (`avbd_restitution`) catch it.
//! They are tuned at the scene's substeps, and more substeps made them
//! worse (a 1 cm ball at 40 m/s ended 2.4 mm inside the wall it hit, a
//! hull at 1000 m/s went through a mesh sheet; both the same at 32
//! substeps without this file).

use parry3d::bounding_volume::{Aabb, BoundingVolume};

/// A body may move this share of its own thickness in one substep.
pub(crate) const MAX_SHARE: f32 = 1.0;
/// A body moving more than this many times its thickness in one substep
/// is left to the fast-body handling.
pub(crate) const FAST_SHARE: f32 = 10.0;
/// At most this many times the scene's substeps in one frame.
pub(crate) const MAX_FACTOR: u32 = 8;
/// And at most this many substeps in one frame in all. A scene that
/// already runs this many asks for no more: at 64 substeps the factor
/// made 512, and a hull stopped from 60 m/s on a mesh sheet came 7 cm
/// back off it, while at 64 it rests.
pub(crate) const MAX_SUBSTEPS: u32 = 64;

/// A collider as the frame's substep count sees it.
pub(crate) struct Traveller {
    pub body: u32,
    /// Its bounding box where the frame starts.
    pub start: Aabb,
    /// How far its body's fastest point may go in the frame, metres.
    pub travel: f32,
    /// Its body's thickness (thinnest extent), metres, if the body is
    /// awake and dynamic; `None` for one that doesn't ask.
    pub thin: Option<f32>,
}

/// How many times the scene's `substeps` this frame needs: a power of
/// two from 1 to [`MAX_FACTOR`], cut so the frame has no more than
/// [`MAX_SUBSTEPS`] (or the scene's own count, if that is more).
pub(crate) fn substep_factor(colliders: &[Traveller], substeps: u32) -> u32 {
    let wanted = |c: &Traveller| -> f32 {
        let Some(thin) = c.thin.filter(|&thin| thin > 0.0) else {
            return 1.0;
        };
        let share = c.travel / (substeps as f32 * thin);
        if share > FAST_SHARE {
            return 1.0;
        }
        share / MAX_SHARE
    };
    let swept: Vec<Aabb> = colliders
        .iter()
        .map(|c| c.start.loosened(c.travel))
        .collect();
    let mut order: Vec<usize> = (0..colliders.len())
        .filter(|&i| wanted(&colliders[i]) > 1.0)
        .collect();
    // The fastest first: once one is found near something, slower ones
    // can't ask for more.
    order.sort_by(|&a, &b| wanted(&colliders[b]).total_cmp(&wanted(&colliders[a])));
    for i in order {
        let near = (0..colliders.len())
            .any(|j| colliders[j].body != colliders[i].body && swept[i].intersects(&swept[j]));
        if near {
            let factor = wanted(&colliders[i]).ceil() as u32;
            let room = (MAX_SUBSTEPS / substeps.max(1)).max(1);
            return factor.next_power_of_two().min(MAX_FACTOR).min(room);
        }
    }
    1
}
