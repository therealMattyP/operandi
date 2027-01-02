//! Which drag changes a Mesh Stack operation's number (MSH-11), for the
//! mouse icon on the number's row. The drags themselves are the
//! `[[meshop]]` rows of `presets/factory-hauls.toml`.
use crate::Scene;
use crate::animation::ChannelKey;
use crate::haul::{self, Slot};
use crate::meshop_effector_settings as settings;

/// The slot `[[meshop]]` gives value `key` of operation type `type_id`.
fn factory_slot(type_id: &str, key: &str) -> Option<Slot> {
    let row = haul::meshop_row(type_id)?;
    haul::overrides::SLOTS
        .into_iter()
        .find(|s| row.pair(s.button).get(s.axis).iter().any(|k| k == key))
}

/// The slot the drag table gives channel `key`, when it is a number of a
/// Mesh Stack operation or of a deformer's effector (MSH-11: its row
/// shows it).
pub fn channel_slot(scene: &Scene, key: &ChannelKey) -> Option<Slot> {
    if let Some(name) = key.channel.strip_prefix(settings::CHANNEL_PREFIX) {
        return factory_slot(&settings::kind_of(scene, key.item)?, name);
    }
    let (op, name) = key.channel.strip_prefix("op")?.split_once('.')?;
    let op: u64 = op.parse().ok()?;
    let ops = &scene.item(key.item)?.mesh_stack.as_ref()?.ops;
    let kind = &ops.iter().find(|o| o.id == op)?.kind;
    let name = crate::meshops::step_rings::ring_field(kind.type_id(), name).unwrap_or(name);
    factory_slot(kind.type_id(), name)
}
