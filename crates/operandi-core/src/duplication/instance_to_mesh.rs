//! Convert to Mesh: turns the selected mesh instances into independent
//! mesh items. Spec: instance-to-mesh-2026-12-21 (IM-01..IM-15).
//!
//! The item keeps its id, name, parent and place among its siblings,
//! visibility, transform and the material tags of its polygons (IM-04..06,
//! with the maintainer's recommendation for IM-07: the name never changes).
//! It holds its own copy of the source's geometry, so it looks as before
//! (IM-03); the source and its other instances are untouched (IM-09).
//! Only instances are converted, so the command can't change another
//! item's type (IM-14, recommendation). The converted items end up last in
//! the selection (IM-10). One undo step. Provisional: other references to
//! the item (constraints, channel links, animation) keep pointing at it,
//! as its id stays the same (IM-Q1 is unmeasured).
use crate::{Command, Editor, Result, Scene};
use serde_json::{Map, Value};

type Args = Map<String, Value>;

/// The refusal when nothing selected is an instance.
pub const NEEDS_INSTANCE: &str = "Select an instance to convert";

/// The instances among `ids`, in order.
pub fn instances_in(scene: &Scene, ids: &[u64]) -> Vec<u64> {
    ids.iter()
        .copied()
        .filter(|&id| scene.item(id).is_some_and(|i| i.instance_of.is_some()))
        .collect()
}

/// Whether the Item menu entry can run: some selected item is an instance.
pub fn can_convert(scene: &Scene) -> bool {
    !instances_in(scene, &scene.selected_items()).is_empty()
}

/// `item.instanceToMesh [items:<ids>]`.
pub fn run(e: &mut Editor, _name: &str, a: &Args) -> Result<Option<Command>> {
    e.require_idle()?;
    let picked = e.scene.picked_items();
    let named: Option<Vec<u64>> = match a.get("items").and_then(Value::as_str) {
        Some(list) => Some(
            list.split(',')
                .map(|s| s.trim().parse::<u64>().map_err(|_| "items are item ids"))
                .collect::<std::result::Result<_, _>>()?,
        ),
        None => None,
    };
    let from = named.as_deref().unwrap_or(&picked);
    let converted = instances_in(&e.scene, from);
    if converted.is_empty() {
        return Err(NEEDS_INSTANCE.into());
    }
    let before = e.scene.clone();
    let mark = e.history_mark();
    for id in &converted {
        // It takes a copy of the stack it showed (instance_stacks.rs).
        let stack = (e.scene.instance_stack_source(*id)).and_then(|s| s.mesh_stack.clone());
        // And of how its curves render (curve_render.rs).
        let curves = before.item(*id).and_then(|i| before.curve_rows(i));
        if let Some(item) = e.scene.item_mut(*id) {
            item.common.curves = curves.cloned().map(Box::new);
            if stack.is_some() {
                item.mesh_stack = stack;
            }
            // The mesh is already the source's, shared until either is edited.
            item.instance_of = None;
        }
    }
    e.record("Convert to Mesh".into(), before);
    // IM-10: the converted items end the selection; the rest keep their order.
    let mut order: Vec<u64> = picked
        .iter()
        .copied()
        .filter(|id| !converted.contains(id))
        .collect();
    order.extend(converted.iter().copied().filter(|id| picked.contains(id)));
    if !order.is_empty() {
        // `SelectItems` makes its first id the primary (last picked) item.
        order.rotate_right(1);
        e.dispatch(Command::SelectItems(order))?;
        e.amend_step_selection(mark);
    }
    Ok(None)
}
