//! Change Source of Instance: points mesh instances at a different source
//! mesh. Operandi's own addition; the reference app has no counterpart, so
//! the rules are ours (agreed with the maintainer, 2026-12-21):
//!
//! - The new source is the last-picked item (or `item:`); every other
//!   selected item that is an instance is re-pointed to it.
//! - The new source must be a mesh. An instance as new source means its own
//!   source, so there are never chains (IS-03 of the instance-select spec).
//! - Selected items that aren't instances are left alone, not converted.
//! - Each instance keeps its transform, name, parent and visibility, and
//!   shows the new source's mesh. One undo step.
use crate::{Command, Editor, Result, Scene};
use serde_json::{Map, Value};

type Args = Map<String, Value>;

/// The re-pointing planned for a selection: the source every listed
/// instance will have.
#[derive(Debug, PartialEq, Eq)]
pub struct SourceChange {
    pub source: u64,
    pub instances: Vec<u64>,
}

/// The id in `value` (a number or a numeric string).
fn id_of(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
}

/// What Change Source of Instance would do with `picked` (selection order,
/// the last the new source), or why it can't.
pub fn plan(scene: &Scene, new_source: u64, others: &[u64]) -> Result<SourceChange> {
    let item = scene.item(new_source).ok_or("Missing item")?;
    if !item.is_mesh() {
        return Err("The new source must be a mesh item".into());
    }
    // An instance picked as the source stands for its own source.
    let source = scene.instance_source(new_source).unwrap_or(new_source);
    let mut instances = Vec::new();
    // A set, not a search: a drawn button asks this every frame, and
    // thousands of instances can be selected.
    let mut seen: crate::fxhash::FxHashSet<u64> = Default::default();
    for &id in others {
        if id == new_source || !seen.insert(id) {
            continue;
        }
        match scene.instance_source(id) {
            Some(now) if now == source => {}
            Some(_) => instances.push(id),
            None => {}
        }
    }
    if instances.is_empty() {
        let any = others
            .iter()
            .any(|&id| id != new_source && scene.instance_source(id).is_some());
        return Err(if any {
            "Those items are already instances of that source".into()
        } else {
            "Select the instances, then the new source last".into()
        });
    }
    Ok(SourceChange { source, instances })
}

/// The plan for the current selection: the last picked item is the new
/// source, the rest of the selection are the instances.
pub fn plan_selection(scene: &Scene) -> Result<SourceChange> {
    let new_source = scene.selection.item.ok_or("Select the instances first")?;
    plan(scene, new_source, &scene.selected_items())
}

/// Whether the Item menu entry can run (a plan exists).
pub fn can_change_source(scene: &Scene) -> bool {
    plan_selection(scene).is_ok()
}

/// `item.instanceSource [item:<new source>] [items:<ids>]`.
pub fn run(e: &mut Editor, _name: &str, a: &Args) -> Result<Option<Command>> {
    e.require_idle()?;
    let source = match a.get("item").filter(|v| !v.is_null()) {
        Some(v) => id_of(v).ok_or("item is an item id")?,
        None => e.scene.selection.item.ok_or("Select the instances first")?,
    };
    let others: Vec<u64> = match a.get("items").and_then(Value::as_str) {
        Some(list) => list
            .split(',')
            .map(|s| s.trim().parse::<u64>().map_err(|_| "items are item ids"))
            .collect::<std::result::Result<_, _>>()?,
        None => e.scene.selected_items(),
    };
    let change = plan(&e.scene, source, &others)?;
    let before = e.scene.clone();
    for id in &change.instances {
        if let Some(item) = e.scene.item_mut(*id) {
            item.instance_of = Some(change.source);
        }
    }
    e.scene.sync_instances(None);
    e.record("Change Source of Instance".into(), before);
    Ok(None)
}
