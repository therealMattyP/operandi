//! Structural route for Mode only. An attemptable route does not certify field
//! confirmation, Drop, geometry, identity validation or publication success.
use crate::{Command, Editor, Mode, Result, SelectionOperation, Tool};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeRouteEligibility {
    /// Nothing is open: the mode changes at once.
    Direct,
    /// A tool is open. Changing mode drops it first, like picking another
    /// tool does (Jason, 2026-11-05): one keypress, two results. A click on
    /// a mode's button can keep the tool on instead (mode_button.rs).
    DropsToolFirst,
}
impl Editor {
    /// Pure observation, freshly repeated by execution. The target mode does
    /// not alter the route, even when it equals the current mode.
    pub fn mode_route_eligibility(&self) -> ModeRouteEligibility {
        if self.session.has_active_task() || self.i2_active() {
            ModeRouteEligibility::DropsToolFirst
        } else {
            ModeRouteEligibility::Direct
        }
    }
    pub(crate) fn dispatch_mode(&mut self, mode: Mode) -> Result<()> {
        match self.mode_route_eligibility() {
            ModeRouteEligibility::DropsToolFirst => self.drop_tool_then(Command::Mode(mode)),
            ModeRouteEligibility::Direct => {
                let before = self.scene.clone();
                self.scene.selection.mode = mode;
                if mode != Mode::Polygon {
                    self.uv_tear_off = false;
                }
                // Any mode button leaves a tag selection mode.
                self.scene.selection.tag = None;
                self.record_mode_switch(mode.label(), before);
                self.revision = self.revision.wrapping_add(1);
                Ok(())
            }
        }
    }

    /// The same rule as picking another tool: Drop keeps the open tool's
    /// work as its own undo step, then `cmd` changes the mode. Both run on
    /// a staged copy, so a Drop that fails (a field error, a Pen draft too
    /// short) leaves the tool, scene and history as they were and reports
    /// why.
    pub(crate) fn drop_tool_then(&mut self, cmd: Command) -> Result<()> {
        let mut staged = Box::new(self.clone());
        staged.dispatch(Command::Drop)?;
        if staged.session.has_active_task() || staged.i2_active() {
            return Err("Finish the current tool before changing mode".into());
        }
        staged.dispatch(cmd)?;
        *self = *staged;
        Ok(())
    }

    /// MST-01, 02 (#2472): Convert, to points, edges, polygons or the
    /// boundary, closes an open bevel tool, keeps the bevel and converts
    /// what it left selected, so the new selection shows at once. Every
    /// other tool stays on over it (UIC-306, 307).
    pub(crate) fn convert_drops_tool(&self, cmd: &Command) -> bool {
        let bevels = |live: &crate::Live| matches!(live.tool, Tool::Bevel | Tool::EdgeBevel);
        let converts = matches!(
            cmd,
            Command::Selection(
                SelectionOperation::Convert(_)
                    | SelectionOperation::Boundary
                    | SelectionOperation::BoundaryAdd
                    | SelectionOperation::BoundaryEdges
            )
        );
        converts
            && self.restart_command().is_some()
            && self.session.live.as_ref().is_some_and(bevels)
    }

    /// Switching the selection mode is an undo step of its own, like any
    /// other: it clears Redo (UDM-01, 02, 04, 06; Jason, 2026-12-23).
    /// Choosing the mode that is already on adds none (UDM-05: not copied).
    fn record_mode_switch(&mut self, mode: &str, before: crate::Scene) {
        let (now, was) = (&self.scene.selection, &before.selection);
        if now.mode != was.mode || now.tag != was.tag {
            self.record(format!("Selection Mode: {mode}"), before);
        }
    }

    /// `EnterTagMode`: a polygon tag mode, with `convert` turning the
    /// selection of the mode we came from into whole regions. One undo
    /// step for both.
    pub(crate) fn dispatch_tag_mode(&mut self, convert: bool) -> Result<()> {
        let kind = self.polygon_tag_kind;
        // An open tool is dropped first, as by any mode button.
        if self.mode_route_eligibility() == ModeRouteEligibility::DropsToolFirst {
            let mode = self.scene.selection.mode;
            self.dispatch_mode(mode)?;
        }
        let before = self.scene.clone();
        if let Err(e) = self.scene.enter_tag_mode(kind, convert) {
            self.scene = before;
            return Err(e);
        }
        if convert && self.scene.selection.faces != before.selection.faces {
            self.record_selection("Convert to Tags".into(), before);
        } else {
            self.record_mode_switch(kind.label(), before);
        }
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
}
