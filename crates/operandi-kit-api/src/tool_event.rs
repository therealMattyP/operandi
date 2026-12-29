//! What an event tool (`[[tool]]` with `events`) hears and what it answers.
//!
//! The tool's function is pure: its answer depends on the event, the values
//! and the `state` it gave last, which Operandi keeps for it. That lets Undo
//! take the kit back too, a kit that restarts carry on, and a recorded line
//! make the same thing again.
use crate::interaction::DrawPrimitive;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// The tool was picked, or starts again on what it made.
    Start,
    /// Someone changed its values (Tool Properties, `tool.attr`).
    Values,
    Press,
    /// The pointer moved with the button down.
    Drag,
    Release,
    /// The pointer moved with no button down, for a tool with `hover`.
    Move,
    /// One of the tool's `keys`.
    Key,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventButton {
    Left,
    Middle,
    Right,
}

/// The surface under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventHit {
    pub item: u64,
    /// The polygon's number in the item's own mesh. `None` on a surface that
    /// isn't that mesh as it is (subdivided, or made by a Mesh Stack).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polygon: Option<u32>,
    pub position: [f64; 3],
    pub normal: [f64; 3],
}

/// Where the pointer points, from the eye into the scene.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventRay {
    pub origin: [f64; 3],
    pub direction: [f64; 3],
}

/// One event. Positions are in the world, in metres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolEvent {
    pub kind: EventKind,
    /// The best guess at what was meant: `snapped`, else the hit, else the
    /// work plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapped: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit: Option<EventHit>,
    /// Where the pointer meets the work plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ray: Option<EventRay>,
    /// The pointer in the view, in points from its top left corner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<[f64; 2]>,
    /// The tool's own drawn mark that the press took hold of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handle: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button: Option<EventButton>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "is_up")]
    pub shift: bool,
    #[serde(default, skip_serializing_if = "is_up")]
    pub control: bool,
    #[serde(default, skip_serializing_if = "is_up")]
    pub alt: bool,
    #[serde(default, skip_serializing_if = "is_up")]
    pub command: bool,
}

fn is_up(key: &bool) -> bool {
    !key
}

impl ToolEvent {
    pub fn new(kind: EventKind) -> Self {
        Self {
            kind,
            position: None,
            snapped: None,
            hit: None,
            plane: None,
            ray: None,
            screen: None,
            handle: None,
            button: None,
            key: None,
            shift: false,
            control: false,
            alt: false,
            command: false,
        }
    }
}

/// What the function answered. What it leaves out stays as it was.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolStep {
    /// New values for some of the tool's fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values: Option<Map<String, Value>>,
    /// What the tool draws in the views.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw: Option<Vec<DrawPrimitive>>,
    /// Everything the tool made since it started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Vec<PlanEntry>>,
    /// The kit's own notes, handed back with the next event.
    #[serde(
        default,
        deserialize_with = "given",
        skip_serializing_if = "Option::is_none"
    )]
    pub state: Option<Value>,
}

/// A `null` that was written is a value.
fn given<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}

/// One thing a tool made or changed. The key is the kit's own name for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlanEntry {
    /// The entry with this key, as in the last plan.
    Keep { key: String },
    /// A new item of any type `item.create` makes.
    Item {
        key: String,
        #[serde(rename = "type")]
        of: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        parent: Option<ItemRef>,
        /// In the parent's space: metres, radians, factors.
        #[serde(default)]
        position: Option<[f64; 3]>,
        #[serde(default)]
        rotation: Option<[f64; 3]>,
        #[serde(default)]
        scale: Option<[f64; 3]>,
    },
    /// A value of an item.
    Channel {
        key: String,
        item: ItemRef,
        channel: String,
        value: Value,
    },
    /// The base mesh of the active item, or of a new one.
    Mesh {
        key: String,
        #[serde(default)]
        item: Option<ItemRef>,
        /// Where its packet starts among the answer's bytes, and its length.
        packet: [usize; 2],
    },
    /// What is selected now, in place of what was: elements of the active
    /// mesh, as it is after the entries before this one, or items. One of
    /// the four; the selection mode follows.
    Select {
        key: String,
        #[serde(default)]
        points: Option<Vec<u32>>,
        /// Each by its two points.
        #[serde(default)]
        edges: Option<Vec<[u32; 2]>>,
        #[serde(default)]
        polygons: Option<Vec<u32>>,
        /// The first becomes the active one.
        #[serde(default)]
        items: Option<Vec<ItemRef>>,
    },
}

impl PlanEntry {
    pub fn key(&self) -> &str {
        match self {
            Self::Keep { key }
            | Self::Item { key, .. }
            | Self::Channel { key, .. }
            | Self::Mesh { key, .. }
            | Self::Select { key, .. } => key,
        }
    }
}

/// An item of the scene by its id, or one the plan makes by its key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ItemRef {
    Scene(u64),
    New(String),
}

/// Event calls carry JSON and meshes in one packet: neither the kit's state
/// nor a mesh has to fit a message's small header.
const LENGTH_BYTES: usize = 8;

/// `json`, then `rest`.
pub fn pack(json: &str, rest: &[u8]) -> Vec<u8> {
    // Meshes are read as 8-byte numbers, so they start at one.
    let padded = json.len().next_multiple_of(LENGTH_BYTES);
    let mut packet = Vec::with_capacity(LENGTH_BYTES + padded + rest.len());
    packet.extend_from_slice(&(padded as u64).to_le_bytes());
    packet.extend_from_slice(json.as_bytes());
    packet.resize(LENGTH_BYTES + padded, b' ');
    packet.extend_from_slice(rest);
    packet
}

/// What [`pack`] put together.
pub fn unpack(packet: &[u8]) -> Result<(&str, &[u8]), String> {
    let split = || {
        let (length, rest) = packet.split_first_chunk::<LENGTH_BYTES>()?;
        rest.split_at_checked(usize::try_from(u64::from_le_bytes(*length)).ok()?)
    };
    let (json, rest) = split().ok_or("A tool event's packet is cut short")?;
    let json = std::str::from_utf8(json).map_err(|e| format!("A tool event's text: {e}"))?;
    Ok((json, rest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_packet_gives_back_its_text_and_bytes() {
        for text in ["", "{}", "{\"a\":\"é\"}", "12345678"] {
            let packet = pack(text, &[1, 2, 3]);
            let (json, rest) = unpack(&packet).unwrap();
            assert_eq!((json.trim_end(), rest), (text, &[1u8, 2, 3][..]));
            assert_eq!((packet.len() - rest.len()) % LENGTH_BYTES, 0);
        }
        assert!(unpack(&[1, 2]).is_err());
        assert!(unpack(&[9, 0, 0, 0, 0, 0, 0, 0, b' ']).is_err());
    }

    #[test]
    fn an_event_may_be_written_short() {
        let text = json!({"kind": "press", "position": [1., 2., 3.]});
        let event: ToolEvent = serde_json::from_value(text.clone()).unwrap();
        assert_eq!(event.position, Some([1., 2., 3.]));
        assert_eq!(serde_json::to_value(&event).unwrap(), text);
        let wrong = json!({"kind": "press", "positon": [1., 2., 3.]});
        assert!(serde_json::from_value::<ToolEvent>(wrong).is_err());
    }

    #[test]
    fn a_state_of_none_is_not_a_state_left_out() {
        let step = |v| serde_json::from_value::<ToolStep>(v).unwrap();
        assert_eq!(step(json!({})).state, None);
        assert_eq!(step(json!({"state": null})).state, Some(Value::Null));
    }

    #[test]
    fn plans_name_items_by_id_or_key() {
        let plan = json!([
            {"kind": "item", "key": "lamp", "type": "light.point"},
            {"kind": "channel", "key": "glow", "item": "lamp", "channel": "intensity", "value": 2},
            {"kind": "channel", "key": "up", "item": 7, "channel": "pos.Y", "value": 1.5},
            {"kind": "keep", "key": "body"},
        ]);
        let plan: Vec<PlanEntry> = serde_json::from_value(plan).unwrap();
        let items: Vec<_> = plan
            .iter()
            .filter_map(|entry| match entry {
                PlanEntry::Channel { item, .. } => Some(item.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(items, [ItemRef::New("lamp".into()), ItemRef::Scene(7)]);
        let unknown = json!({"kind": "erase", "key": "x"});
        assert!(serde_json::from_value::<PlanEntry>(unknown).is_err());
    }
}
