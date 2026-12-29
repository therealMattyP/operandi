//! The undo history an `Editor` owns (untangle E2): undo and redo steps,
//! the marks and counters that tell steps apart, the command records
//! waiting for the next step, and the limits the app sets. Recording and
//! replaying steps needs the scene, so those methods stay on `Editor`
//! (editor/history.rs); this is only the state.
use crate::Checkpoint;
use std::sync::Arc;

#[derive(Clone, Default, PartialEq)]
pub struct History {
    /// The start of a falloff edit still being previewed (UIC-53).
    pub(crate) falloff_edit: Option<std::sync::Arc<crate::editor::falloff_history::FalloffEdit>>,
    /// Undo and redo steps, shared: the editor is copied for every command
    /// (identity_editor.rs stages each one), and copying each step's two
    /// scenes made a command in a 100,000-item scene take seconds. Change a
    /// step with `Arc::make_mut` (scene-budget, 2026-11-20).
    pub undo: Vec<std::sync::Arc<Checkpoint>>,
    pub redo: Vec<std::sync::Arc<Checkpoint>>,
    /// While set, undo steps recorded under this gesture id fold into one
    /// (a colour drag across several items and frames is one step). The
    /// app sets it around a gesture's commands and clears it after.
    pub undo_fold: Option<u64>,
    /// Steps recorded since the active tool was activated, for tools that
    /// keep running through Undo/Redo (`mid_tool_undo.rs`). `None` when no
    /// such tool is active or its activation isn't known (re-armed by Undo).
    pub tool_steps: Option<usize>,
    /// Redo depth when the active tool started; leaving the tool drops the
    /// steps undone above it.
    pub tool_redo_floor: Option<usize>,
    /// Counts recorded document steps, to tell a tweak from an Apply.
    pub history_serial: u64,
    /// Counts every change recording makes to the undo history: a new
    /// step, a later edit folded into the newest one, or a selection change
    /// joining a selection group (`recorded_since`). Unlike `undo.len()`, it
    /// still moves once Max Undo Level trims the oldest step.
    pub history_mark: u64,
    /// Selection changes merged into the newest undo step so far; 0 when
    /// that step is not a selection group.
    pub selection_run: u32,
    /// Command records waiting for the next undo step (UIC-226): the app
    /// adds a line before running it, and a tool session's lines (tool on,
    /// `tool.attr`) wait here until its drop. The next recorded step takes
    /// them all; the app drops them when no step came of them.
    pub pending_records: crate::StepRecords,
    /// Undo preferences (Max Undo Level, selection grouping); set by the app.
    pub settings: crate::HistorySettings,
    /// The undo memory budget in bytes; `None` is `UNDO_MEMORY_BUDGET`.
    pub undo_memory_budget: Option<usize>,
    /// How many old undo steps the memory budget has dropped so far, so
    /// the app and scripts can say so (#1964). Never saved.
    pub memory_dropped: usize,
    /// Set while a multi-mesh command records one step per mesh that it
    /// then joins into one (multi_tools.rs): trimming in between would
    /// shift the steps it is about to join (Astra P9-001).
    pub undo_trim_paused: bool,
    /// The `history_mark` where a script that is running now began: its
    /// steps become one step when it ends, so the limits treat them as one
    /// and join its oldest steps instead of dropping them (GitHub #2219).
    /// Set only while the script is being answered (`Script::pump`).
    pub open_group: Option<u64>,
    /// The mark of the newest step a limit has dropped, so whoever holds an
    /// older mark can tell that Undo no longer reaches back to it.
    pub dropped_mark: u64,
    /// The lines a command ran as its parts (a `graph.*` edit's rig
    /// lines, NG-353), for the app to record as that command's
    /// sub-commands (UIC-227). The app takes them after every line;
    /// nothing else reads them and they are never saved.
    pub ran_lines: Vec<String>,
    /// The line a command asks to be recorded as instead of the one typed
    /// (a `graph.*` edit that named nodes is recorded with their keys,
    /// NG-362a). The app takes it after every line; never saved.
    pub recorded_as: Option<String>,
    /// The drag going on in a material graph, with the history as it found
    /// it (editor/graph_drag.rs).
    pub(crate) graph_drag: Option<Arc<crate::editor::graph_drag::GraphDrag>>,
}

impl History {
    /// Whether recording changed the undo history since `mark`: a new step,
    /// an edit folded into the newest one, or a joined selection change.
    pub fn recorded_since(&self, mark: u64) -> bool {
        self.history_mark != mark
    }
    /// How many undo steps are newer than `mark` (still in the history).
    pub fn steps_since(&self, mark: u64) -> usize {
        self.undo.iter().rev().take_while(|c| c.mark > mark).count()
    }
    /// Local Extrude anchors to scene edits. A falloff-only step can
    /// temporarily change the context required for a parked stage's Redo.
    pub(crate) fn scene_step_count(&self) -> usize {
        self.undo
            .iter()
            .filter(|step| step.falloff.is_none() || step.before != step.after)
            .count()
    }

    /// Max Undo Level: drops the oldest steps past it (at least one step
    /// is always allowed). An open group counts as the one step it will be,
    /// and keeps up to the same number of steps of its own meanwhile.
    pub(crate) fn trim_to_max_undo_level(&mut self) {
        let most = self.settings.max_undo_level.max(1);
        let own = self.open_group_steps();
        let older = self.undo.len() - own;
        self.drop_oldest(older.saturating_sub(most - own.min(1)));
        self.join_oldest_of_group(own.saturating_sub(most));
    }
    /// How many of the newest steps belong to the open group.
    pub(crate) fn open_group_steps(&self) -> usize {
        self.open_group.map_or(0, |mark| self.steps_since(mark))
    }
    /// Drops the `count` oldest steps.
    pub(crate) fn drop_oldest(&mut self, count: usize) {
        if let Some(last) = self.undo.drain(..count).next_back() {
            self.dropped_mark = self.dropped_mark.max(last.mark);
        }
    }
    /// Joins the open group's oldest step with the `count` after it.
    pub(crate) fn join_oldest_of_group(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        let at = self.undo.len() - self.open_group_steps();
        let cap = self.settings.max_sub_commands as usize;
        let later: Vec<_> = self.undo.drain(at + 1..=at + count).collect();
        let first = Arc::make_mut(&mut self.undo[at]);
        for step in later {
            first.join(Arc::unwrap_or_clone(step), cap);
        }
    }
}

impl Checkpoint {
    /// Makes this step also do what `next`, the step right after it, did,
    /// keeping at most `cap` command records.
    pub(crate) fn join(&mut self, next: Checkpoint, cap: usize) {
        self.records.extend_capped(next.records.0, cap);
        self.after = next.after;
        self.identity_after = next.identity_after;
        if let Some(later) = next.falloff {
            match &mut self.falloff {
                Some(change) => change.after = later.after,
                None => self.falloff = Some(later),
            }
        }
    }
}
