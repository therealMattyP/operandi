//! Values a mesh op carries from one frame to the next, kept as a
//! snapshot per op and frame: the bookkeeping behind the Python Mesh Op's
//! `state` (meshop_python_history.rs), with no Python in it, so any
//! scripted op can keep state the same way.
//!
//! The rules:
//!
//! - Snapshots belong to an op ([`OpKey`]: its item and its id in that
//!   item's stack) and a frame (a tick).
//! - Frame F starts from the snapshot frame F-1 left, when there is one
//!   and it was made with the same fingerprint; otherwise it starts over
//!   (the caller's `reset`). Playing from the start builds the state up,
//!   and going back to a frame inside what was played is exact.
//! - A changed fingerprint (code, settings, topology: whatever the state
//!   was built from) drops every snapshot of that op.
//! - Snapshots share a memory budget; past it the least recently used
//!   go, but the one just kept always stays.
//!
//! The payload `T` is the engine's own (Python keeps live objects, so
//! nothing is converted between frames); the engine also says how big
//! each one is. In memory only: nothing here is saved with the scene.
use std::collections::{BTreeMap, HashMap};

/// An op: its item and its id in that item's stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OpKey {
    pub item: u64,
    pub op: u64,
}

/// One run's place: which op, this frame and the one before (ticks), and
/// the fingerprint of everything the state is built from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameSlot {
    pub key: OpKey,
    pub frame: i64,
    pub prev: i64,
    pub fingerprint: u64,
}

impl FrameSlot {
    /// The slot as JSON, the way it travels to a script engine.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "item": self.key.item,
            "op": self.key.op,
            "frame": self.frame,
            "prev": self.prev,
            "fingerprint": format!("{:016x}", self.fingerprint),
        })
    }
    /// The slot [`FrameSlot::to_json`] wrote, or `None`.
    pub fn from_json(v: &serde_json::Value) -> Option<Self> {
        Some(Self {
            key: OpKey {
                item: v["item"].as_u64()?,
                op: v["op"].as_u64()?,
            },
            frame: v["frame"].as_i64()?,
            prev: v["prev"].as_i64()?,
            fingerprint: u64::from_str_radix(v["fingerprint"].as_str()?, 16).ok()?,
        })
    }
}

struct Kept<T> {
    value: T,
    bytes: usize,
    /// When it was last kept or read, for the budget.
    used: u64,
}

/// The snapshots of every op, within a memory budget.
pub struct FrameStore<T> {
    budget: usize,
    bytes: usize,
    clock: u64,
    fingerprints: HashMap<OpKey, u64>,
    kept: HashMap<(OpKey, i64), Kept<T>>,
    /// `used` → slot, oldest first.
    order: BTreeMap<u64, (OpKey, i64)>,
}

impl<T> FrameStore<T> {
    /// An empty store keeping at most about `budget` bytes.
    pub fn new(budget: usize) -> Self {
        Self {
            budget,
            bytes: 0,
            clock: 0,
            fingerprints: HashMap::new(),
            kept: HashMap::new(),
            order: BTreeMap::new(),
        }
    }

    /// Where frame `slot.frame` starts: the snapshot the frame before
    /// left, or `None` to start over (the fingerprint changed, or the
    /// frame before wasn't kept). A changed fingerprint drops the op's
    /// snapshots.
    pub fn start(&mut self, slot: &FrameSlot) -> Option<&T> {
        if self.fingerprints.get(&slot.key) != Some(&slot.fingerprint) {
            self.drop_op(slot.key);
            self.fingerprints.insert(slot.key, slot.fingerprint);
            return None;
        }
        let at = (slot.key, slot.prev);
        self.clock += 1;
        let clock = self.clock;
        let kept = self.kept.get_mut(&at)?;
        self.order.remove(&kept.used);
        kept.used = clock;
        self.order.insert(clock, at);
        Some(&kept.value)
    }

    /// Keeps `value` (about `bytes` big) as frame `slot.frame`'s snapshot,
    /// then drops the least recently used ones past the budget.
    pub fn keep(&mut self, slot: &FrameSlot, value: T, bytes: usize) {
        if self.fingerprints.get(&slot.key) != Some(&slot.fingerprint) {
            self.drop_op(slot.key);
            self.fingerprints.insert(slot.key, slot.fingerprint);
        }
        let at = (slot.key, slot.frame);
        self.remove(at);
        self.clock += 1;
        self.kept.insert(
            at,
            Kept {
                value,
                bytes,
                used: self.clock,
            },
        );
        self.order.insert(self.clock, at);
        self.bytes += bytes;
        while self.bytes > self.budget && self.kept.len() > 1 {
            let Some((_, oldest)) = self.order.pop_first() else {
                break;
            };
            if let Some(k) = self.kept.remove(&oldest) {
                self.bytes -= k.bytes;
            }
        }
    }

    fn remove(&mut self, at: (OpKey, i64)) {
        if let Some(k) = self.kept.remove(&at) {
            self.order.remove(&k.used);
            self.bytes -= k.bytes;
        }
    }

    /// Forgets every snapshot of `key`.
    pub fn drop_op(&mut self, key: OpKey) {
        let frames: Vec<(OpKey, i64)> = self.kept.keys().filter(|k| k.0 == key).copied().collect();
        for at in frames {
            self.remove(at);
        }
    }

    /// Whether frame `frame` of `key` has a snapshot.
    pub fn has(&self, key: OpKey, frame: i64) -> bool {
        self.kept.contains_key(&(key, frame))
    }

    /// (snapshots, bytes) kept now.
    pub fn stats(&self) -> (usize, usize) {
        (self.kept.len(), self.bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(frame: i64, fingerprint: u64) -> FrameSlot {
        FrameSlot {
            key: OpKey { item: 1, op: 2 },
            frame,
            prev: frame - 1,
            fingerprint,
        }
    }

    #[test]
    fn a_frame_starts_from_the_one_before_with_the_same_fingerprint() {
        let mut s = FrameStore::new(1000);
        assert_eq!(s.start(&slot(0, 7)), None);
        s.keep(&slot(0, 7), 10, 1);
        assert_eq!(s.start(&slot(1, 7)), Some(&10));
        s.keep(&slot(1, 7), 11, 1);
        // Back inside what was played: exact; a jump: start over.
        assert_eq!(s.start(&slot(1, 7)), Some(&10));
        assert_eq!(s.start(&slot(5, 7)), None);
        // Another op is apart.
        let other = FrameSlot {
            key: OpKey { item: 1, op: 3 },
            ..slot(1, 7)
        };
        assert_eq!(s.start(&other), None);
        assert!(s.has(OpKey { item: 1, op: 2 }, 1));
    }

    #[test]
    fn a_changed_fingerprint_drops_the_ops_snapshots() {
        let mut s = FrameStore::new(1000);
        s.start(&slot(0, 7));
        s.keep(&slot(0, 7), 10, 1);
        s.keep(&slot(1, 7), 11, 1);
        assert_eq!(s.start(&slot(2, 8)), None);
        assert_eq!(s.stats(), (0, 0));
        assert_eq!(s.start(&slot(1, 7)), None);
    }

    #[test]
    fn past_the_budget_the_least_recently_used_go_but_the_newest_stays() {
        let mut s = FrameStore::new(30);
        s.start(&slot(0, 7));
        for f in 0..5 {
            s.keep(&slot(f, 7), f, 10);
        }
        assert_eq!(s.stats(), (3, 30));
        assert!(!s.has(OpKey { item: 1, op: 2 }, 1) && s.has(OpKey { item: 1, op: 2 }, 4));
        // Reading one makes it recent.
        assert_eq!(s.start(&slot(3, 7)), Some(&2));
        s.keep(&slot(9, 7), 9, 10);
        assert!(s.has(OpKey { item: 1, op: 2 }, 2) && !s.has(OpKey { item: 1, op: 2 }, 3));
        // One bigger than the budget is still kept, alone.
        s.keep(&slot(10, 7), 10, 100);
        assert_eq!(s.stats(), (1, 100));
    }

    #[test]
    fn a_slot_travels_as_json() {
        let a = slot(4, u64::MAX - 3);
        assert_eq!(FrameSlot::from_json(&a.to_json()), Some(a));
    }
}
