//! Dragging channels out of the Channels panel (CHL-101, CHL-103).
//!
//! A drag that starts on a channel row's name carries the same
//! [`ChannelDrag`] payload the Properties labels use, so the Schematic
//! (ports of the items) and the Groups list (channel sets, pass groups)
//! take it with no change of their own. The shared tree list only offers
//! the hook (`TreeHooks::outward_drag`, UIC-154); what the drag carries
//! is decided here.
use crate::form::rows::ChannelDrag;
use crate::*;
use operandi_core::animation::ChannelKey;
use std::collections::BTreeSet;

/// What a drag from the row of `keys` carries. A row that is part of the
/// selection brings every selected channel (`selected`, read by the drop
/// target from the current selection); any other row brings only itself.
pub(crate) fn payload(keys: &[ChannelKey], selection: &BTreeSet<ChannelKey>) -> ChannelDrag {
    ChannelDrag {
        channels: keys.iter().map(ChannelKey::text).collect(),
        selected: keys.iter().any(|k| selection.contains(k)),
    }
}

/// A faded name follows the pointer while the payload is out, like the
/// tree list's own drag ghost.
pub(crate) fn ghost(ctx: &Context, selection: &BTreeSet<ChannelKey>) {
    let Some(drag) = egui::DragAndDrop::payload::<ChannelDrag>(ctx) else {
        return;
    };
    let Some(pos) = ctx.pointer_latest_pos() else {
        return;
    };
    let count = if drag.selected {
        selection.len().max(drag.channels.len())
    } else {
        drag.channels.len()
    };
    let text = match drag.channels.first() {
        Some(first) if count > 1 => format!("{first} (+{})", count - 1),
        Some(first) => first.clone(),
        None => return,
    };
    egui::Area::new(egui::Id::new("channels-list-drag-ghost"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos + vec2(10., 4.))
        .interactable(false)
        .show(ctx, |ui| {
            ui.set_opacity(0.55);
            egui::Frame::NONE
                .fill(theme::workspace::selected())
                .inner_margin(egui::Margin::symmetric(4, 1))
                .show(ui, |ui| ui.label(RichText::new(text).color(theme::text())));
        });
}
