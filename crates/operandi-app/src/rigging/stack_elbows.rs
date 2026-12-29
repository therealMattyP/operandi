//! Wire elbows on a Mesh Stack's graph (NG-130c, NG-135c), on its own
//! level and unfolded on a rig page: the rig's gestures
//! (`node_canvas/elbow_edit.rs`), saved with the stack in its level's page
//! units, so they follow the frame and read the same in both places.
use super::stack_frames::split;
use crate::node_canvas::elbow_edit::{ElbowEdit, PickedElbow, SavedWire, elbow_edit};
use crate::node_canvas::events::CanvasEvent;
use crate::node_canvas::model::CanvasModel;
use crate::*;
use operandi_core::rigging::schematic_elbows::stack_elbows_line;
use operandi_core::stack_level::StackGraph;

/// Whether canvas wire `id` is a wire of an unfolded stack, whose elbows
/// are the stack's. A stretch from the frame's bank is the rig's.
pub(super) fn is_stacks(id: &str) -> bool {
    split(id).is_some_and(|(_, key)| !key.starts_with("bank/") && !key.starts_with("link/"))
}

/// The elbows saved for wire `key`.
fn named(g: &StackGraph, key: &str) -> Option<Vec<[f32; 2]>> {
    let saved = g.elbows.iter().find(|e| e.wire == key);
    saved.map(|e| e.points.clone())
}

/// Wire `id` of the level, with its elbows.
fn saved(g: &StackGraph, id: &str) -> Option<SavedWire> {
    let key = super::stack_add::wire(g, id)?.elbow_key();
    let points = named(g, &key).unwrap_or_default();
    Some((key, points))
}

/// Puts each wire's saved elbows on it, and marks the picked one.
pub(super) fn fill(g: &StackGraph, picked: &PickedElbow, model: &mut CanvasModel) {
    for w in &mut model.wires {
        let Some((key, points)) = saved(g, &w.id) else {
            continue;
        };
        w.elbows = points;
        w.selected_elbow = picked
            .as_ref()
            .filter(|(k, i)| *k == key && *i < w.elbows.len())
            .map(|(_, i)| *i);
    }
}

/// The line clearing wire `id`'s elbows, when it has some (it is being
/// taken away).
pub(super) fn clear(g: &StackGraph, id: &str) -> Option<String> {
    let (key, points) = saved(g, id)?;
    (!points.is_empty()).then(|| stack_elbows_line(g.item, &key, &[]))
}

impl Operandi {
    /// An elbow's gesture on the level; true for an event handled here.
    pub(super) fn stack_elbow_event(
        &mut self,
        g: &StackGraph,
        event: &CanvasEvent,
        lines: &mut Vec<String>,
    ) -> bool {
        let state = &mut self.schematic.stack;
        let at = Some(state.shell.pointer_page);
        let picked = &mut state.shell.selected_elbow;
        let edit = elbow_edit(event, picked, at, |id| saved(g, id), |key| named(g, key));
        if let ElbowEdit::Set(key, points) = &edit {
            lines.push(stack_elbows_line(g.item, key, points));
        }
        if edit != ElbowEdit::None && matches!(event, CanvasEvent::Clicked(_)) {
            state.shell.select_only(None, None);
        }
        edit != ElbowEdit::None
    }
}
