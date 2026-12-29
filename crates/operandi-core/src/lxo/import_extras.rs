//! Phase-1 import steps beside the modelling content: what the import
//! report says about item types it doesn't import, an item's eye from the
//! action layers, the render camera, and the records kept for kits
//! (kept.rs).
use super::Report;
use super::phase1::{Extras, RawItem, Value, scene_kind, text};
use crate::Scene;
use std::collections::{BTreeMap, BTreeSet};

/// One omission per item type the import leaves out; one note for the
/// types kept for kits.
pub(super) fn report_skipped(items: &BTreeMap<u32, RawItem>, report: &mut Report) {
    use super::transform_stack_import::{inverse_of, pivot_row};
    // A pivot's inverse comes in with its pivot.
    let inverses: BTreeSet<u32> = items
        .values()
        .filter(|i| pivot_row(i).is_some())
        .filter_map(inverse_of)
        .collect();
    let skipped: BTreeSet<&str> = items
        .values()
        .filter(|i| !inverses.contains(&i.id))
        .map(|i| i.kind.as_str())
        .filter(|k| {
            !scene_kind(k)
                && !matches!(*k, "translation" | "rotation" | "scale" | "shear")
                && !super::cameras_lights::handled(k)
                && !super::rig_import::handled(k)
        })
        .collect();
    let mut kept_kinds = Vec::new();
    for kind in skipped {
        if super::kept::kept_kind(kind) {
            kept_kinds.push(kind);
        } else {
            report.omit(format!("{kind} items (not modelling)"));
        }
    }
    if !kept_kinds.is_empty() {
        let n = items
            .values()
            .filter(|i| kept_kinds.contains(&i.kind.as_str()))
            .count();
        report.notes.push(format!(
            "{n} source item records were kept with the scene for kits ({} types: {})",
            kept_kinds.len(),
            kept_kinds.join(", ")
        ));
    }
}

fn action_text(layer: &super::actions::Layer, id: u32) -> Option<&str> {
    layer
        .records
        .get(&id)
        .and_then(|r| r.get("visible"))
        .and_then(|r| match &r.value {
            Some(Value::Text(t)) => Some(t.as_str()),
            _ => None,
        })
}

/// An item's eye (`visible`): the scene action's value wins over the setup
/// action's and the item's own (Modo keeps an eye switched in Animate mode
/// there; LXA-01 layer order). A mesh instance that sets none has its
/// source's: Modo shares the channels an instance doesn't change (a hidden
/// source hides its untouched instances, as the reference renders them).
pub(super) fn eye<'a>(
    id: u32,
    items: &'a BTreeMap<u32, RawItem>,
    extras: &'a Extras,
) -> Option<&'a str> {
    let eye_of = |id: u32| {
        action_text(&extras.actions.scene, id)
            .or_else(|| action_text(&extras.actions.setup, id))
            .or_else(|| items.get(&id).and_then(|i| text(i, "visible")))
    };
    let item = items.get(&id)?;
    eye_of(id).or_else(|| {
        (item.kind == "meshInst")
            .then(|| {
                item.links
                    .iter()
                    .find(|(graph, _, _)| graph == "source")
                    .and_then(|(_, source, _)| eye_of(*source))
            })
            .flatten()
    })
}

/// The render camera: the render item's first camera link (graph
/// shadeLoc), when that camera was imported (provisional: a render pass
/// can choose another one; a pass's camera isn't read yet).
pub(super) fn render_camera(items: &BTreeMap<u32, RawItem>, scene: &Scene) -> Option<u64> {
    items
        .values()
        .find(|i| i.kind == "polyRender")
        .and_then(|r| {
            r.links.iter().find(|(graph, target, _)| {
                graph == "shadeLoc" && items.get(target).is_some_and(|i| i.kind == "camera")
            })
        })
        .map(|(_, target, _)| u64::from(*target) + 1)
        .filter(|id| scene.items.iter().any(|i| i.id == *id))
}

/// What Operandi has no item or setting for, kept for kits (kept.rs).
pub(super) fn keep(scene: &mut Scene, items: &BTreeMap<u32, RawItem>, extras: &Extras) {
    let imported: BTreeSet<u32> = scene.items.iter().filter_map(|i| i.source_id).collect();
    scene.lxo_kept = super::kept::gather(
        items,
        &extras.clinks,
        &extras.envelopes,
        &extras.actions,
        &|id| imported.contains(&id).then(|| u64::from(id) + 1),
    );
}
