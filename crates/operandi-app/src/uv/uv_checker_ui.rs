//! The UV view's Checker button (UVT-114). One press shows the check
//! behind the UVs and on the models in every 3D view (#3151: with a switch
//! of its own, the button left the model beside it plain). The 3D view's
//! Analysis list still turns it on or off in that view alone.
use crate::Operandi;
use eframe::egui::Ui;

const CHECKER_TIP: &str = "A check behind the UVs and on the models in the 3D views. Other pictures: Checker Image in a 3D view's \
     Viewport Properties. One 3D view alone: UV Checker in its Analysis list";

impl Operandi {
    /// `on`: whether the UV view shows the check.
    pub(crate) fn uv_checker_button(&mut self, ui: &mut Ui, on: &mut bool) {
        let response = crate::theme::lit::toggle(ui, on, "Checker").on_hover_text(CHECKER_TIP);
        if response.clicked() {
            self.uv_checker_for_3d = Some(*on);
            ui.ctx().request_repaint();
        }
    }

    /// Carries a press of the UV view's Checker button over to the 3D
    /// views. Done once every view is drawn: until then `display` is the
    /// drawn view's, and the others' are still to be put back.
    pub(crate) fn apply_uv_checker_press(&mut self) {
        let Some(on) = self.uv_checker_for_3d.take() else {
            return;
        };
        let others = self.displays.values_mut().map(|d| &mut d.settings);
        for settings in others.chain([&mut self.display.settings]) {
            settings.drawing.checker = on;
        }
    }
}
