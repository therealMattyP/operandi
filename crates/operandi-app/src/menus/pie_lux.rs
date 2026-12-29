//! The shading pie's Lux slots (viewport-modes trial, Jason 2026-12-19):
//! `Lux Preset <name>` switches this view's active meshes to Lux (the
//! engine named Advanced before) and applies that Lux preset. Lux is the
//! everything-on look (the Quality preset); Simple is the same engine with
//! the old Default style's look and nothing costly. Not an undo step: view
//! display never is.
use crate::view::advanced_view::{Detail, Preset};
use crate::view::view_display::{PERFORMANCE, QUALITY, Style};
use crate::*;

/// One shading row of the Display menu. Performance and Quality are the
/// same style (`Style::Advanced`, the Lux renderer) at different levels, so
/// a style alone can't name a row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ShadingLook {
    Style(Style),
    Quality,
    Performance,
}

impl ShadingLook {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Style(style) => style.label(),
            Self::Quality => QUALITY,
            Self::Performance => PERFORMANCE,
        }
    }
}

/// Every word the Display button can show, for its width.
pub(crate) fn button_labels() -> impl Iterator<Item = String> {
    Style::ALL
        .into_iter()
        .map(Style::short_label)
        .chain([PERFORMANCE, QUALITY])
        .map(|label| format!("{label}{CHANGED}"))
}

/// After the name of a look whose settings aren't all its preset's.
const CHANGED: &str = "*";

impl Operandi {
    /// The Display menu's shading rows, each with whether it is the view's
    /// look now: the short list (`Style::MENU`), then Lux's two presets. A
    /// view already in a retired style still sees that style, ticked.
    pub(crate) fn shading_looks(&self) -> Vec<(ShadingLook, bool)> {
        let active = self.display.settings.active.style;
        let lux = active == Style::Advanced;
        let performance = self.lux_preset_is(Preset::Simple);
        Style::MENU
            .into_iter()
            .map(|style| (ShadingLook::Style(style), style == active))
            .chain([
                (ShadingLook::Quality, lux && !performance),
                (ShadingLook::Performance, performance),
            ])
            .chain(
                (!lux && !Style::MENU.contains(&active))
                    .then_some((ShadingLook::Style(active), true)),
            )
            .collect()
    }

    /// Pick a Display menu shading row: the viewport preset of that look,
    /// as the shading pie does (Jason 2026-12-29).
    pub(crate) fn pick_shading_look(&mut self, look: ShadingLook) {
        let preset = match look {
            ShadingLook::Performance => Some(PERFORMANCE.to_owned()),
            ShadingLook::Quality => Some(QUALITY.to_owned()),
            ShadingLook::Style(style) => view_display::built_in()
                .into_iter()
                .find(|p| p.lux.is_none() && p.active.is_some_and(|g| g.style == style))
                .map(|p| p.name),
        };
        if let Some(name) = preset {
            self.apply_viewport_preset(&name);
        } else if let ShadingLook::Style(style) = look {
            // A retired style, listed because the view already has it.
            self.set_storm(false);
            self.stop_cycles_view(self.active_view);
            self.display.set_style(style, false);
            self.status = format!("Shading style: {}", look.label());
        }
    }

    /// Whether this view's active meshes show `preset`'s look now: Lux,
    /// and Simple's level for Simple, any richer level for the rest.
    pub(crate) fn lux_preset_is(&self, preset: Preset) -> bool {
        let s = &self.display.settings;
        let simple = s.drawing.advanced.detail == Detail::Simple;
        s.active.style == Style::Advanced && simple == (preset == Preset::Simple)
    }

    /// The Display button's word: for a Lux view the preset it shows
    /// (Jason 2026-12-22: Performance and Quality, once Quick and Lux),
    /// else the active meshes' style. An asterisk says a setting differs
    /// from the preset's (Jason 2026-12-20, every preset since 2026-12-29).
    pub(crate) fn shading_button_label(&self) -> String {
        let label = if self.lux_preset_is(Preset::Simple) {
            PERFORMANCE
        } else if self.display.settings.active.style == Style::Advanced {
            QUALITY
        } else {
            self.display.menu_label()
        };
        let changed = if self.view_differs_from_preset() {
            CHANGED
        } else {
            ""
        };
        format!("{label}{changed}")
    }

    /// The viewport preset named `name` (any case, quotes allowed), built-in
    /// or the user's. A built-in's earlier name still finds it, so saved
    /// pies, keys and scripts keep working.
    pub(crate) fn viewport_preset_named(&self, name: &str) -> Option<view_display::Preset> {
        let name = name.trim().trim_matches(['"', '{', '}']);
        self.viewport_presets()
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
            .or_else(|| {
                let mut preset = view_display::renamed_built_in(name)?;
                self.fit_to_preferences(&mut preset);
                Some(preset)
            })
    }

    /// Apply the viewport preset named `name` to this view.
    pub(crate) fn apply_viewport_preset(&mut self, name: &str) {
        match self.viewport_preset_named(name) {
            Some(preset) => {
                self.set_storm(false);
                self.stop_cycles_view(self.active_view);
                let presets = self.viewport_presets();
                self.display.switch_to(&preset, &presets);
                self.status = format!("Viewport preset: {}", preset.name);
            }
            None => self.status = format!("No viewport preset named {}", name.trim()),
        }
    }

    /// Apply a Lux Options preset. Performance is the viewport preset.
    pub(crate) fn apply_lux_options(&mut self, preset: Preset) {
        if preset == Preset::Simple {
            self.apply_viewport_preset(PERFORMANCE);
        } else {
            let presets = self.viewport_presets();
            self.display.apply_lux(preset, &presets);
        }
    }

    /// Switch the active meshes to Lux with `preset`.
    pub(crate) fn apply_lux_preset(&mut self, preset: Preset) {
        self.display.set_style(Style::Advanced, false);
        self.apply_lux_options(preset);
        let label = Preset::CHOICES
            .iter()
            .find(|(p, _)| *p == preset)
            .map_or("", |(_, label)| *label);
        self.status = format!("Active meshes: Lux, {label}");
    }
}
