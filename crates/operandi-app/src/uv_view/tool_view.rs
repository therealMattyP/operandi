//! Which view a transform tool works in, UV or 3D (UVH-01..09, measured
//! 2026-12-27; issue #2607).
//!
//! - Started with a key: the UV or 3D view under the pointer.
//! - Started with a button or menu, or with a key while the pointer is over
//!   a panel: the view that was clicked last. The wheel and a pointer that
//!   only rests on a view don't count.
//! - With the tool on, only a press in the other kind of view moves it over.
//!
//! Item mode isn't measured, nor are scripts, pies and the other tools that
//! run on UVs: those follow the active view as before
//! (`docs/questions/uv-or-3d-handles.md`).
use super::*;
use operandi_core::{CenterMode, Source};

#[derive(Default)]
pub(crate) struct ToolView {
    /// The view pressed last.
    clicked: Option<u32>,
    /// The view that decided for the tool that is on. `None`: the active
    /// view does.
    deciding: Option<u32>,
    /// A line that runs now turned a tool on.
    started: bool,
    /// The view under the pointer while a key's line runs.
    pub(crate) hovered: Option<u32>,
}

/// The tools the rule was measured for.
fn follows_a_view(tool: Tool) -> bool {
    matches!(
        tool,
        Tool::Move | Tool::Rotate | Tool::Scale | Tool::Transform | Tool::Tweak
    )
}

impl Operandi {
    fn view_is_open(&self, view: u32) -> bool {
        self.views.view_pane(view).is_some() || self.is_uv_editor(view)
    }

    /// The live tool, when it is one that stays in the view that decided.
    fn view_following_tool(&self) -> Option<Tool> {
        let live = self.editor.session.live.as_ref()?;
        let measured = live.base.selection.mode != Mode::Item && follows_a_view(live.tool);
        measured.then_some(live.tool)
    }

    /// Whether the open tool belongs in UV space, `active` being whether
    /// the active view is a UV view.
    pub(super) fn tool_belongs_in_uv(&mut self, active: bool) -> bool {
        if self.view_following_tool().is_none() {
            self.tool_view.deciding = None;
        }
        self.tool_view
            .deciding
            .filter(|&view| self.view_is_open(view))
            .map_or(active, |view| self.is_uv_view(view))
    }

    /// Whether the open tool's panel shows its UV rows (UVH-06).
    pub(crate) fn tool_shows_uv_rows(&self) -> bool {
        if self.view_following_tool().is_some() {
            self.uv_tool_live()
        } else {
            self.is_uv_view(self.active_view)
        }
    }

    /// A line is about to run; [`Self::tool_line_ran`] tells whether it
    /// turned a tool on.
    pub(crate) fn tool_line_starts(&mut self) {
        self.tool_view.started = false;
    }

    /// `run` turned a tool on.
    pub(crate) fn note_tool_started(&mut self) {
        self.tool_view.started = true;
    }

    /// UVH-02, UVH-03: a line from `source` ran. If it turned a transform
    /// tool on, the deciding view becomes the active one.
    pub(crate) fn tool_line_ran(&mut self, source: Source) {
        let hovered = self.tool_view.hovered.take();
        if !std::mem::take(&mut self.tool_view.started) || self.view_following_tool().is_none() {
            return;
        }
        let decides = match source {
            Source::Key => hovered.or(self.tool_view.clicked),
            Source::Button | Source::Menu => self.tool_view.clicked,
            _ => None,
        };
        let view = decides
            .filter(|&view| self.view_is_open(view))
            .unwrap_or(self.active_view);
        self.tool_view.deciding = Some(view);
        // Two views of one kind: the active one stays (not measured).
        let in_uv = self.is_uv_view(view);
        if in_uv != self.is_uv_view(self.active_view) {
            self.activate_view(view);
        }
        self.sync_uv_tool_space(in_uv);
    }

    /// UVH-05: `view` was pressed. An open transform tool moves over to it;
    /// what it did in the other space is kept as its own step, as when a
    /// press places the handles in 3D.
    pub(crate) fn tool_view_pressed(&mut self, view: u32) {
        self.tool_view.clicked = Some(view);
        let Some(tool) = self.view_following_tool() else {
            return;
        };
        self.tool_view.deciding = Some(view);
        let in_uv = self.is_uv_view(view);
        if in_uv == self.uv_tool_live() || (in_uv && !self.active_mesh_has_uvs()) {
            return;
        }
        self.keep_tool_step(tool);
        self.sync_uv_tool_space(in_uv);
    }

    pub(super) fn active_mesh_has_uvs(&self) -> bool {
        self.editor
            .scene
            .active()
            .is_some_and(|i| !i.mesh.read().as_read().uv_map_names().is_empty())
    }

    /// Ends what the open tool did so far and starts it again at 0.
    fn keep_tool_step(&mut self, tool: Tool) {
        let session = &self.editor.session;
        if session.live.as_ref().is_some_and(|l| l.applied) || session.last_transform_step.is_some()
        {
            self.run(Command::Drop);
            self.activate(tool);
        }
        self.clear_fields();
    }

    /// UVH-05: a click off the handles puts them at the click, with the
    /// values at 0, and leaves the selection alone. Only under Action
    /// Centers a 3D press places too (None and Automatic).
    pub(super) fn uv_place_tool_center(&mut self, r: Rect, uv: &UvView, p: Pos2) -> bool {
        let places = matches!(
            self.editor.action_context.center,
            CenterMode::None | CenterMode::Automatic
        );
        let Some(tool) = self.view_following_tool().filter(|&t| t != Tool::Tweak) else {
            return false;
        };
        let Some(pivot) = self.uv_tool_pivot().filter(|_| places) else {
            return false;
        };
        if !matches!(self.uv_handle_at(r, uv, pivot, p), Handle::Free) {
            return false;
        }
        self.keep_tool_step(tool);
        self.sync_uv_tool_space(true);
        self.run_ok(Command::SetActionCenter(uv.to_uv(r, p).extend(0.)))
    }
}

#[cfg(test)]
#[path = "tool_view_tests.rs"]
mod tests;
