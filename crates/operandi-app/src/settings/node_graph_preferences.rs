//! Preferences › Node Graph (node graph spec page 02, NG-44; page 04,
//! NG-212f): the flow and node display a new rig page starts with, and
//! Arrange's safe zone. Saved in the UI preferences file (`ui_preferences.rs`), never in
//! the scene; changing them moves nothing on pages already made. Each
//! page keeps its own flow, set with the Flow buttons of the node graph's
//! toolbar (NG-156).

use crate::ui_preferences::UiPreferences;

/// The safe zone's range, in page units (NG-212f; the toolbar's field).
pub(crate) const SAFE_ZONE_RANGE: std::ops::RangeInclusive<u16> = 4..=200;

impl crate::Operandi {
    /// Preferences › Node Graph.
    pub(crate) fn node_graph_page(&mut self, ui: &mut eframe::egui::Ui) {
        let before = self.ui_preferences;
        let p = &mut self.ui_preferences;
        let d = UiPreferences::default();
        use crate::form::{Unit, rows};
        rows::section(ui, "Default Flow", false, |ui| {
            rows::choice_d(
                ui,
                "Rig Flow",
                &mut p.rig_vertical,
                &d.rig_vertical,
                &[(false, "→ Horizontal"), (true, "↓ Vertical")],
                "The flow a new rig page starts with. Each page then keeps its own, \
                 changed with the Flow buttons of the node graph's toolbar, which \
                 arrange the whole page along it",
            );
            rows::note(
                ui,
                "Mesh Stack graphs flow left to right for now. Changing a default \
                 doesn't change graphs already made.",
            );
        });
        rows::section(ui, "Default Nodes", false, |ui| {
            rows::choice_d(
                ui,
                "Rig Nodes",
                &mut p.graph_compact,
                &d.graph_compact,
                &[(true, "Compact"), (false, "Expanded")],
                "How a new rig page draws its nodes. Each page then keeps its own, \
                 changed with the Nodes buttons of the node graph's toolbar",
            );
        });
        rows::section(ui, "Arrange", false, |ui| {
            rows::number_d(
                ui,
                "Safe Zone",
                &mut p.arrange_safe_zone,
                d.arrange_safe_zone,
                Unit::Suffix(" units"),
                SAFE_ZONE_RANGE,
                "The smallest gap Arrange leaves between two nodes. On a rig page \
                 the gap across the flow also keeps room for the + IN / + OUT \
                 buttons. Applies the next time Arrange runs",
            );
        });
        if self.ui_preferences == before {
            return;
        }
        ui.ctx().request_repaint();
        self.save_ui_preferences();
    }

    /// Preferences › Node Graph back to factory values; the rest of the
    /// UI preferences are kept.
    pub(crate) fn reset_node_graph_preferences(&mut self) -> std::io::Result<()> {
        let d = UiPreferences::default();
        let p = &mut self.ui_preferences;
        p.rig_vertical = d.rig_vertical;
        p.graph_compact = d.graph_compact;
        p.arrange_safe_zone = d.arrange_safe_zone;
        use crate::prefs_file::PrefsFile;
        self.ui_preferences
            .save(&self.environment.paths().ui_preferences())
    }
}
