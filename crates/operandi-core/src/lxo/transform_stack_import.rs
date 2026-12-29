//! LXO transform stacks into an item's `TransformStack` (#1074, ITS-61, lane D).
//!
//! A file lists an item's transform items in order (ordinal 0 = applied
//! first, so bottom of our top-to-bottom list). The core Position, Rotation
//! and Scale are the primaries (ITS-03); a further item of one of those
//! kinds is an added entry, and a pivot with its inverse makes the stack's
//! pivot rows (ITS-10, ITS-11). Shear items are not entries yet: the
//! callers keep noting them.
//!
//! Type words (research note LXO-STACK-Q1): `none` is a user-added entry,
//! `core` the item's own Position / Rotation / Scale, `21` a Zero item,
//! `piv` / `sys` a Pivot Position / Pivot Rotation and `inv` the inverse of
//! one, which the pivot's `xfrmLocal` link names; `pivc` and `7` the
//! compensation of a pivot's position and rotation (measured 2026-12-22).

use glam::DVec3;

use super::phase1::{RawItem, text};
use crate::scene::RotationOrder;
use crate::scene_items::item_pivot::{Pivot, PivotRow};
use crate::scene_items::transform_stack::{StackEntry, StackKind, StackSlot, TransformStack};

/// The `type` word of an entry the user added (answered, LXO-STACK-Q1).
pub(super) const ADDED_TYPE: &str = "none";
/// The `type` word of an entry Zero made.
pub(super) const ZERO_TYPE: &str = "21";

pub(super) const PIVOT_POSITION_TYPE: &str = "piv";
pub(super) const PIVOT_ROTATION_TYPE: &str = "sys";
pub(super) const POSITION_COMPENSATION_TYPE: &str = "pivc";
pub(super) const ROTATION_COMPENSATION_TYPE: &str = "7";
/// The `type` word of the item's own Position, Rotation and Scale.
pub(super) const CORE_TYPE: &str = "core";
/// The `type` word of a pivot's inverse.
pub(super) const INVERSE_TYPE: &str = "inv";
/// The graph that links a pivot to its inverse.
pub(super) const INVERSE_LINK: &str = "xfrmLocal";

/// What a transform item stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum FileSlot {
    Entry(StackKind),
    Pivot(PivotRow),
}

/// Whether the `type` word marks an entry besides the item's own Position,
/// Rotation and Scale and its pivot.
pub(super) fn is_extra_type(word: Option<&str>) -> bool {
    matches!(word, Some(ADDED_TYPE | ZERO_TYPE))
}

/// Whether `word` is one a transform item of a known kind has.
pub(super) fn is_known_type(word: &str) -> bool {
    [
        CORE_TYPE,
        ADDED_TYPE,
        ZERO_TYPE,
        PIVOT_POSITION_TYPE,
        PIVOT_ROTATION_TYPE,
        POSITION_COMPENSATION_TYPE,
        ROTATION_COMPENSATION_TYPE,
        INVERSE_TYPE,
    ]
    .contains(&word)
}

/// The item that undoes the pivot `t`, by its link.
pub(super) fn inverse_of(t: &RawItem) -> Option<u32> {
    t.link(INVERSE_LINK)
}

/// The pivot row the transform item `t` gives values to, if it is a pivot
/// with its inverse, or the compensation of one.
pub(super) fn pivot_row(t: &RawItem) -> Option<PivotRow> {
    let paired = inverse_of(t).is_some();
    match (t.kind.as_str(), text(t, "type")?) {
        ("translation", PIVOT_POSITION_TYPE) if paired => Some(PivotRow::Position),
        ("rotation", PIVOT_ROTATION_TYPE) if paired => Some(PivotRow::Rotation),
        ("translation", POSITION_COMPENSATION_TYPE) => Some(PivotRow::PositionCompensation),
        ("rotation", ROTATION_COMPENSATION_TYPE) => Some(PivotRow::RotationCompensation),
        _ => None,
    }
}

/// The inverse row the item `t` is, going by the pivots of its `stack`.
pub(super) fn inverse_row(t: &RawItem, stack: &[(u32, &RawItem)]) -> Option<PivotRow> {
    let (_, pivot) = stack
        .iter()
        .find(|(_, p)| pivot_row(p).is_some() && inverse_of(p) == Some(t.id))?;
    match pivot_row(pivot)? {
        PivotRow::Position => Some(PivotRow::PositionInverse),
        PivotRow::Rotation => Some(PivotRow::RotationInverse),
        _ => None,
    }
}

/// One transform item of a stack, in file terms.
pub(super) struct FileEntry {
    pub slot: FileSlot,
    pub name: String,
    /// The `type` channel word, if the file has one.
    pub type_word: Option<String>,
    pub value: DVec3,
}

impl FileEntry {
    fn is_added(&self) -> bool {
        is_extra_type(self.type_word.as_deref())
    }
}

/// The stack for entries given bottom first (ordinal order), or `None` when
/// the file adds nothing to the plain Position / Rotation / Scale. `core`
/// marks the entry that stands for each primary; `order` is the order the
/// pivot's angles apply in.
pub(super) fn build(entries: &[(FileEntry, bool)], order: RotationOrder) -> Option<TransformStack> {
    let more = |e: &FileEntry| e.is_added() || matches!(e.slot, FileSlot::Pivot(_));
    if !entries.iter().any(|(e, core)| !core && more(e)) {
        return None;
    }
    let mut pivot = Pivot {
        order,
        ..Default::default()
    };
    let mut bottom_first: Vec<StackSlot> = Vec::new();
    let mut next_id = 0;
    let mut seen = [false; 3];
    for (entry, core) in entries {
        // A compensation without its pivot still places the item, so it is
        // an added entry.
        let loose = loose_compensation(entry, entries);
        let kind = match (loose, entry.slot) {
            (Some(kind), _) | (None, FileSlot::Entry(kind)) => kind,
            (None, FileSlot::Pivot(row)) => {
                // An item has one pivot: the first of each row counts.
                if !bottom_first.contains(&StackSlot::Pivot(row)) {
                    bottom_first.push(StackSlot::Pivot(row));
                    if let Some(value) = pivot.value_mut(row) {
                        *value = entry.value;
                    }
                }
                continue;
            }
        };
        let index = StackKind::ALL.iter().position(|k| *k == kind)?;
        if *core && !seen[index] {
            seen[index] = true;
            bottom_first.push(StackSlot::Primary(kind));
        } else if entry.is_added() || loose.is_some() {
            bottom_first.push(StackSlot::Extra(StackEntry {
                id: next_id,
                kind,
                name: entry.name.clone(),
                value: entry.value,
                zero: entry.type_word.as_deref() == Some(ZERO_TYPE),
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
        let mut at = bottom_first
            .iter()
            .rposition(|s| matches!(s, StackSlot::Primary(k) if rank(*k) < rank(kind)))
            .map_or(0, |i| i + 1);
        // A Zero entry stays next to the primary it belongs to.
        while matches!(bottom_first.get(at), Some(StackSlot::Extra(e)) if e.zero) {
            at += 1;
        }
        bottom_first.insert(at, StackSlot::Primary(kind));
    }
    add_compensation_rows(&mut bottom_first);
    bottom_first.reverse();
    Some(TransformStack {
        slots: bottom_first,
        next_id,
        pivot,
    })
}

/// The kind of entry the compensation `entry` is when the file lacks the
/// pivot it belongs to.
fn loose_compensation(entry: &FileEntry, entries: &[(FileEntry, bool)]) -> Option<StackKind> {
    let (pivot, kind) = match entry.slot {
        FileSlot::Pivot(PivotRow::PositionCompensation) => {
            (PivotRow::Position, StackKind::Position)
        }
        FileSlot::Pivot(PivotRow::RotationCompensation) => {
            (PivotRow::Rotation, StackKind::Rotation)
        }
        _ => return None,
    };
    let is_pivot = |e: &FileEntry| matches!(e.slot, FileSlot::Pivot(row) if row == pivot);
    (!entries.iter().any(|(e, _)| is_pivot(e))).then_some(kind)
}

/// A pivot row always has its compensation directly above it (ITS-10,
/// ITS-11), so a later pivot edit can hold the item still.
fn add_compensation_rows(bottom_first: &mut Vec<StackSlot>) {
    for (row, compensation) in [
        (PivotRow::Position, PivotRow::PositionCompensation),
        (PivotRow::Rotation, PivotRow::RotationCompensation),
    ] {
        let at = bottom_first
            .iter()
            .position(|s| *s == StackSlot::Pivot(row));
        if let Some(at) = at
            && !bottom_first.contains(&StackSlot::Pivot(compensation))
        {
            bottom_first.insert(at + 1, StackSlot::Pivot(compensation));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: StackKind, word: &str, v: f64) -> FileEntry {
        FileEntry {
            slot: FileSlot::Entry(kind),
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
        assert!(build(&e, RotationOrder::Zxy).is_none());
    }

    #[test]
    fn an_added_position_sits_above_the_core_scale_when_it_comes_after_it() {
        let e = vec![
            (entry(StackKind::Scale, "core", 1.), true),
            (entry(StackKind::Position, ADDED_TYPE, 5.), false),
            (entry(StackKind::Rotation, "core", 0.), true),
            (entry(StackKind::Position, "core", 0.), true),
        ];
        let s = build(&e, RotationOrder::Zxy).unwrap();
        assert_eq!(s.slots.len(), 4);
        assert_eq!(s.slots[0], StackSlot::Primary(StackKind::Position));
        assert_eq!(s.slots[1], StackSlot::Primary(StackKind::Rotation));
        assert!(matches!(&s.slots[2], StackSlot::Extra(x) if x.value == DVec3::splat(5.)));
        assert_eq!(s.slots[3], StackSlot::Primary(StackKind::Scale));
    }

    #[test]
    fn a_compensation_without_its_pivot_is_an_added_entry() {
        let mut loose = entry(StackKind::Position, POSITION_COMPENSATION_TYPE, 2.);
        loose.slot = FileSlot::Pivot(PivotRow::PositionCompensation);
        let e = vec![
            (entry(StackKind::Position, "core", 0.), true),
            (loose, false),
        ];
        let s = build(&e, RotationOrder::Zxy).unwrap();
        assert!(matches!(&s.slots[0], StackSlot::Extra(x) if x.value == DVec3::splat(2.)));
        assert!(s.pivot().is_none());
    }

    #[test]
    fn a_missing_primary_is_filled_in() {
        let e = vec![
            (entry(StackKind::Position, "core", 0.), true),
            (entry(StackKind::Position, ADDED_TYPE, 2.), false),
        ];
        let s = build(&e, RotationOrder::Zxy).unwrap();
        for k in StackKind::ALL {
            assert!(s.slots.contains(&StackSlot::Primary(k)));
        }
    }
}
