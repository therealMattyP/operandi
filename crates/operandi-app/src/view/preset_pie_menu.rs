//! Viewport Properties' Presets ▾ > Add to Pie ▸ (viewport-modes trial,
//! Jason 2026-12-19): put any viewport preset, built-in or the user's, on
//! any slot of any pie, the shipped pies included. The slot's old entry is
//! replaced (the user's copy of the pie keeps it; the shipped one is
//! untouched); presets themselves aren't affected.
use crate::*;

/// Slot names clockwise from the top, as the pie draws them.
const SLOT_NAMES: [&str; 8] = [
    "Top",
    "Top Right",
    "Right",
    "Bottom Right",
    "Bottom",
    "Bottom Left",
    "Left",
    "Top Left",
];

impl Operandi {
    /// The Add to Pie ▸ submenu: preset, then pie, then slot.
    pub(crate) fn add_preset_to_pie_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("Add to Pie", |ui| {
            for preset in self.view_presets.all() {
                ui.menu_button(&preset.name, |ui| {
                    for id in self.editable_pie_ids() {
                        let Some(pie) = self.pie_named(&id) else {
                            continue;
                        };
                        ui.menu_button(&pie.title, |ui| {
                            for (slot, name) in SLOT_NAMES.iter().enumerate() {
                                let now = pie
                                    .entries
                                    .get(slot)
                                    .and_then(|e| e.as_ref())
                                    .map_or("(empty)".to_owned(), |e| e.label.clone());
                                if ui.button(format!("{name}: {now}")).clicked() {
                                    self.add_preset_to_pie(&preset.name, &id, slot);
                                    ui.close();
                                }
                            }
                        });
                    }
                });
            }
        })
        .response
        .on_hover_text("Put a preset on a pie slot (replaces what the slot held)");
    }

    /// The pies whose slots are form controls (not the Layouts or Windows
    /// pie, which list layouts and panels themselves).
    fn editable_pie_ids(&self) -> Vec<String> {
        self.pie_ids()
            .into_iter()
            .filter(|id| id != pie_menu::LAYOUTS && id != crate::window_pie::PIE)
            .collect()
    }

    /// Set slot `slot` of pie `pie` to run viewport preset `name`.
    pub(crate) fn add_preset_to_pie(&mut self, name: &str, pie: &str, slot: usize) {
        self.execute(&format!(
            "operandi.form.slot index:{slot} line:{{Viewport Preset {name}}} label:{{{name}}} form:{pie}"
        ));
    }
}
