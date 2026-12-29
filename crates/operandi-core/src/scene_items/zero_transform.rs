//! Zero on an item's transform (#1074, ITS-41): the value of its own
//! Position, Rotation or Scale moves into a "Zero" entry of its transform
//! stack right beside it, and the item's own value goes back to 0 (100%).
//! Nothing moves at the current time, so the channels an animator keys start
//! from zero.
//!
//! Measured (questions 19, 20 and 22, 2026-12-22): a second Zero adds to the
//! entry the first one made; a value already at its default adds nothing;
//! the keys of a zeroed part go, and the entry holds the value of the
//! current time. Ours: that also holds with Auto Key off, where the measured
//! app loses the value and the item jumps.
use crate::animation::ChannelKey;
use crate::camera_props::TransformReset;
use crate::scene::RotationOrder;
use crate::scene_items::transform_stack::{StackEntry, StackKind, StackSlot, TransformStack};
use crate::{Editor, Result, Scene, Transform};
use glam::DVec3;

/// The entries Zero makes for `part`; Shear has none.
fn kinds(part: TransformReset) -> &'static [StackKind] {
    match part {
        TransformReset::Position => &[StackKind::Position],
        TransformReset::Rotation => &[StackKind::Rotation],
        TransformReset::Scale => &[StackKind::Scale],
        TransformReset::Shear => &[],
        TransformReset::All => &StackKind::ALL,
    }
}

fn own_value(transform: &mut Transform, kind: StackKind) -> &mut DVec3 {
    match kind {
        StackKind::Position => &mut transform.translation,
        StackKind::Rotation => &mut transform.rotation,
        StackKind::Scale => &mut transform.scale,
    }
}

/// One value that does what `inner`, then `outer`, do.
fn combined(kind: StackKind, order: RotationOrder, outer: DVec3, inner: DVec3) -> DVec3 {
    match kind {
        StackKind::Position => outer + inner,
        StackKind::Rotation => order.angles(order.quat(outer) * order.quat(inner)),
        StackKind::Scale => outer * inner,
    }
}

impl TransformStack {
    fn zero_entry_at(&mut self, row: usize, kind: StackKind) -> Option<&mut StackEntry> {
        self.extra_mut(row).filter(|e| e.zero && e.kind == kind)
    }

    /// Moves `transform`'s value of `kind` into the Zero entry next to it,
    /// or a new one named `name` directly above it. The item's Shear shares
    /// its Scale's row and works outside the Scale, so a leaning item's
    /// Scale goes directly below: the same place between Shear and Scale.
    fn zero(&mut self, transform: &mut Transform, kind: StackKind, name: String) -> Result<()> {
        let leans = kind == StackKind::Scale && transform.shear != DVec3::ZERO;
        let order = transform.rotation_order();
        let own = self
            .slots
            .iter()
            .position(|s| *s == StackSlot::Primary(kind))
            .ok_or("The transform stack lost a primary entry")?;
        let value = std::mem::replace(own_value(transform, kind), kind.default_value());
        if value == kind.default_value() {
            return Ok(());
        }
        if let Some(above) = own.checked_sub(1).filter(|_| !leans)
            && let Some(entry) = self.zero_entry_at(above, kind)
        {
            entry.value = combined(kind, order, entry.value, value);
            return Ok(());
        }
        if let Some(entry) = self.zero_entry_at(own + 1, kind) {
            entry.value = combined(kind, order, value, entry.value);
            return Ok(());
        }
        let row = own + usize::from(leans);
        self.insert(row, kind, name)?;
        if let Some(entry) = self.extra_mut(row) {
            entry.value = value;
            entry.zero = true;
        }
        Ok(())
    }
}

impl Scene {
    /// "Position Zero", then "Position Zero (2)" and so on: each name once
    /// in the scene.
    fn zero_name(&self, kind: StackKind) -> String {
        let base = format!("{} Zero", kind.label());
        let taken: std::collections::BTreeSet<&str> = self
            .items
            .iter()
            .filter_map(|i| i.transform_stack.as_ref())
            .flat_map(|stack| &stack.slots)
            .filter_map(|slot| match slot {
                StackSlot::Extra(entry) => Some(entry.name.as_str()),
                _ => None,
            })
            .collect();
        if !taken.contains(base.as_str()) {
            return base;
        }
        let mut n = 2;
        loop {
            let name = format!("{base} ({n})");
            if !taken.contains(name.as_str()) {
                return name;
            }
            n += 1;
        }
    }

    fn zero_item(&mut self, id: u64, part: TransformReset) -> Result<()> {
        for &kind in kinds(part) {
            let name = self.zero_name(kind);
            let item = self.item_mut(id).ok_or("Missing item")?;
            let mut stack = item.transform_stack.take().unwrap_or_default();
            let done = stack.zero(&mut item.transform, kind, name);
            item.transform_stack = (!stack.is_default()).then_some(stack);
            done?;
            for axis in ["X", "Y", "Z"] {
                let name = format!("{}.{axis}", kind.channel_group());
                self.animation.channels.remove(&ChannelKey::new(id, &name));
            }
        }
        Ok(())
    }
}

impl Editor {
    /// ITS-41 Zero on `items`, one undo step. Locked items are skipped, as
    /// Reset and Freeze skip them.
    pub(crate) fn zero_transform(&mut self, items: Vec<u64>, part: TransformReset) -> Result<()> {
        // UIC-307: a live tool is settled first (tool_yield.rs).
        self.require_idle()?;
        if items.is_empty() {
            return Err("Select an item".into());
        }
        let mut next = self.scene.clone();
        let mut locked = Vec::new();
        for &id in &items {
            if next.item(id).ok_or("Missing item")?.is_locked() {
                locked.push(id);
            } else {
                next.zero_item(id, part)?;
            }
        }
        if locked.len() == items.len() {
            return self.scene.refuse_locked(&locked);
        }
        self.transform_note = (!locked.is_empty())
            .then(|| crate::scene_items::item_transform_ops::locked_note(locked.len()));
        if next == self.scene {
            return Ok(());
        }
        let before = std::mem::replace(&mut self.scene, next);
        // The zeroed channels lose their keys and get no new ones, whatever
        // Auto Key says.
        let quiet = std::mem::replace(&mut self.anim.quiet, true);
        self.record(part.step_label("Zero"), before);
        self.anim.quiet = quiet;
        Ok(())
    }
}
