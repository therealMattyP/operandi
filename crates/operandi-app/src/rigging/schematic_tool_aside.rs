//! A tool left on in the viewport doesn't block the Schematic (UIC-307:
//! tools aren't modal). The app refuses a headless command line while a
//! tool is on, which is meant for scripts and the MCP bridge; a graph
//! gesture is the person's own, so the tool's work is kept as its own undo
//! step, the gesture runs, and the tool starts again on what is selected
//! now, as core's `tool_yield.rs` does for commands. A task that can't be
//! set aside (a Pen draft, most tool presets) still refuses, and the graph says
//! why (Sylvain's QA, 2026-12-27: nodes jumped back with no reason shown).
use crate::*;
use operandi_core::command_registry;

/// What a batch of graph lines did with the open tool.
pub(crate) enum ToolAside {
    /// No tool in the way.
    Free,
    /// Set aside: what starts it again, and the falloff a tool preset had
    /// (Soft Drag's circle size), which starting it would reset.
    Aside(Box<Command>, Option<Falloff>),
    /// It couldn't be set aside: the lines are refused.
    InTheWay,
}

impl Operandi {
    /// Whether a line is refused while a tool is on. Picking items isn't
    /// while Move, Rotate, Scale or Transform works on items: those follow
    /// the selection (`headless_command`).
    fn tool_refuses(&self, line: &str) -> bool {
        let first = line.split_whitespace().next().unwrap_or("");
        let follows = self.editor.scene.selection.mode == Mode::Item
            && self
                .editor
                .session
                .live
                .as_ref()
                .is_some_and(|l| l.tool.transforms_items());
        command_registry::find(first).is_some_and(|e| {
            e.flags.headless && !(follows && e.flags.allowed_during_transform_tool)
        })
    }

    /// Sets the open tool aside when it would refuse one of `lines`. Give
    /// the answer to [`Self::graph_tool_back`] once they ran.
    pub(crate) fn graph_tool_aside(&mut self, lines: &[String]) -> ToolAside {
        if !self.editor.session.has_active_task()
            || self.editor.session.active_task() == Some(operandi_core::ActiveTask::ChannelHaul)
            || !lines.iter().any(|l| self.tool_refuses(l))
        {
            return ToolAside::Free;
        }
        let Some(restart) = self.editor.restart_command() else {
            return ToolAside::InTheWay;
        };
        let falloff = matches!(restart, Command::ActivatePreset(_))
            .then_some(self.editor.spatial_falloff)
            .flatten();
        self.run(Command::Drop);
        if self.editor.session.has_active_task() {
            return ToolAside::InTheWay;
        }
        ToolAside::Aside(Box::new(restart), falloff)
    }

    /// Starts the tool set aside again, keeping what the lines reported;
    /// with nothing to work on it stays dropped. Says why when the tool
    /// was in the way.
    pub(crate) fn graph_tool_back(&mut self, aside: ToolAside) {
        match aside {
            ToolAside::Free => {}
            ToolAside::Aside(restart, falloff) => {
                let (status, failure) = (self.status.clone(), self.last_failure.take());
                if self.run_ok(*restart) && falloff.is_some() {
                    self.editor.spatial_falloff = falloff;
                }
                self.status = status;
                self.last_failure = failure;
            }
            ToolAside::InTheWay => {
                self.schematic.note = Some(crate::unavailable::TOOL_ACTIVE.to_owned());
            }
        }
    }
}
