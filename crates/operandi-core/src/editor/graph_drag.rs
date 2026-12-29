//! A drag in a material graph (a value slid, a node or wire moved) is one
//! undo step, and Escape takes it back as if it never happened (J3).
//!
//! The first edit that changes something records a step; later edits of
//! the drag replace that step's result. Recording clears Redo and can push
//! the oldest step out, so the lists as they were are kept until the drag
//! is over: cancelling, or dragging back to where it began, puts them back.
use super::*;
use std::sync::Arc;

/// Where an edit stands in a mouse gesture. A gesture is one undo step
/// however many edits it sends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gesture {
    /// An edit of its own: a click, a typed value, a script's line.
    #[default]
    Once,
    /// The first edit of a drag.
    Start,
    /// A later edit of the drag that [`Gesture::Start`] began.
    Continue,
}

/// The drag going on in a material graph.
#[derive(Clone, PartialEq)]
pub(crate) struct GraphDrag {
    graph: u64,
    /// The name of its step: what it changes.
    label: String,
    /// The scene and the history as the drag found them.
    before: Scene,
    undo: Vec<Arc<Checkpoint>>,
    redo: Vec<Arc<Checkpoint>>,
    serial: u64,
    /// `History::history_mark` after its last edit: anything recorded
    /// since has ended the drag.
    seen: u64,
    /// The mark of its own step; `None` while the graph is as it was.
    step: Option<u64>,
}

impl Editor {
    /// The drag on `graph`, if it is still the last thing that happened.
    fn live_graph_drag(&self, graph: u64) -> Option<&GraphDrag> {
        let newest = self.history.undo.last().map(|c| c.mark);
        self.history.graph_drag.as_deref().filter(|d| {
            let expected = d.step.or(d.undo.last().map(|c| c.mark));
            d.graph == graph && d.seen == self.history.history_mark && newest == expected
        })
    }

    /// Makes `candidate`, `graph` after an edit named `label`, the scene,
    /// as `gesture` says.
    pub(crate) fn record_graph_edit(
        &mut self,
        graph: u64,
        gesture: Gesture,
        label: String,
        candidate: Scene,
    ) {
        let live = gesture == Gesture::Continue
            && self
                .live_graph_drag(graph)
                .is_some_and(|d| d.label == label);
        if !live {
            self.history.graph_drag = (gesture != Gesture::Once).then(|| {
                Arc::new(GraphDrag {
                    graph,
                    label: label.clone(),
                    before: self.scene.clone(),
                    undo: self.history.undo.clone(),
                    redo: self.history.redo.clone(),
                    serial: self.history.history_serial,
                    seen: self.history.history_mark,
                    step: None,
                })
            });
        }
        if candidate == self.scene {
            return;
        }
        let mut drag = self.history.graph_drag.take();
        if let Some(d) = drag.as_mut().filter(|d| d.step.is_some()) {
            if candidate.shader_tree == d.before.shader_tree {
                // Back where it began: no step, for as long as it is so.
                self.scene = candidate;
                self.drop_drag_step(d);
                Arc::make_mut(d).step = None;
            } else if let Some(last) = self.history.undo.last_mut().map(Arc::make_mut) {
                last.after = candidate.clone();
                self.scene = candidate;
                self.history.history_mark += 1;
            }
        } else {
            let before = std::mem::replace(&mut self.scene, candidate);
            self.record(label, before);
            let step = self.history.undo.last().map(|c| c.mark);
            if let Some(d) = drag.as_mut().map(Arc::make_mut) {
                d.step = step;
            }
        }
        if let Some(d) = drag.as_mut().map(Arc::make_mut) {
            d.seen = self.history.history_mark;
        }
        self.history.graph_drag = drag;
    }

    /// Takes the drag's own step out of the history, and gives back the
    /// steps that recording it cost.
    fn drop_drag_step(&mut self, drag: &GraphDrag) {
        self.history.undo = drag.undo.clone();
        self.history.redo = drag.redo.clone();
        self.history.history_serial = drag.serial;
        if let Some(n) = self.history.tool_steps.as_mut() {
            *n = n.saturating_sub(1);
        }
    }

    /// Escape during a drag on `graph`: the graph, Undo and Redo are as
    /// before it. Without a drag there is nothing to do.
    pub(crate) fn cancel_graph_drag(&mut self, graph: u64) -> Result<()> {
        let live = self.live_graph_drag(graph).cloned();
        if let Some(drag) = live.filter(|d| d.step.is_some()) {
            let ids = self
                .history
                .undo
                .last()
                .and_then(|c| c.identity_before.clone());
            let left = std::mem::replace(&mut self.scene, drag.before.clone());
            // As Undo does: the time and painted images stay (TK-05, PNT-11).
            crate::animation::keep_time(&left, &mut self.scene);
            crate::paint::carry_images(&left, &mut self.scene);
            if let Some(ids) = ids {
                self.identities.current = ids;
                self.identities.observe(&self.scene)?;
            }
            self.drop_drag_step(&drag);
        }
        self.history.graph_drag = None;
        Ok(())
    }
}
