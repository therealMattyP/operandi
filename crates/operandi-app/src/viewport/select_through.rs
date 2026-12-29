//! Select Through (Jason, 2026-12-19, from Greg's Discord ask): a global
//! switch. While it is on and Move, Rotate, Scale, Transform or Bridge is live,
//! the tool never has to be dropped to pick something else.
//!
//! Component modes (Jason, 2026-12-21): a press on the working mesh's
//! geometry (the mesh holding the selection) selects exactly as it does
//! with no tool on: a click picks, a drag paints more elements on, Shift
//! adds and Ctrl removes. Nothing moves. The tool moves the selection only
//! through its handles, or by a drag that starts off the working mesh
//! (empty space or another mesh), which keeps the selection. When the
//! selection drag ends the tool comes back on the new selection.
//! Bridge uses the same selection gesture; a press off its mesh applies
//! or adjusts the bridge (UIC-78, #1951).
//!
//! Item mode (unchanged, 2026-12-19): a plain press on an item that isn't
//! selected selects it and the same drag moves it; a press on a selected
//! item drags the selection; Shift or Ctrl add or remove (2026-12-20).
//!
//! A handle under the pointer always wins. In empty space Shift and Ctrl
//! keep their tool jobs.
//!
//! This deliberately differs from the reference, where a press on empty
//! space drops the tool in component modes (Jason, 2026-12-19: "lets
//! build it the way he wants"; 2026-12-21: "improvements over modo").
use super::pointer_press::Press;
use super::*;

pub(crate) enum SelectThroughTool {
    Transform(Tool),
    Bridge,
}

impl Operandi {
    /// Bridge is a numeric session, so it has no `Live` transform.
    pub(super) fn bridge_select_through_press(
        &mut self,
        press: Press,
    ) -> Option<input::GestureKind> {
        let bridge = self.editor.session.bridge.as_ref()?;
        let m = press.modifiers;
        let add_or_remove = !m.alt && !m.mac_cmd && (m.shift != m.ctrl);
        if !self.selection_preferences.select_through
            || !(m.is_none() || add_or_remove)
            || !matches!(self.editor.scene.selection.mode, Mode::Polygon | Mode::Edge)
        {
            return None;
        }
        let &(item, _) = self.click_hits(press.pos, press.r).first()?;
        if item != bridge.target {
            return None;
        }
        Some(self.select_through_paint(SelectThroughTool::Bridge, press))
    }

    /// The Select Through press, when it applies (see the module notes):
    /// component modes paint-select on the working mesh; Item mode picks
    /// an unselected item and starts the tool's drag on it, and Shift or
    /// Ctrl add or remove. None leaves the press to the tool.
    pub(super) fn select_through_press(
        &mut self,
        l: &operandi_core::Live,
        press: Press,
        continues: bool,
        screen_rule: bool,
    ) -> Option<input::GestureKind> {
        let m = press.modifiers;
        let add_or_remove = !m.alt && !m.mac_cmd && (m.shift != m.ctrl);
        if !self.selection_preferences.select_through
            || !(m.is_none() || add_or_remove)
            || !l.tool.transforms_items()
            || self.handle_hit(press.pos, press.r).is_some()
        {
            return None;
        }
        let &(item, hit) = self.click_hits(press.pos, press.r).first()?;
        if !self.editor.scene.selection.mode.is_item_selection() {
            // Off the working mesh the tool keeps the press.
            if !self.editor.scene.shown_active_meshes().contains(&item) {
                return None;
            }
            return Some(self.select_through_paint(SelectThroughTool::Transform(l.tool), press));
        }
        if add_or_remove {
            // Over an element only; in empty space Shift and Ctrl keep
            // their drag jobs (continue, constrain).
            self.select_through_pick(l.tool, press, m);
            return Some(input::GestureKind::Blocked);
        }
        if continues || self.hit_is_selected(item, hit) {
            return None;
        }
        if !self.select_through_pick(l.tool, press, egui::Modifiers::NONE) {
            // Only the active mesh picks here; the status line says why.
            return Some(input::GestureKind::Blocked);
        }
        let live = self.editor.session.live.clone()?;
        Some(self.live_transform_press(&live, press, false, screen_rule))
    }

    /// Component modes: the step made so far is kept, as a Drop keeps it,
    /// and the press starts the selection drag a press with no tool starts
    /// (click picks, drag paints, Shift adds, Ctrl removes). The release
    /// brings `tool` back (`select_through_resume`).
    fn select_through_paint(
        &mut self,
        tool: SelectThroughTool,
        press: Press,
    ) -> input::GestureKind {
        self.run(Command::Drop);
        self.run(Command::BeginSelection);
        self.select_press_hit = self.select_at(press.pos, press.r, press.modifiers);
        self.select_through_resume = Some(tool);
        input::GestureKind::Select
    }

    pub(super) fn resume_select_through(&mut self) {
        match self.select_through_resume.take() {
            Some(SelectThroughTool::Transform(tool)) => self.activate(tool),
            Some(SelectThroughTool::Bridge) => self.run(Command::ArmBridge),
            None => {}
        }
    }

    /// The step made so far is kept, as a Drop keeps it; the click (with
    /// `mods`: replace, Shift adds, Ctrl removes) is its own undo step,
    /// then `tool` starts again on the new selection. True when it picked.
    fn select_through_pick(&mut self, tool: Tool, press: Press, mods: egui::Modifiers) -> bool {
        self.run(Command::Drop);
        self.run(Command::BeginSelection);
        let picked = self.select_at(press.pos, press.r, mods);
        self.run(Command::EndSelection { cancel: false });
        self.activate(tool);
        picked
    }

    /// Whether `hit` on `item` is already part of the selection.
    fn hit_is_selected(&self, item: u64, hit: Component) -> bool {
        let s = &self.editor.scene.selection;
        match hit {
            Component::Item => s.item == Some(item) || s.also.contains(&item),
            Component::Vertex(v) => s.vertices_of(item).contains(&v),
            Component::Edge(a, b) => s.edges_of(item).contains(&(a.min(b), a.max(b))),
            Component::Polygon(f) => s.faces_of(item).contains(&f),
        }
    }

    /// The `Select Through` command: turns the switch on or off and saves
    /// it with the selection preferences.
    pub(crate) fn toggle_select_through(&mut self) {
        let p = &mut self.selection_preferences;
        p.select_through = !p.select_through;
        let on = p.select_through;
        self.status = format!("Select Through {}", if on { "on" } else { "off" });
        if let Err(error) = self
            .selection_preferences
            .save(&self.environment.paths().selection_preferences())
        {
            self.status = format!("Select Through changed; could not save it: {error}");
        }
    }
}
