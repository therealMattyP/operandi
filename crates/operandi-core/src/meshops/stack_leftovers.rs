//! What a Mesh Stack step leaves in the scene besides its row: its values
//! are channels of the mesh (`op<id>.<key>`, meshop_channels.rs), so keys,
//! rig links, modifiers, locks, hauls, channel sets and Schematic ports can
//! name them. They go with the step. A mesh whose last step is deleted
//! numbers its next steps from 1 again, so a leftover would otherwise act
//! on a new step.

use crate::Scene;
use crate::animation::ChannelKey;

/// Whether `channel` is a value of one of the steps `ops`.
fn of_step(channel: &str, ops: &[u64]) -> bool {
    channel
        .strip_prefix("op")
        .and_then(|rest| rest.split_once('.'))
        .and_then(|(id, _)| id.parse().ok())
        .is_some_and(|id| ops.contains(&id))
}

/// Takes everything naming a value of mesh `item`'s steps `ops` out of the
/// scene.
pub(crate) fn forget_steps(scene: &mut Scene, item: u64, ops: &[u64]) {
    let gone = |k: &ChannelKey| k.item == item && of_step(&k.channel, ops);
    forget_wires(scene, item, ops);
    let a = &mut scene.animation;
    a.channels.retain(|k, _| !gone(k));
    a.shadows.retain(|k, _| !gone(k));
    a.locked.retain(|k| !gone(k));
    a.hauls.retain(|k, _| !gone(k));
    a.actors.forget(gone);
    for set in &mut a.channel_sets {
        set.members.retain(|k| !gone(k));
    }
    let maps = &mut a.rig.node_maps;
    for m in maps.iter_mut().filter(|m| m.item == item) {
        m.inputs.retain(|c| !of_step(c, ops));
        m.outputs.retain(|c| !of_step(c, ops));
    }
    maps.retain(|m| m.item != item || !(m.inputs.is_empty() && m.outputs.is_empty()));
}

/// Links into or out of the steps go; a modifier stays and loses that
/// input or output, as when its wire is deleted (RG-72).
fn forget_wires(scene: &mut Scene, item: u64, ops: &[u64]) {
    let mut wires: Vec<(u64, String)> = Vec::new();
    for p in &scene.animation.rig.pieces {
        let named = |name: &str| p.names.get(name).is_some_and(|c| of_step(c, ops));
        let drives = p.item == item && named("driven");
        if p.kind == "link" {
            if drives || p.targets.first() == Some(&item) && named("driver") {
                wires.push((p.id, "out".into()));
            }
        } else if p.kind.starts_with("mod.") {
            if drives {
                wires.push((p.id, "out".into()));
            }
            wires.extend(
                crate::rig::modifier_inputs(p)
                    .into_iter()
                    .filter(|(_, k)| k.item == item && of_step(&k.channel, ops))
                    .map(|(name, _)| (p.id, name)),
            );
        }
    }
    for (piece, port) in wires {
        // Each wire was just read from its piece, so it is there to remove.
        let removed = crate::rigging::rig_commands::unwire(scene, piece, &port);
        debug_assert!(removed.is_ok(), "{removed:?}");
    }
}
