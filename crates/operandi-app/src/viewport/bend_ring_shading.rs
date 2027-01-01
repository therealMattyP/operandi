//! DForm shades the mesh where its current ring acts: strongest level with
//! the ring, fading out at the rings beside it (Jason, 2026-12-30). It uses
//! the falloff shading's colors and its switch, View > Show Falloffs, and
//! gives way to a real falloff's own shading.
use super::*;
use crate::gpu_scene::FalloffTint;
use operandi_core::bend_ring_reach::RingReachKey;

/// The last shading, with what it was worked out from.
#[derive(Default)]
pub(crate) struct RingReachMemo(std::cell::RefCell<Option<(RingReachKey, FalloffTint)>>);
impl RingReachMemo {
    /// Lets go of the mesh the shading was worked out from.
    pub fn release(&self) {
        self.0.take();
    }
}

impl Operandi {
    /// The current ring's reach as surface shading; `None` when DForm isn't
    /// live or the shading is off.
    pub(super) fn ring_reach_tint(&self) -> Option<FalloffTint> {
        let memo = &self.ring_reach_memo.0;
        let key = (self.show_falloffs.then(|| self.editor.ring_reach_key()))
            .flatten()
            .filter(|key| key.points() <= falloff_weights::FALLOFF_TINT_POINTS);
        let Some(key) = key else {
            self.ring_reach_memo.release();
            return None;
        };
        if let Some((from, shown)) = &*memo.borrow()
            && *from == key
        {
            return Some(shown.clone());
        }
        let shown = FalloffTint {
            item: key.item(),
            weights: self.editor.ring_reach(&key).into(),
        };
        *memo.borrow_mut() = Some((key, shown.clone()));
        Some(shown)
    }
}
