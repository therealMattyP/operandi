//! The key light and haul cell on a Mesh Stack op's number rows (FreeHaul,
//! OH-01 / OH-31, UIC-112, UIC-326; Jason 2026-12-16: "hauling needs to be
//! added to all of the numeric properties for mesh ops").
//!
//! Each number value of an op is channel `op<id>.<name>` of its mesh item
//! (`meshop_channels.rs`), so its Properties row takes the same light and
//! haul cell as an item's Position or a user channel: a click keys it, a
//! drag on the cell assigns a mouse button and direction, and with the
//! channel picked, Channel Haul (C) drags it in a 3D view.
use crate::anim::anim_ui::RowLight;
use crate::*;
use operandi_core::animation::ChannelKey;
use operandi_core::meshop_bend_box::ring_channel;

/// The channel name of value `name` of op `op` (`op<id>.<name>`).
pub(crate) fn op_channel(op: u64, name: &str) -> String {
    format!("op{op}.{name}")
}

impl Operandi {
    /// The light (and haul cell) of the row for value `name` of op `op` on
    /// mesh item `item`, or `None` when that value isn't a number channel
    /// (text, a link, a list) or animation's UI is off.
    pub(crate) fn op_row_light(&self, item: u64, op: u64, name: &str) -> Option<RowLight> {
        let scene = &self.editor.scene;
        let ops = scene.item(item).and_then(|i| i.mesh_stack.as_ref());
        let kind = ops.and_then(|s| s.ops.iter().find(|o| o.id == op));
        // A DForm ring's rows light up for the ring they show.
        let name = kind.map_or_else(
            || name.to_owned(),
            |o| ring_channel(o.kind.type_id(), &o.kind.values(), name),
        );
        let key = ChannelKey::new(item, &op_channel(op, &name));
        operandi_core::animation::keyable(scene, key.item, &key.channel)
            .then(|| self.row_light(std::slice::from_ref(&key)))
            .flatten()
    }
}
