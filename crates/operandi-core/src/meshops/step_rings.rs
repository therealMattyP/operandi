//! Mesh Stack steps made of rings, whose rows show the current ring's
//! numbers: DForm (`meshop_bend_box.rs`) and Spiral (`meshop_spiral.rs`).
//!
//! The rest of the Mesh Stack asks here, by the step's type. So that keys
//! stay with a ring whichever one is current, each ring's numbers are
//! channels of their own, named after its id: `op3.ring2Turn`. Any other
//! type of step has none of this, and gets the plain answer.
use super::meshop_bend_box::{self as bend_box, BEND_BOX_ID};
use super::meshop_spiral::{self as spiral, SPIRAL_ID};
use crate::Result;
use serde_json::{Map, Value};

/// Whether value `key` of a step shows whichever ring is current.
pub(crate) fn follows_ring(type_id: &str, key: &str) -> bool {
    match type_id {
        BEND_BOX_ID => bend_box::follows_ring(key),
        SPIRAL_ID => spiral::follows_ring(key),
        _ => false,
    }
}

/// The row a ring's channel shows on while that ring is current.
pub fn ring_field(type_id: &str, channel: &str) -> Option<&'static str> {
    match type_id {
        BEND_BOX_ID => bend_box::ring_field(channel),
        SPIRAL_ID => spiral::ring_field(channel),
        _ => None,
    }
}

/// The channel behind row `key`: the current ring's own for a ring's
/// number, else the key itself.
pub fn ring_channel(type_id: &str, values: &Value, key: &str) -> String {
    match type_id {
        SPIRAL_ID => spiral::ring_channel(values, key),
        _ => bend_box::ring_channel(type_id, values, key),
    }
}

/// The channel a drag in the view changes for row `key` when that isn't the
/// current ring's own: a Spiral's last ring winds nowhere, so there the drag
/// changes the stretch that leads to it.
pub fn hauled_channel(type_id: &str, values: &Value, key: &str) -> Option<String> {
    (type_id == SPIRAL_ID).then(|| spiral::hauled_channel(values, key))?
}

/// Every ring's channels, first ring to last.
pub(crate) fn ring_channels(type_id: &str, values: &Value) -> Vec<String> {
    match type_id {
        BEND_BOX_ID => bend_box::ring_channels(values),
        SPIRAL_ID => spiral::ring_channels(values),
        _ => Vec::new(),
    }
}

/// What a ring's channel holds; `None` when that ring is gone.
pub fn ring_value(type_id: &str, values: &Value, channel: &str) -> Option<f64> {
    match type_id {
        BEND_BOX_ID => bend_box::ring_value(values, channel),
        SPIRAL_ID => spiral::ring_value(values, channel),
        _ => None,
    }
}

/// The change to the step's values that sets a ring's channel; the ring
/// that is current stays so.
pub fn ring_changes(
    type_id: &str,
    values: &Value,
    channel: &str,
    value: f64,
) -> Option<Map<String, Value>> {
    match type_id {
        BEND_BOX_ID => bend_box::ring_changes(values, channel, value),
        SPIRAL_ID => spiral::ring_changes(values, channel, value),
        _ => None,
    }
}

/// `changes` to the rows of a step's rings, carried out on the rings in
/// `map`; the rows then show them.
pub(crate) fn rings_follow(
    type_id: &str,
    changes: &Map<String, Value>,
    map: &mut Map<String, Value>,
) -> Result<()> {
    match type_id {
        SPIRAL_ID => spiral::rings_follow(changes, map),
        _ => bend_box::rings_follow(type_id, changes, map),
    }
}
