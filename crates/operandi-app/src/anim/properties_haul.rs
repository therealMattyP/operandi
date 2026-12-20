//! The haul icon on the Properties panel's channel rows (FreeHaul, UIC-326
//! as amended by Jason 2026-12-13: "Icons on Properties panel rows").
//!
//! Each keyable number row (Position, Rotation, Scale, any numeric
//! channel) shows the same Haul cell as the Channels panel's Haul column,
//! at the row's left edge: empty until hovered, the lit mouse and arrow
//! once a button and direction haul its channels. A drag on it assigns
//! that button and direction to the row's channels (one undo step,
//! `operandi.channel.haulAssign`), selects them and turns Channel Haul on;
//! a click opens Clear This / Clear All (Clear All: the items the row
//! belongs to, the selected ones).
//!
//! The rows are drawn by the shared form code, which can't reach the app,
//! so `row_haul` works out everything the cell needs ahead of the row and
//! `haul_lines` turns the cell's answer into command lines the form code
//! hands back (`form::rows::take_anim_requests`).
use crate::anim::channels_list_haul::{
    CellMark, HaulAsk, TOOL_ON, axis_word, button_word, cell_mark,
};
use crate::*;
use operandi_core::animation::ChannelKey;
use std::collections::BTreeSet;

/// What a channel row's haul cell needs, worked out before the row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RowHaul {
    pub(crate) mark: CellMark,
    /// The row's channels have an assignment of their own (Clear This).
    pub(crate) own: bool,
    /// A channel of the row's items has one (Clear All).
    pub(crate) any: bool,
    /// Channel Haul is on already (an assignment doesn't turn it on again).
    pub(crate) tool_on: bool,
    /// The row's channels, `item:name`, comma-separated.
    pub(crate) channels: String,
    /// The row's items, comma-separated.
    pub(crate) items: String,
}

/// The command lines for what the cell asked.
pub(crate) fn haul_lines(ask: HaulAsk, row: &RowHaul) -> Vec<String> {
    let list = &row.channels;
    match ask {
        HaulAsk::None => Vec::new(),
        HaulAsk::Assign(slot) => {
            let mut lines = vec![
                format!(
                    "operandi.channel.haulAssign channels:{list} button:{} axis:{}",
                    button_word(slot.button),
                    axis_word(slot.axis)
                ),
                format!("operandi.channel.select channels:{list}"),
            ];
            if !row.tool_on {
                lines.push(TOOL_ON.into());
            }
            lines
        }
        HaulAsk::ClearThis => vec![format!("operandi.channel.haulClear channels:{list}")],
        HaulAsk::ClearAll => vec![format!("operandi.channel.haulClear items:{}", row.items)],
    }
}

impl Operandi {
    /// The haul cell of a property row for `keys`, or `None` when the row
    /// can't be hauled (no channels, or one that isn't a number).
    pub(crate) fn row_haul(&self, keys: &[ChannelKey], selected: bool) -> Option<RowHaul> {
        let scene = &self.editor.scene;
        if keys.is_empty()
            || keys
                .iter()
                .any(|k| crate::anim::channels_list_values::number_text(scene, k).is_none())
        {
            return None;
        }
        let hauls = &scene.animation.hauls;
        let items: BTreeSet<u64> = keys.iter().map(|k| k.item).collect();
        Some(RowHaul {
            mark: cell_mark(scene, keys, selected),
            own: keys.iter().any(|k| hauls.contains_key(k)),
            any: hauls.keys().any(|k| items.contains(&k.item)),
            tool_on: self.editor.session.channel_haul.is_some(),
            channels: keys
                .iter()
                .map(ChannelKey::text)
                .collect::<Vec<_>>()
                .join(","),
            items: items
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(","),
        })
    }
}
