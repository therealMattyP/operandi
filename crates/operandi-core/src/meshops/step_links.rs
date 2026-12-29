//! Mesh Stack steps whose items got new ids (`NewIds`): every link a step
//! holds (Curve Item, joints, sources, effector, falloffs, Selection rows)
//! follows the item it named.
use crate::mesh_stack::{MeshOp, OpKind};
use crate::meshblend::Recipe;
use crate::meshop_selection::SelKind;
use crate::meshop_selection_items::SelLink;
use crate::meshop_tool_chain::ChainLink;
use crate::meshop_types::FieldKind;
use crate::meshops::meshop_effector::{EFFECTOR_KEY, takes_effector};
use crate::meshops::meshop_effector_controls::CONTROLS_KEY;
use crate::meshops::meshop_lattice::LATTICE_ID;
use crate::scene_items::new_ids::NewIds;
use crate::{Item, Result, Scene};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Points the Mesh Stack links of the items that arrived from `source` at
/// the ids those items have in `scene`, and brings the selection items
/// they use.
pub(crate) fn carry(scene: &mut Scene, source: &Scene, ids: &NewIds) -> Result<()> {
    let selections = carry_selection_items(scene, source, ids);
    let selections = NewIds {
        map: &selections,
        whole_scene: ids.whole_scene,
    };
    // Only items that hold links are opened for change: on a scene with
    // thousands of items, opening each one costs more than the renumbering.
    let holds_links =
        |i: &&Item| i.mesh_stack.is_some() || i.falloff.as_ref().is_some_and(|f| f.group.is_some());
    let holders = source.items.iter().filter(holds_links);
    for new in holders.filter_map(|i| ids.map.get(&i.id)) {
        let Some(item) = scene.item_mut(*new) else {
            continue;
        };
        if let Some(rows) = item.falloff.as_mut().and_then(|f| f.group.as_mut()) {
            relink_falloffs(rows, ids);
        }
        for op in item.mesh_stack.iter_mut().flat_map(|s| &mut s.ops) {
            relink_step(op, ids, &selections)?;
        }
    }
    Ok(())
}

fn relink_step(op: &mut MeshOp, ids: &NewIds, selections: &NewIds) -> Result<()> {
    relink_falloffs(&mut op.falloffs, ids);
    relink_selection(&mut op.selection, selections);
    let def = op.kind.def();
    let (OpKind::Op { type_id, values }
    | OpKind::Placeholder {
        type_id, values, ..
    }) = &mut op.kind;
    if type_id == crate::meshblend::MESHBLEND_OP {
        return relink_blend(values, ids);
    }
    // A step no loaded kit knows: which of its values are links isn't known.
    let Some(def) = def else {
        return Ok(());
    };
    for field in def.fields() {
        // Two links aren't shown as fields, so their kind doesn't say.
        let hidden_link = (field.key == EFFECTOR_KEY && takes_effector(type_id))
            || (field.key == CONTROLS_KEY && type_id == LATTICE_ID);
        let is_link = hidden_link
            || matches!(
                field.kind,
                FieldKind::Item | FieldKind::AnyItem | FieldKind::Items | FieldKind::Locators
            );
        if is_link && let Some(value) = values.get_mut(field.key.as_ref()) {
            relink_value(value, ids);
        }
    }
    Ok(())
}

/// A link, or a list of them. A list keeps its length: a skin's joints
/// line up with its weight maps, a Lattice's controls with its grid.
fn relink_value(value: &mut Value, ids: &NewIds) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(|v| relink_value(v, ids)),
        _ => {
            if let Some(old) = value.as_u64() {
                *value = ids.link(old).into();
            }
        }
    }
}

fn relink_falloffs(rows: &mut Vec<ChainLink>, ids: &NewIds) {
    rows.retain_mut(|row| match ids.get(row.falloff) {
        Some(new) => {
            row.falloff = new;
            true
        }
        None => false,
    });
}

fn relink_selection(rows: &mut Vec<SelLink>, selections: &NewIds) {
    rows.retain_mut(|row| {
        // A row read from an old file still holds its own settings.
        if row.legacy.is_some() {
            return true;
        }
        match selections.get(row.item) {
            Some(new) => {
                row.item = new;
                true
            }
            None => false,
        }
    });
}

/// MeshBlend's sources, and the strip settings kept by the two sources a
/// strip lies between (`<lower id>-<higher id>-<number>`, meshblend/strips.rs).
fn relink_blend(values: &mut Value, ids: &NewIds) -> Result<()> {
    // Values that don't read stay as they are, like the rest of the step.
    let Ok(mut recipe) = serde_json::from_value::<Recipe>(values.clone()) else {
        return Ok(());
    };
    recipe.sources.retain_mut(|s| {
        ids.keep(&mut s.trims);
        s.item = ids.link(s.item);
        s.item != 0
    });
    for strip in &mut recipe.strips {
        let mut parts = strip.id.splitn(3, '-');
        let mut side = || ids.get(parts.next()?.parse().ok()?);
        if let (Some(a), Some(b)) = (side(), side())
            && let Some(number) = parts.next()
        {
            strip.id = format!("{}-{}-{number}", a.min(b), a.max(b));
        }
    }
    *values = serde_json::to_value(recipe).map_err(|e| e.to_string())?;
    Ok(())
}

/// Copies the selection items the arriving steps use into `scene`; returns
/// their new ids by old id.
fn carry_selection_items(scene: &mut Scene, source: &Scene, ids: &NewIds) -> BTreeMap<u64, u64> {
    let mut used = BTreeSet::new();
    for item in source.items.iter().filter(|i| ids.map.contains_key(&i.id)) {
        for op in item.mesh_stack.iter().flat_map(|s| &s.ops) {
            for row in op.selection.iter().filter(|r| r.legacy.is_none()) {
                source.selection_items.reach(row.item, &mut used);
            }
        }
    }
    let mut map = BTreeMap::new();
    for item in source.selection_items.items.iter() {
        if !used.contains(&item.id) {
            continue;
        }
        let taken = scene
            .selection_items
            .items
            .iter()
            .any(|i| i.name == item.name);
        let new = scene.selection_items.add(item.kind.clone());
        if !taken && let Some(copy) = scene.selection_items.get_mut(new) {
            copy.name = item.name.clone();
        }
        map.insert(item.id, new);
    }
    let selections = NewIds {
        map: &map,
        whole_scene: ids.whole_scene,
    };
    for new in map.values() {
        if let Some(SelKind::Group { rows, .. }) =
            scene.selection_items.get_mut(*new).map(|i| &mut i.kind)
        {
            relink_selection(rows, &selections);
        }
    }
    map
}
