//! The Mesh Stack level's groups on the Schematic's shared toolbar (node
//! graph plan 4.8, #1763; NG-452, NG-466): Arrange, Fit and the zoom.

use crate::nodes::schematic_level::FitWords;
use crate::*;
use operandi_core::stack_level::{self, StackGraph};

/// The toolbar's Fit group on a Mesh Stack level.
const FIT_WORDS: FitWords = FitWords {
    select_first: "Select nodes first",
    fit_selected: "Fit Selected: frame the selected nodes (Frame Selection)",
};

impl Operandi {
    /// Fit All, Fit Selected and the zoom on a stack level.
    pub(crate) fn stack_bar_frame(&mut self, ui: &mut Ui) {
        self.schematic.stack.shell.bar_frame(ui, &FIT_WORDS);
    }

    /// Arrange on a stack level: the selected nodes, or every node, go
    /// back to the automatic layout (NG-212d on a stack: their places are
    /// forgotten). A loose selection or falloff node keeps its place: it
    /// is only on the level because of it. `None` when nothing moves.
    pub(crate) fn stack_bar_arrange_line(&self) -> Option<String> {
        let item = self.schematic.stack.item?;
        let g = stack_level::build(&self.editor, item).ok()?;
        let selected = &self.schematic.stack.shell.selected;
        // A node with an elbowed wire counts as moved: Arrange lays the
        // wire out again too.
        let mut moved: std::collections::BTreeSet<&String> = g.layout.keys().collect();
        for w in &g.wires {
            if g.elbows.iter().any(|e| e.wire == w.elbow_key()) {
                moved.extend([&w.from, &w.to]);
            }
        }
        let keys: Vec<&str> = (moved.into_iter())
            .filter(|k| selected.is_empty() || selected.contains(*k))
            .filter(|k| !loose(&g, k))
            .map(String::as_str)
            .collect();
        (!keys.is_empty()).then(|| {
            format!(
                "operandi.meshStack.place item:{item} forget:{{{}}}",
                keys.join(",")
            )
        })
    }
}

/// A selection or falloff node no wire reaches: it leaves the level when
/// its place goes.
fn loose(g: &StackGraph, key: &str) -> bool {
    (key.starts_with("sel:") || key.starts_with("falloff:"))
        && !g.wires.iter().any(|w| w.from == key || w.to == key)
}
