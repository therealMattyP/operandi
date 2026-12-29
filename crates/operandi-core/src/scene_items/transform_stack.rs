//! An item's transform stack (#1074, ITS-01..33): its placement as an
//! ordered list of Position, Rotation and Scale entries.
//!
//! The item's own `Transform` holds the three primary entries (ITS-03); the
//! tools, the Properties panel and the existing channels keep editing those.
//! A `TransformStack` only exists once the user adds a further entry. It
//! lists every entry top to bottom, the primaries as markers that read the
//! `Transform`, so an item without one composes exactly as before.
//!
//! Evaluation (ITS-02): the bottom entry acts on the geometry first, each
//! entry above acts on the result, so the local matrix is the product of
//! the entries' matrices from top to bottom. The default stack, Position /
//! Rotation / Scale, gives `Transform::matrix` (move · turn · shear ·
//! scale): the item's shear stays with its primary Scale.
//!
//! The item's pivot is rows of this same list (item_pivot.rs, ITS-10..15),
//! so one top-to-bottom product still gives the item's placement.
//!
//! Provisional: an added Rotation entry turns in the item's own rotation
//! order.

use glam::{DMat3, DMat4, DVec3};
use serde::{Deserialize, Serialize};

use super::item_pivot::{Pivot, PivotRow};
use super::scene::Transform;

/// What an entry does to the geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StackKind {
    Position,
    Rotation,
    Scale,
}

impl StackKind {
    pub const ALL: [StackKind; 3] = [StackKind::Position, StackKind::Rotation, StackKind::Scale];

    /// The value a new or reset entry starts at: no move, no turn, 100%.
    pub fn default_value(self) -> DVec3 {
        match self {
            StackKind::Scale => DVec3::ONE,
            StackKind::Position | StackKind::Rotation => DVec3::ZERO,
        }
    }

    /// The channel group this kind keys under (`pos`, `rot`, `scl`).
    pub fn channel_group(self) -> &'static str {
        match self {
            StackKind::Position => "pos",
            StackKind::Rotation => "rot",
            StackKind::Scale => "scl",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            StackKind::Position => "Position",
            StackKind::Rotation => "Rotation",
            StackKind::Scale => "Scale",
        }
    }
}

/// An entry the user added (ITS-30). Rotation values are radians, like
/// `Transform::rotation`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StackEntry {
    /// Unique within the item and never reused, so keys and links follow
    /// the entry when rows move.
    #[serde(default)]
    pub id: u32,
    pub kind: StackKind,
    /// Shown in the channel list; `<Kind> (<item>)` style names are made by
    /// the caller (ITS-01).
    pub name: String,
    pub value: DVec3,
    /// Made by Zero (zero_transform.rs), so a second Zero adds to it. Older
    /// builds read past this; the item is placed the same.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub zero: bool,
}

impl StackEntry {
    /// The entry's channel names, `xfrm<id>.pos.X` and so on: keyed by the
    /// entry's stable id, never its row (ITS-50).
    pub fn channel_names(&self) -> Vec<String> {
        ["X", "Y", "Z"]
            .iter()
            .map(|a| format!("xfrm{}.{}.{a}", self.id, self.kind.channel_group()))
            .collect()
    }
}

/// One row of the stack, top to bottom.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum StackSlot {
    /// The item's own Position, Rotation or Scale (`Transform`).
    Primary(StackKind),
    Extra(StackEntry),
    /// One of the pivot's rows; the values are in `TransformStack::pivot`.
    Pivot(PivotRow),
}

/// The whole stack, top to bottom. Always holds each primary exactly once
/// (ITS-32): the operations below refuse anything else.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TransformStack {
    pub slots: Vec<StackSlot>,
    /// The id the next added entry gets; ids are never reused.
    #[serde(default)]
    pub next_id: u32,
    /// The values of the pivot rows (item_pivot.rs), zero without any.
    #[serde(default, skip_serializing_if = "is_default_pivot")]
    pub(crate) pivot: Pivot,
}

fn is_default_pivot(pivot: &Pivot) -> bool {
    *pivot == Pivot::default()
}

impl Default for TransformStack {
    fn default() -> Self {
        Self {
            slots: StackKind::ALL
                .iter()
                .map(|&k| StackSlot::Primary(k))
                .collect(),
            next_id: 0,
            pivot: Pivot::default(),
        }
    }
}

impl TransformStack {
    /// True when the stack is the plain Position / Rotation / Scale one,
    /// which the item needn't store.
    pub fn is_default(&self) -> bool {
        self.slots == Self::default().slots
    }

    /// The local matrix this stack makes from the item's `transform`.
    pub fn matrix(&self, transform: &Transform) -> DMat4 {
        self.slots
            .iter()
            .fold(DMat4::IDENTITY, |m, slot| m * self.row(slot, transform))
    }

    /// Whether the stack has entries the user added, not just a pivot.
    pub fn has_extras(&self) -> bool {
        self.slots.iter().any(|s| matches!(s, StackSlot::Extra(_)))
    }

    /// The matrix of the primaries alone (move · turn · shear · scale) for a
    /// wanted whole placement, every other row held fixed (ITS-02). With A
    /// the product of the rows above the primaries, B of those below, and M
    /// and N of those before and after Rotation:
    /// `placement = A · move · M · turn · N · (shear · scale) · B`.
    /// Refuses when the primaries are reordered: the span then is no plain
    /// move, turn and scale.
    pub fn primaries_for(&self, transform: &Transform, placement: DMat4) -> Result<DMat4, String> {
        let at = |kind| {
            self.slots
                .iter()
                .position(|s| matches!(s, StackSlot::Primary(k) if *k == kind))
        };
        let (Some(p), Some(r), Some(s)) = (
            at(StackKind::Position),
            at(StackKind::Rotation),
            at(StackKind::Scale),
        ) else {
            return Err("The transform stack lost a primary entry".into());
        };
        if r <= p || s <= r {
            return Err(
                "Can't solve the item's channels: its Position, Rotation and Scale are reordered"
                    .into(),
            );
        }
        let product = |slots: &[StackSlot]| {
            slots
                .iter()
                .fold(DMat4::IDENTITY, |m, slot| m * self.row(slot, transform))
        };
        let (above, below) = (product(&self.slots[..p]), product(&self.slots[s + 1..]));
        if above.determinant().abs() < 1e-12 || below.determinant().abs() < 1e-12 {
            return Err("An added transform entry can't be inverted".into());
        }
        let span = above.inverse() * placement * below.inverse();
        if s == p + 2 {
            return Ok(span);
        }
        let before = product(&self.slots[p + 1..r]);
        let after = product(&self.slots[r + 1..s]);
        without_rows_between(transform, span, before, after)
    }

    /// The added entry at `index`, if that row is one.
    pub fn extra(&self, index: usize) -> Option<&StackEntry> {
        match self.slots.get(index)? {
            StackSlot::Extra(entry) => Some(entry),
            StackSlot::Primary(_) | StackSlot::Pivot(_) => None,
        }
    }

    /// The added entry with stable id `id` (channels key by id, so
    /// reordering rows keeps keys; ITS-50).
    pub fn entry_by_id(&self, id: u32) -> Option<&StackEntry> {
        self.slots.iter().find_map(|s| match s {
            StackSlot::Extra(e) if e.id == id => Some(e),
            _ => None,
        })
    }

    /// Every added entry's channel names, in stack order.
    pub fn extra_channel_names(&self) -> Vec<String> {
        self.slots
            .iter()
            .filter_map(|s| match s {
                StackSlot::Extra(e) => Some(e.channel_names()),
                StackSlot::Primary(_) | StackSlot::Pivot(_) => None,
            })
            .flatten()
            .collect()
    }

    pub fn entry_by_id_mut(&mut self, id: u32) -> Option<&mut StackEntry> {
        self.slots.iter_mut().find_map(|s| match s {
            StackSlot::Extra(e) if e.id == id => Some(e),
            _ => None,
        })
    }

    pub fn extra_mut(&mut self, index: usize) -> Option<&mut StackEntry> {
        match self.slots.get_mut(index)? {
            StackSlot::Extra(entry) => Some(entry),
            StackSlot::Primary(_) | StackSlot::Pivot(_) => None,
        }
    }

    /// Adds a new entry of `kind` at row `index` (0 = top; ITS-30, and
    /// Add Pre / Post Transform in ITS-31), with its default value.
    pub fn insert(&mut self, index: usize, kind: StackKind, name: String) -> Result<(), String> {
        if index > self.slots.len() {
            return Err("Stack row out of range".into());
        }
        let value = kind.default_value();
        let id = self.next_id;
        self.next_id += 1;
        let entry = StackEntry {
            id,
            kind,
            name,
            value,
            zero: false,
        };
        self.slots.insert(index, StackSlot::Extra(entry));
        Ok(())
    }

    /// Deletes the added entry at `index`. Primary rows can't be deleted, so
    /// the item always keeps one of each kind (ITS-32, provisional).
    pub fn remove(&mut self, index: usize) -> Result<StackEntry, String> {
        self.extra(index)
            .ok_or("Only added transform entries can be deleted")?;
        match self.slots.remove(index) {
            StackSlot::Extra(entry) => Ok(entry),
            StackSlot::Primary(_) | StackSlot::Pivot(_) => unreachable!("checked above"),
        }
    }

    /// Moves row `from` to row `to` (ITS-31 Move Up / Down / First / Last).
    /// Nothing compensates: the item moves when the order changes (ITS-33).
    pub fn move_row(&mut self, from: usize, to: usize) -> Result<(), String> {
        if from >= self.slots.len() || to >= self.slots.len() {
            return Err("Stack row out of range".into());
        }
        if matches!(self.slots[from], StackSlot::Pivot(_)) {
            return Err("The pivot's entries keep their place in the stack".into());
        }
        let slot = self.slots.remove(from);
        self.slots.insert(to, slot);
        Ok(())
    }

    /// Sets the added entry at `index` back to its default value (ITS-31
    /// Reset; primaries reset through the existing Reset commands).
    pub fn reset(&mut self, index: usize) -> Result<(), String> {
        let entry = self
            .extra_mut(index)
            .ok_or("Only added transform entries reset here")?;
        entry.value = entry.kind.default_value();
        Ok(())
    }
}

/// The channels' matrix (move · turn · shear · scale) for `span` =
/// move · `before` · turn · `after` · shear · scale, with `before` and
/// `after` the rows between the primaries (the pivot's turns, Zero entries).
/// `transform` is what the channels hold now.
fn without_rows_between(
    transform: &Transform,
    span: DMat4,
    before: DMat4,
    after: DMat4,
) -> Result<DMat4, String> {
    const FLAT: &str = "The item would be squashed flat";
    let linear = DMat3::from_mat4(span);
    let (first, second) = (DMat3::from_mat4(before), DMat3::from_mat4(after));
    let own_turn = DMat3::from_quat(transform.rotation_quat());
    let own_shape = crate::item_shear::shape(transform.shear, transform.scale);
    // The rows between also carry the item along when they move it.
    let position = |turn: DMat3| {
        span.w_axis.truncate() - before.w_axis.truncate() - first * (turn * after.w_axis.truncate())
    };
    // Only moved: the turn and shape stay exactly, also of a flat item.
    let size = linear.abs().to_cols_array().into_iter().fold(1., f64::max);
    if linear.abs_diff_eq(first * own_turn * second * own_shape, SAME_LINEAR * size) {
        return Ok(crate::item_shear::placed(
            own_turn * own_shape,
            position(own_turn),
        ));
    }
    // With second = Q · G, a turn and a shape, the turn and shape of
    // first⁻¹ · linear are (turn · Q) and (G · the channels' shape).
    let fixed = crate::item_shear::split(second, DVec3::ONE).ok_or(FLAT)?;
    if first.determinant().abs() < 1e-12 {
        return Err(FLAT.into());
    }
    let signs = transform.scale * fixed.scale.signum();
    let parts = crate::item_shear::split(first.inverse() * linear, signs).ok_or(FLAT)?;
    let turn = parts.rotation * fixed.rotation.transpose();
    let shape = crate::item_shear::shape(fixed.shear, fixed.scale).inverse()
        * crate::item_shear::shape(parts.shear, parts.scale);
    Ok(crate::item_shear::placed(turn * shape, position(turn)))
}

/// Relative roundoff under which a wanted turn and shape are the ones the
/// channels already make.
const SAME_LINEAR: f64 = 1e-12;

impl TransformStack {
    /// One row's matrix.
    fn row(&self, slot: &StackSlot, transform: &Transform) -> DMat4 {
        match slot {
            StackSlot::Primary(StackKind::Position) => {
                DMat4::from_translation(transform.translation)
            }
            StackSlot::Primary(StackKind::Rotation) => DMat4::from_quat(transform.rotation_quat()),
            StackSlot::Primary(StackKind::Scale) => {
                DMat4::from_mat3(crate::item_shear::shape(transform.shear, transform.scale))
            }
            StackSlot::Extra(entry) => match entry.kind {
                StackKind::Position => DMat4::from_translation(entry.value),
                StackKind::Rotation => {
                    DMat4::from_quat(transform.rotation_order().quat(entry.value))
                }
                StackKind::Scale => DMat4::from_scale(entry.value),
            },
            StackSlot::Pivot(row) => row.matrix(&self.pivot),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLERANCE: f64 = 1e-9;

    fn turned() -> Transform {
        Transform {
            translation: DVec3::new(1.0, 2.0, 3.0),
            rotation: DVec3::new(0.3, -0.7, 1.1),
            scale: DVec3::new(2.0, 0.5, 1.5),
            shear: DVec3::new(0.2, 0.0, -0.1),
            ..Transform::default()
        }
    }

    #[test]
    fn primaries_for_gives_back_the_primaries_matrix() {
        let t = turned();
        let mut stack = TransformStack::default();
        stack.insert(0, StackKind::Position, "A".into()).unwrap();
        stack.extra_mut(0).unwrap().value = DVec3::new(5., 0., 1.);
        let end = stack.slots.len();
        stack.insert(end, StackKind::Scale, "B".into()).unwrap();
        stack.extra_mut(end).unwrap().value = DVec3::new(2., 3., 1.);
        let got = stack.primaries_for(&t, stack.matrix(&t)).unwrap();
        assert!(got.abs_diff_eq(t.matrix(), TOLERANCE));
    }

    #[test]
    fn primaries_for_refuses_reordered_primaries() {
        let mut stack = TransformStack::default();
        stack.slots.swap(0, 1);
        assert!(stack.primaries_for(&turned(), DMat4::IDENTITY).is_err());
    }

    #[test]
    fn primaries_for_solves_past_entries_between_the_primaries() {
        let t = turned();
        let mut stack = TransformStack::default();
        for (row, kind, value) in [
            (1, StackKind::Rotation, DVec3::new(0.4, 0.2, -0.9)),
            (1, StackKind::Position, DVec3::new(1., -2., 0.5)),
            (4, StackKind::Position, DVec3::new(0.3, 0.6, 2.)),
            (4, StackKind::Rotation, DVec3::new(-0.5, 1.2, 0.1)),
            (4, StackKind::Scale, DVec3::new(2., -1.5, 0.5)),
        ] {
            stack.insert(row, kind, String::new()).unwrap();
            stack.extra_mut(row).unwrap().value = value;
        }
        let wanted = stack.matrix(&t);
        for from in [t.clone(), Transform::default()] {
            let got = stack.primaries_for(&from, wanted).unwrap();
            let next = crate::item_shear::from_matrix(got, &from).unwrap();
            let placed = stack.matrix(&next);
            assert!(placed.abs_diff_eq(wanted, TOLERANCE), "{placed} {wanted}");
        }
    }

    #[test]
    fn the_default_stack_matches_the_plain_transform() {
        let t = turned();
        let stack = TransformStack::default();
        assert!(stack.is_default());
        assert!(stack.matrix(&t).abs_diff_eq(t.matrix(), TOLERANCE));
    }

    #[test]
    fn a_new_entry_starts_at_its_default_and_changes_nothing() {
        let t = turned();
        let mut stack = TransformStack::default();
        for (i, kind) in StackKind::ALL.into_iter().enumerate() {
            stack.insert(i * 2, kind, kind.label().into()).unwrap();
        }
        assert!(!stack.is_default());
        assert!(stack.matrix(&t).abs_diff_eq(t.matrix(), TOLERANCE));
    }

    #[test]
    fn an_entry_above_position_moves_in_the_parent_frame() {
        let t = turned();
        let mut stack = TransformStack::default();
        stack
            .insert(0, StackKind::Position, "Position 2".into())
            .unwrap();
        stack.extra_mut(0).unwrap().value = DVec3::X;
        let m = stack.matrix(&t);
        let want = DMat4::from_translation(DVec3::X) * t.matrix();
        assert!(m.abs_diff_eq(want, TOLERANCE));
    }

    #[test]
    fn position_below_rotation_turns_with_the_item() {
        // ITS-33: reordering changes the result, nothing compensates.
        let t = Transform {
            rotation: DVec3::new(0.0, std::f64::consts::FRAC_PI_2, 0.0),
            ..Transform::default()
        };
        let mut stack = TransformStack::default();
        stack
            .insert(2, StackKind::Position, "Offset".into())
            .unwrap();
        stack.extra_mut(2).unwrap().value = DVec3::X;
        let origin = stack.matrix(&t).transform_point3(DVec3::ZERO);
        assert!(origin.abs_diff_eq(DVec3::new(0.0, 0.0, -1.0), TOLERANCE));
        stack.move_row(2, 0).unwrap();
        let origin = stack.matrix(&t).transform_point3(DVec3::ZERO);
        assert!(origin.abs_diff_eq(DVec3::X, TOLERANCE));
    }

    #[test]
    fn primaries_cannot_be_deleted_or_reset_here() {
        let mut stack = TransformStack::default();
        assert!(stack.remove(0).is_err());
        assert!(stack.reset(1).is_err());
        stack.insert(3, StackKind::Scale, "Scale 2".into()).unwrap();
        stack.extra_mut(3).unwrap().value = DVec3::splat(3.0);
        stack.reset(3).unwrap();
        assert_eq!(stack.extra(3).unwrap().value, DVec3::ONE);
        assert_eq!(stack.remove(3).unwrap().kind, StackKind::Scale);
        assert!(stack.is_default());
    }

    #[test]
    fn out_of_range_rows_are_refused() {
        let mut stack = TransformStack::default();
        assert!(stack.insert(4, StackKind::Position, String::new()).is_err());
        assert!(stack.move_row(0, 3).is_err());
    }
}
