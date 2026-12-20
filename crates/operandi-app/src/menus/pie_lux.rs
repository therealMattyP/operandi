//! The shading pie's Lux slots (viewport-modes trial, Jason 2026-12-19):
//! `Lux Preset <name>` switches this view's active meshes to Lux (the
//! engine named Advanced before) and applies that Lux preset. Lux is the
//! everything-on look (the Quality preset); Simple is the same engine with
//! the old Default style's look and nothing costly. Not an undo step: view
//! display never is.
use crate::view::advanced_view::{Detail, Preset};
use crate::view::view_display::Style;
use crate::*;

impl Operandi {
    /// Whether this view's active meshes show `preset`'s look now: Lux,
    /// and Simple's level for Simple, any richer level for the rest.
    pub(crate) fn lux_preset_is(&self, preset: Preset) -> bool {
        let s = &self.display.settings;
        let simple = s.drawing.advanced.detail == Detail::Simple;
        s.active.style == Style::Advanced && simple == (preset == Preset::Simple)
    }

    /// The Display button's word: Quick when the view is Lux at the
    /// Simple level (Jason 2026-12-19: it read Lux or Default there), else
    /// the active meshes' style.
    pub(crate) fn shading_button_label(&self) -> &'static str {
        if self.lux_preset_is(Preset::Simple) {
            "Quick"
        } else if self.display.settings.active.style == Style::Advanced
            && !self.lux_settings_match()
        {
            // Lux with settings of its own (an older layout's, or edited in
            // Lux Options): the asterisk says it isn't the Lux preset's look
            // (Jason 2026-12-20).
            "Lux*"
        } else {
            self.display.menu_label()
        }
    }

    /// Whether the view's Lux settings are the Lux preset's.
    fn lux_settings_match(&self) -> bool {
        let mut lux = self.display.settings;
        Preset::Lux.apply(&mut lux);
        lux.drawing.advanced == self.display.settings.drawing.advanced
    }

    /// The viewport preset named `name` (any case, quotes allowed), built-in
    /// or the user's.
    pub(crate) fn viewport_preset_named(&self, name: &str) -> Option<view_display::Preset> {
        let name = name.trim().trim_matches(['"', '{', '}']);
        self.view_presets
            .all()
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// Apply the viewport preset named `name` to this view.
    pub(crate) fn apply_viewport_preset(&mut self, name: &str) {
        match self.viewport_preset_named(name) {
            Some(preset) => {
                self.set_storm(false);
                self.stop_cycles_view(self.active_view);
                self.display.apply(&preset);
                self.status = format!("Viewport preset: {}", preset.name);
            }
            None => self.status = format!("No viewport preset named {}", name.trim()),
        }
    }

    /// Switch the active meshes to Lux with `preset`.
    pub(crate) fn apply_lux_preset(&mut self, preset: Preset) {
        self.display.set_style(Style::Advanced, false);
        preset.apply(&mut self.display.settings);
        let label = Preset::CHOICES
            .iter()
            .find(|(p, _)| *p == preset)
            .map_or("", |(_, label)| *label);
        self.status = format!("Active meshes: Lux, {label}");
    }
}
