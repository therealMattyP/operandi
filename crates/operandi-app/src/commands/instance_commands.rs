//! When the instance commands can run (UIC-223): the Duplicate tab's
//! Instances rows and the Item Operations menu grey from the same answers.
use super::command_handlers::Commands;
use crate::Operandi;
use operandi_core::command_runtime::{CommandState, StateHandler};
use operandi_core::{instance_select, instance_source, instance_to_mesh};

pub(crate) const SELECT_SOURCE: &str = "select.itemSourceSelected";
pub(crate) const SELECT_INSTANCES: &str = "select.itemInstances";
pub(crate) const CHANGE_SOURCE: &str = "item.instanceSource";
pub(crate) const CONVERT_TO_MESH: &str = "item.instanceToMesh";

fn greyed(unavailable: Option<String>) -> CommandState {
    CommandState {
        unavailable,
        ..CommandState::default()
    }
}

fn needs(ok: bool, why: &str) -> Option<String> {
    (!ok).then(|| why.to_owned())
}

/// A line that names its items (`item:7`) doesn't depend on the selection.
fn on_selection(rest: &str, why: impl FnOnce() -> Option<String>) -> Option<String> {
    if rest.trim().is_empty() { why() } else { None }
}

/// The two commands that change items wait for the active tool, as the
/// commands themselves do.
fn idle(a: &Operandi) -> Option<String> {
    a.editor.require_idle().err()
}

pub(crate) fn answers(r: &mut Commands) {
    let rows: [(&str, StateHandler<Operandi>); 4] = [
        // IS-10
        (SELECT_SOURCE, |a, c| {
            greyed(on_selection(c.rest, || {
                needs(
                    instance_select::can_select_source(&a.editor.scene),
                    "Select an instance first",
                )
            }))
        }),
        // IS-20
        (SELECT_INSTANCES, |a, c| {
            greyed(on_selection(c.rest, || {
                needs(
                    instance_select::can_select_instances(&a.editor.scene),
                    "Select an item that has instances",
                )
            }))
        }),
        (CHANGE_SOURCE, |a, c| {
            greyed(idle(a).or_else(|| {
                on_selection(c.rest, || {
                    instance_source::plan_selection(&a.editor.scene).err()
                })
            }))
        }),
        // IM-14
        (CONVERT_TO_MESH, |a, c| {
            greyed(idle(a).or_else(|| {
                on_selection(c.rest, || {
                    needs(
                        instance_to_mesh::can_convert(&a.editor.scene),
                        instance_to_mesh::NEEDS_INSTANCE,
                    )
                })
            }))
        }),
    ];
    for (name, state) in rows {
        r.answer(name, state).unwrap_or_else(|e| panic!("{e}"));
    }
}
