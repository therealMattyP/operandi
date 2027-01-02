//! Changing a Mesh Stack operation's numbers by dragging in a view
//! (#2914, MSH-01..26; GitHub #26 did the solid shapes' right drag): the
//! operation picked in the list is enough, no tool has to be on. Which
//! numbers a button and direction change comes from the drag table
//! (`presets/factory-hauls.toml`, `[[meshop]]`), with a number's own
//! Channel Haul assignment first: its row shows that one on its icon.
//!
//! - A press on a handle wins (MSH-16); one direction per drag (MSH-13);
//!   the whole drag is one undo step (MSH-18). The drag itself is a haul
//!   (`view/haul_view.rs`).
//! - While it is on, a plain left click selects nothing (MSH-17), also for
//!   an operation without assignments.
//! - Q or Esc turns it off and keeps the operation picked, with its
//!   handles; then a press on empty space only lets go of the operation
//!   (MSH-20). Picking the operation again turns it back on (MSH-19).
//! - A deformer's numbers are on its effector item (EFX-01), so its drags
//!   change those.
use crate::form::Unit;
use crate::haul_view::{FieldInfo, HaulClick};
use crate::items::mesh_op_channel_rows::op_channel;
use crate::items::mesh_stack_ui::is_number_field;
use crate::*;
use operandi_core::animation::ChannelKey;
use operandi_core::haul::{self, Button, Slot};
use operandi_core::mesh_stack::OpKind;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_effector::{EffectorEdit, effector_of};
use operandi_core::meshop_effector_settings as settings;
use operandi_core::meshop_types::{Field, FieldKind, OpDef};
use operandi_core::step_rings::{hauled_channel, ring_changes, ring_channel, ring_value};
use serde_json::{Map, Value};

/// Where an operation keeps its numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Home {
    Step(OpRef),
    /// A deformer's: its effector item.
    Effector(u64),
}

impl Home {
    fn channel(self, key: &str) -> ChannelKey {
        match self {
            Home::Step(op) => ChannelKey::new(op.item, &op_channel(op.op, key)),
            Home::Effector(fx) => {
                ChannelKey::new(fx, &format!("{}{key}", settings::CHANNEL_PREFIX))
            }
        }
    }
}

/// An operation's numbers: the fields, their values and where they are.
struct Numbers {
    home: Home,
    def: std::sync::Arc<dyn OpDef>,
    fields: Vec<Field>,
    values: Value,
}

/// `v` as the form shows it, and back: degrees and percent.
fn shown(kind: &FieldKind, v: f64) -> f64 {
    match kind {
        FieldKind::Angle => v.to_degrees(),
        FieldKind::Percent => v * 100.,
        _ => v,
    }
}
fn stored(kind: &FieldKind, v: f64) -> Value {
    match *kind {
        FieldKind::Angle => v.to_radians().into(),
        FieldKind::Percent => (v / 100.).into(),
        FieldKind::Count { min, max } => {
            (v.round().clamp(f64::from(min), f64::from(max)) as u64).into()
        }
        _ => v.into(),
    }
}
fn unit(kind: &FieldKind) -> Unit {
    match kind {
        FieldKind::Count { .. } => Unit::Count,
        FieldKind::Distance => Unit::Distance,
        FieldKind::Angle => Unit::Angle,
        FieldKind::Percent => Unit::Percent,
        _ => Unit::Scalar,
    }
}

impl Operandi {
    fn mesh_op_kind(&self, op: OpRef) -> Option<&OpKind> {
        let ops = &self.editor.scene.item(op.item)?.mesh_stack.as_ref()?.ops;
        Some(&ops.iter().find(|o| o.id == op.op)?.kind)
    }

    /// The operation picked in the Mesh Stack, when no tool or brush is on.
    pub(crate) fn picked_mesh_op(&self) -> Option<OpRef> {
        if self.tool_is_armed()
            || self.draw.is_some()
            || self.utility.is_some()
            || self.sculpt.brush.is_some()
            || self.painting.brush.tool.is_some()
            || self.uv_brush.is_some()
        {
            return None;
        }
        let row = self.editor.meshop_row?;
        let op = OpRef {
            item: row.item,
            op: row.op?,
        };
        self.mesh_op_kind(op)?.def()?;
        Some(op)
    }

    /// The operation a drag in a view changes: the picked one, unless Q or
    /// Esc turned its drags off.
    pub(crate) fn dragged_mesh_op(&self) -> Option<OpRef> {
        self.picked_mesh_op()
            .filter(|op| self.mesh_op_drag_off != Some(*op))
    }

    /// The operation that also takes plain left presses: its own row is the
    /// picked one, not one of its selection or falloff rows, and its mesh
    /// is selected, or its effector (adding a deformer selects that,
    /// DVM-13).
    fn left_press_mesh_op(&self) -> Option<OpRef> {
        self.picked_mesh_op().filter(|op| {
            let selected = self.editor.scene.selected_items();
            self.editor.picked_sel_row().is_none()
                && !self.mesh_stack_falloff.is_some_and(|(o, _)| o == *op)
                && (selected.contains(&op.item)
                    || (self.picked_step_effector()).is_some_and(|fx| selected.contains(&fx)))
        })
    }

    fn mesh_op_numbers(&self, op: OpRef) -> Option<Numbers> {
        let kind = self.mesh_op_kind(op)?;
        let def = kind.def()?;
        let scene = &self.editor.scene;
        if let Some(fx) = effector_of(kind).filter(|_| !def.effector_settings().is_empty()) {
            let own = scene.item(fx)?.common.effector.as_deref()?;
            let mut values = def.effector_defaults();
            for (k, v) in &own.settings {
                values[k] = v.clone();
            }
            return Some(Numbers {
                home: Home::Effector(fx),
                fields: def.effector_settings().to_vec(),
                values,
                def,
            });
        }
        Some(Numbers {
            home: Home::Step(op),
            fields: def.fields().to_vec(),
            values: def.shown(kind.values()),
            def,
        })
    }

    /// Value `key` of `op` as a haul reads it, in the unit its row shows.
    pub(crate) fn op_haul_field(&self, op: OpRef, key: &str) -> Option<FieldInfo> {
        let n = self.mesh_op_numbers(op)?;
        let f = (n.fields.iter()).find(|f| f.key == key && is_number_field(&f.kind))?;
        let elsewhere = hauled_channel(n.def.id(), &n.values, key)
            .and_then(|channel| ring_value(n.def.id(), &n.values, &channel));
        let value = match elsewhere {
            Some(v) => v,
            None => n.values.get(key)?.as_f64()?,
        };
        Some(FieldInfo {
            value: shown(&f.kind, value),
            unit: unit(&f.kind),
            label: f.label.to_string(),
            greyed: (elsewhere.is_none())
                .then(|| n.def.field_unavailable(key, &n.values))
                .flatten(),
        })
    }

    /// Sets values of `op` together, one undo step per drag (SAFE-13), and
    /// returns them as they are now. Whole numbers stop at their field's
    /// limits; an operation that refuses the rest keeps what it had.
    pub(crate) fn op_haul_set(
        &mut self,
        op: OpRef,
        gesture: u64,
        values: &[(String, f64)],
    ) -> Result<Vec<f64>> {
        let n = (self.mesh_op_numbers(op)).ok_or("That mesh operation doesn't exist")?;
        let mut changes = Map::new();
        for (key, v) in values {
            let f = (n.fields.iter().find(|f| f.key == key.as_str()))
                .ok_or_else(|| format!("{key} isn't on this operation"))?;
            if let Some(channel) = hauled_channel(n.def.id(), &n.values, key) {
                changes.extend(
                    ring_changes(n.def.id(), &n.values, &channel, *v)
                        .into_iter()
                        .flatten(),
                );
                continue;
            }
            let v = stored(&f.kind, *v);
            if n.values.get(key) != Some(&v) {
                changes.insert(key.clone(), v);
            }
        }
        if !changes.is_empty() {
            let command = match n.home {
                Home::Step(op) => Command::MeshOpSet {
                    op,
                    values: changes,
                },
                Home::Effector(item) => Command::EditEffector {
                    item,
                    edit: EffectorEdit::Set(changes),
                },
            };
            let previous = self.editor.history.undo_fold.replace(gesture);
            let ok = self.run_ok(command);
            self.editor.history.undo_fold = previous;
            if !ok {
                return Err(self.status.clone());
            }
        }
        values
            .iter()
            .map(|(key, _)| {
                self.op_haul_field(op, key)
                    .map(|f| f.value)
                    .ok_or_else(|| format!("{key} isn't on this operation"))
            })
            .collect()
    }

    /// What `slot` drives on `op`: the table's values, less those the user
    /// gave another slot, and the ones given this slot (UIC-326).
    pub(crate) fn op_haul_targets(&self, op: OpRef, slot: Slot) -> Vec<String> {
        let Some(n) = self.mesh_op_numbers(op) else {
            return Vec::new();
        };
        let own = |key: &str| {
            let hauls = &self.editor.scene.animation.hauls;
            // A DForm ring's numbers are assigned ring by ring.
            let name = ring_channel(n.def.id(), &n.values, key);
            hauls.get(&n.home.channel(&name)).copied()
        };
        let mut keys: Vec<String> = haul::meshop_row(n.def.id())
            .map(|r| r.pair(slot.button).get(slot.axis).to_vec())
            .unwrap_or_default();
        keys.retain(|k| own(k).is_none_or(|s| s == slot) && !n.def.field_replaced(k, &n.values));
        for f in n.fields.iter().filter(|f| is_number_field(&f.kind)) {
            if own(&f.key) == Some(slot) && !keys.iter().any(|k| *k == *f.key) {
                keys.push(f.key.to_string());
            }
        }
        keys
    }

    /// A plain left press off every handle while an operation is picked and
    /// no tool is on. `None` leaves it to the selection.
    pub(crate) fn mesh_op_press(
        &mut self,
        pos: Pos2,
        r: Rect,
        modifiers: Modifiers,
    ) -> Option<input::GestureKind> {
        if !modifiers.is_none() {
            return None;
        }
        let op = self.left_press_mesh_op()?;
        if self.mesh_op_drag_off == Some(op) {
            // MSH-20: only the operation goes; the mesh stays selected.
            if self.press_is_on_something(pos, r) {
                return None;
            }
            self.run(Command::MeshOpSelect(None));
            return Some(input::GestureKind::Blocked);
        }
        self.status = format!(
            "Drag to change {}'s numbers. To select in the view again, press Q",
            self.mesh_op_kind(op)
                .map_or_else(|| "the operation".into(), OpKind::label)
        );
        Some(
            self.begin_haul(Button::Left, pos, r, HaulClick::Nothing)
                .unwrap_or(input::GestureKind::Blocked),
        )
    }

    /// Q wherever the pointer is, or Esc where it acts, turns the picked
    /// operation's drags off (MSH-20), like dropping a tool.
    pub(crate) fn drop_mesh_op_drag_keys(&mut self, ctx: &Context) -> bool {
        let Some(op) = self
            .left_press_mesh_op()
            .filter(|op| self.mesh_op_drag_off != Some(*op))
        else {
            return false;
        };
        if self.navigation.is_some() || !self.take_side_tool_drop_key(ctx) {
            return false;
        }
        self.mesh_op_drag_off = Some(op);
        self.status =
            "Drags in the view select again. Click the operation to turn them back".into();
        true
    }

    /// Once a frame: another pick forgets that Q turned the last one off,
    /// so picking that one again turns it back on (MSH-19).
    pub(crate) fn follow_mesh_op_pick(&mut self) {
        let row = self.editor.meshop_row;
        if self
            .mesh_op_drag_off
            .is_some_and(|off| !row.is_some_and(|r| r.item == off.item && r.op == Some(off.op)))
        {
            self.mesh_op_drag_off = None;
        }
    }
}
