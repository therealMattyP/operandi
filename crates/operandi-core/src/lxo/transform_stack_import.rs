//! LXO transform stacks into an item's `TransformStack` (#1074, ITS-61, lane D).
//!
//! A file lists an item's transform items in order (ordinal 0 = applied
//! first, so bottom of our top-to-bottom list). The core Position, Rotation
//! and Scale are the primaries (ITS-03); a further item of one of those
//! kinds is an added entry. Zero, pivot and shear items are not entries yet
//! (pivot stage): the callers keep composing or noting them as before.
//!
//! Type words (research note LXO-STACK-Q1): `none` is a user-added entry,
//! `core` the item's own Position / Rotation / Scale, `21` a Zero item,
//! `piv` / `sys` pivots and `inv` their inverse. Only `none` is an entry
//! here; the rest are read as before.

use glam::DVec3;

use crate::scene_items::transform_stack::{StackEntry, StackKind, StackSlot, TransformStack};

/// The `type` word of an entry the user added (answered, LXO-STACK-Q1).
pub(super) const ADDED_TYPE: &str = "none";

/// One transform item of a stack, in file terms.
pub(super) struct FileEntry {
    pub kind: StackKind,
    pub name: String,
    /// The `type` channel word, if the file has one.
    pub type_word: Option<String>,
    pub value: DVec3,
}

impl FileEntry {
    fn is_added(&self) -> bool {
        self.type_word.as_deref() == Some(ADDED_TYPE)
    }
}

/// The stack for entries given bottom first (ordinal order), or `None` when
/// the file adds nothing to the plain Position / Rotation / Scale. `core`
/// marks the entry that stands for each primary.
pub(super) fn build(entries: &[(FileEntry, bool)]) -> Option<TransformStack> {
    if !entries.iter().any(|(e, core)| !core && e.is_added()) {
        return None;
    }
    let mut bottom_first: Vec<StackSlot> = Vec::new();
    let mut next_id = 0;
    let mut seen = [false; 3];
    for (entry, core) in entries {
        let index = StackKind::ALL.iter().position(|k| *k == entry.kind)?;
        if *core && !seen[index] {
            seen[index] = true;
            bottom_first.push(StackSlot::Primary(entry.kind));
        } else if entry.is_added() {
            bottom_first.push(StackSlot::Extra(StackEntry {
                id: next_id,
                kind: entry.kind,
                name: entry.name.clone(),
                value: entry.value,
            }));
            next_id += 1;
        }
    }
    // A primary the file lacks still has to be in the list (ITS-32): put it
    // where the plain order (Scale, Rotation, Position, bottom first) wants.
    for kind in [StackKind::Scale, StackKind::Rotation, StackKind::Position] {
        if bottom_first.contains(&StackSlot::Primary(kind)) {
            continue;
        }
        let rank = |k: StackKind| match k {
            StackKind::Scale => 0,
            StackKind::Rotation => 1,
            StackKind::Position => 2,
        };
        let at = bottom_first
            .iter()
            .rposition(|s| matches!(s, StackSlot::Primary(k) if rank(*k) < rank(kind)))
            .map_or(0, |i| i + 1);
        bottom_first.insert(at, StackSlot::Primary(kind));
    }
    bottom_first.reverse();
    Some(TransformStack {
        slots: bottom_first,
        next_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: StackKind, word: &str, v: f64) -> FileEntry {
        FileEntry {
            kind,
            name: format!("{kind:?}"),
            type_word: Some(word.into()),
            value: DVec3::splat(v),
        }
    }

    #[test]
    fn a_plain_core_stack_needs_no_stack() {
        let e = vec![
            (entry(StackKind::Scale, "core", 1.), true),
            (entry(StackKind::Rotation, "core", 0.), true),
            (entry(StackKind::Position, "core", 0.), true),
        ];
        assert!(build(&e).is_none());
    }

    #[test]
    fn an_added_position_sits_above_the_core_scale_when_it_comes_after_it() {
        let e = vec![
            (entry(StackKind::Scale, "core", 1.), true),
            (entry(StackKind::Position, ADDED_TYPE, 5.), false),
            (entry(StackKind::Rotation, "core", 0.), true),
            (entry(StackKind::Position, "core", 0.), true),
        ];
        let s = build(&e).unwrap();
        assert_eq!(s.slots.len(), 4);
        assert_eq!(s.slots[0], StackSlot::Primary(StackKind::Position));
        assert_eq!(s.slots[1], StackSlot::Primary(StackKind::Rotation));
        assert!(matches!(&s.slots[2], StackSlot::Extra(x) if x.value == DVec3::splat(5.)));
        assert_eq!(s.slots[3], StackSlot::Primary(StackKind::Scale));
    }

    #[test]
    fn a_missing_primary_is_filled_in() {
        let e = vec![
            (entry(StackKind::Position, "core", 0.), true),
            (entry(StackKind::Position, ADDED_TYPE, 2.), false),
        ];
        let s = build(&e).unwrap();
        for k in StackKind::ALL {
            assert!(s.slots.contains(&StackSlot::Primary(k)));
        }
    }
}
