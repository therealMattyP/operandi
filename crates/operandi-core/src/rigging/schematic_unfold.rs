//! Mesh Stacks unfolded on a Schematic page (NG-465):
//! `operandi.graph.unfold` marks mesh nodes on a page so their stack is
//! drawn in a frame under them, where it edits as in its own tab. A
//! layout flag of the page, like a pin (schematic_pin.rs); the stack
//! itself doesn't change.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use crate::rigging::schematic_layout::Metrics;
use crate::rigging::schematic_pages::{self, PageId, Placement};
use crate::{Editor, Scene};

type Args = Map<String, Value>;

/// Whether `key` names an item whose Mesh Stack has a step: the nodes
/// that can unfold (the same ones with a go-in mark, plan 4.1).
pub fn can_unfold(scene: &Scene, key: &str) -> bool {
    key.strip_prefix("item:")
        .and_then(|id| id.parse::<u64>().ok())
        .and_then(|id| scene.item(id))
        .and_then(|i| i.mesh_stack.as_ref())
        .is_some_and(|s| !s.ops.is_empty())
}

/// The nodes unfolded on workspace `ws` whose stack can still be shown.
pub fn unfolded(scene: &Scene, ws: u64) -> BTreeSet<String> {
    scene
        .animation
        .rig
        .workspaces
        .iter()
        .filter(|w| w.id == ws)
        .flat_map(|w| &w.nodes)
        .filter(|n| n.unfolded && can_unfold(scene, &n.key))
        .map(|n| n.key.clone())
        .collect()
}

/// `operandi.graph.unfold`: unfolds, folds or toggles the named mesh
/// nodes' stacks on a page, one undo step. Toggle unfolds them all
/// unless they all are unfolded.
pub fn run(e: &mut Editor, _: &str, a: &Args) -> Result<Option<crate::Command>, String> {
    let ws = schematic_pages::workspace_arg(e, a)?;
    let keys = schematic_pages::node_keys(e, a)?
        .filter(|k| !k.is_empty())
        .ok_or("Give nodes (mesh node keys, comma-separated: item:3,item:7)")?;
    let view = schematic_pages::page(&e.scene, PageId::Saved(ws), &Metrics::default());
    if let Some(k) = keys.iter().find(|k| !view.positions.contains_key(*k)) {
        return Err(format!("{k} isn't on workspace {ws}"));
    }
    let open = unfolded(&e.scene, ws);
    let on = match a.get("on").and_then(Value::as_str).unwrap_or("toggle") {
        "true" => true,
        "false" => false,
        "toggle" => !keys.iter().all(|k| open.contains(k)),
        other => return Err(format!("on is true, false or toggle, not \"{other}\"")),
    };
    if on && let Some(k) = keys.iter().find(|k| !can_unfold(&e.scene, k)) {
        return Err(format!("{k} has no Mesh Stack to unfold"));
    }
    let label = if on {
        "Unfold Mesh Stack"
    } else {
        "Fold Mesh Stack"
    };
    e.anim_step(label, |e| {
        let w = schematic_pages::workspace_mut(&mut e.scene, ws);
        let mut changed = false;
        for k in &keys {
            match w.nodes.iter_mut().find(|n| &n.key == k) {
                Some(n) if n.unfolded == on => {}
                Some(n) => {
                    n.unfolded = on;
                    changed = true;
                }
                // A node laid out but never saved gets its place now, so
                // the frame opens under it where it is.
                None if on => {
                    let [x, y] = view.positions[k];
                    w.nodes.push(Placement {
                        key: k.clone(),
                        x,
                        y,
                        unfolded: true,
                        ..Default::default()
                    });
                    changed = true;
                }
                None => {}
            }
        }
        Ok(changed)
    })?;
    Ok(None)
}
