//! The picked colour map's Edit Values menu in the Vertex Maps list
//! (SPEC-WEIGHT-EXTRAS v1.8, WX-140..161): Clamp, Quantize, Jitter, Smooth
//! and Unify, each a small form like the weight maps' (weight_map_forms.rs)
//! and sharing its fields. They run `operandi.colorMap.*`.
use crate::items::vertex_map_forms::form_config;
use crate::items::weight_map_forms::{WeightMapDrafts, number, percent};
use crate::*;
use operandi_core::color_map_edit::ColorMapEdit;
use operandi_core::color_maps::ColorKind;
use operandi_core::weight_map_edit::fresh_seed;

/// One submenu with a form in it; `form` returns what OK runs.
pub(crate) struct Item {
    pub label: &'static str,
    pub tip: &'static str,
    pub form: fn(&mut Ui, &mut WeightMapDrafts) -> ColorMapEdit,
}

/// Only offered on RGB maps (WX-161).
const SMOOTH: &str = "Smooth…";

pub(crate) const ITEMS: [Item; 5] = [
    Item {
        label: "Clamp…",
        tip: "operandi.colorMap.clamp · lower every component above Cutoff to it",
        form: |ui, d| {
            number(ui, "Cutoff", &mut d.clamp);
            ColorMapEdit::Clamp { cutoff: d.clamp }
        },
    },
    Item {
        label: "Quantize…",
        tip: "operandi.colorMap.quantize · round every component to a multiple of Amount",
        form: |ui, d| {
            number(ui, "Amount", &mut d.quantize);
            ColorMapEdit::Quantize { amount: d.quantize }
        },
    },
    Item {
        label: "Jitter…",
        tip: "operandi.colorMap.jitter · add a random offset, up to Amount either way, to every component",
        form: |ui, d| {
            number(ui, "Amount", &mut d.jitter);
            // The seed is drawn when OK runs it (`run_color_edit`).
            ColorMapEdit::Jitter {
                amount: d.jitter,
                seed: 0,
            }
        },
    },
    Item {
        label: SMOOTH,
        tip: "operandi.colorMap.smooth · blend each point's color with the points next to it, Count times",
        form: |ui, d| {
            percent(ui, "Amount", &mut d.smooth);
            ui.horizontal(|ui| {
                crate::option_row::label(ui, "Count");
                ui.add(crate::numeric_tab::DragValue::new(&mut d.count).speed(0.1));
            });
            ColorMapEdit::Smooth {
                amount: d.smooth / 100.,
                count: d.count,
            }
        },
    },
    Item {
        label: "Unify…",
        tip: "operandi.colorMap.unify · remove a polygon's own colors where they are within Cutoff of the point's color",
        form: |ui, d| {
            number(ui, "Cutoff", &mut d.unify);
            ColorMapEdit::Unify { cutoff: d.unify }
        },
    },
];

/// The entries a map of `kind` gets.
pub(crate) fn items(kind: ColorKind) -> impl Iterator<Item = &'static Item> {
    ITEMS
        .iter()
        .filter(move |item| kind == ColorKind::Rgb || item.label != SMOOTH)
}

impl Operandi {
    /// The picked colour map's Edit Values submenu.
    pub(crate) fn color_map_values_menu(&mut self, ui: &mut Ui, kind: ColorKind) {
        let r = ui.menu_button("Edit Values", |ui| {
            self.menu_owned_input = true;
            for item in items(kind) {
                let (r, _) = egui::containers::menu::SubMenuButton::new(item.label)
                    .config(form_config())
                    .ui(ui, |ui| {
                        self.menu_owned_input = true;
                        let edit = (item.form)(ui, &mut self.vertex_maps.drafts.weight);
                        if ui.button("OK").clicked() && self.run_color_edit(edit) {
                            ui.close();
                        }
                    });
                r.on_hover_text(item.tip);
            }
        });
        r.response.on_hover_text(
            "Change this color map's values on the selection, or everywhere when nothing is selected",
        );
    }

    /// Runs `edit` on the picked colour map; Jitter with new random numbers.
    pub(crate) fn run_color_edit(&mut self, edit: ColorMapEdit) -> bool {
        let edit = match edit {
            ColorMapEdit::Jitter { amount, .. } => ColorMapEdit::Jitter {
                amount,
                seed: fresh_seed(),
            },
            edit => edit,
        };
        self.run_ok(Command::EditColorMap(edit))
    }
}
