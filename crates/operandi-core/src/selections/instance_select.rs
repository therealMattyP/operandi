//! Select Source of Instance and Select Instances (spec IS-01..IS-24,
//! `instance-select-2026-12-21`). Both replace the item selection (or, with
//! `mode:add`, extend it) through `Command::SelectItems`, so the menu, keys,
//! scripts and the MCP bridge share one path. They work in
//! any selection mode and leave the mode alone (IS-13, IS-23).
use crate::{Command, Editor, Result, Scene};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

type Args = Map<String, Value>;

/// Whether the result goes into the selection (`mode:add`) or replaces it.
fn adds(a: &Args) -> Result<bool> {
    match a
        .get("mode")
        .and_then(|v| {
            v.as_str()
                .map(str::to_owned)
                .or_else(|| v.as_u64().map(|n| n.to_string()))
        })
        .as_deref()
    {
        None | Some("set" | "0") => Ok(false),
        Some("add" | "1") => Ok(true),
        Some(_) => Err("mode is set or add".into()),
    }
}

/// The `item` argument: an item id, or `None` to act on the selection.
fn item_arg(a: &Args, scene: &Scene) -> Result<Option<u64>> {
    let id = match a.get("item") {
        None | Some(Value::Null) => return Ok(None),
        Some(v) => v
            .as_u64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            .ok_or("item is an item id")?,
    };
    scene.item(id).ok_or("Missing item")?;
    Ok(Some(id))
}

/// `ids` without repeats, first occurrence kept.
fn dedup(ids: Vec<u64>) -> Vec<u64> {
    let mut seen = std::collections::HashSet::new();
    ids.into_iter().filter(|id| seen.insert(*id)).collect()
}

/// IS-11/IS-12: each selected instance becomes its source, the other
/// selected items stay; the kept ones come first, then the sources in the
/// order of their first instance.
pub fn sources_of(scene: &Scene, picked: &[u64]) -> Vec<u64> {
    let mut kept = Vec::new();
    let mut sources = Vec::new();
    for &id in picked {
        match scene.instance_source(id) {
            Some(source) => sources.push(source),
            None => kept.push(id),
        }
    }
    kept.extend(sources);
    dedup(kept)
}

/// IS-21/IS-22: every instance of each selected source, sources in
/// selection order and each one's instances in the order they were made.
pub fn instances_of(scene: &Scene, picked: &[u64]) -> Vec<u64> {
    let wanted: std::collections::HashSet<u64> = picked.iter().copied().collect();
    let mut made: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for item in scene.items.iter().filter(|i| i.instance_of.is_some()) {
        if let Some(source) = scene.instance_source(item.id)
            && wanted.contains(&source)
        {
            made.entry(source).or_default().push(item.id);
        }
    }
    let mut out = Vec::new();
    for id in picked {
        if let Some(list) = made.get_mut(id) {
            list.sort_unstable();
            out.append(list);
        }
    }
    dedup(out)
}

/// Whether Select Source of Instance can run on the selection (IS-10).
pub fn can_select_source(scene: &Scene) -> bool {
    scene
        .selected_items()
        .iter()
        .any(|&id| scene.instance_source(id).is_some())
}

/// Whether Select Instances can run on the selection (IS-20): some
/// selected item is a source. An instance alone doesn't reach its siblings.
pub fn can_select_instances(scene: &Scene) -> bool {
    let picked = scene.selected_items();
    !instances_of(scene, &picked).is_empty()
}

/// `select.itemSourceSelected`, `select.itemSource` and
/// `select.itemInstances`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let add = adds(a)?;
    let named = item_arg(a, &e.scene)?;
    let picked = e.scene.picked_items();
    let ids = match (name, named) {
        ("select.itemSource", None) => return Err("Give item:<instance>".into()),
        ("select.itemSource", Some(id)) => {
            let source = e.scene.instance_source(id).ok_or("Not an instance")?;
            vec![source]
        }
        ("select.itemSourceSelected", _) => {
            if !can_select_source(&e.scene) {
                return Err("Select an instance first".into());
            }
            sources_of(&e.scene, &picked)
        }
        (_, Some(id)) => instances_of(&e.scene, &[id]),
        (_, None) => instances_of(&e.scene, &picked),
    };
    if ids.is_empty() {
        return Err("The selection has no instances".into());
    }
    let mut order = if add {
        dedup(picked.into_iter().chain(ids).collect())
    } else {
        ids
    };
    // `SelectItems` makes its first id the primary item, the one picked
    // last, so the last of the result goes first to keep the pick order.
    order.rotate_right(1);
    Ok(Some(Command::SelectItems(order)))
}
