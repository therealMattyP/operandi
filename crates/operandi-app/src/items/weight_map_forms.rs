//! A weight map row's Edit Values menu in the Vertex Maps list
//! (SPEC-WEIGHT-EXTRAS, WX-xx): Clamp, Quantize, Jitter, Cull, Normalize,
//! Smooth, Math and Falloff Weight, each a small form that stays open while typing (#1378)
//! and keeps the values last used. They run `operandi.weightMap.*` on the
//! row's map, which becomes the selected weight map first.
//!
//! They start with the measured defaults (WX-120), except Math's Amount:
//! the reference's 0 % suits its live tool, and here OK would do nothing,
//! so it starts at 100 %, what its command does.
use crate::items::vertex_map_forms::form_config;
use crate::*;
use operandi_core::statistics::MapKind;
use operandi_core::weight_map_edit::fresh_seed;
use operandi_core::weight_map_falloff::FalloffWeight;
use operandi_core::weight_map_math::{
    MathOperation, MathSource, SourceMap, SourceMode, WeightMapMath,
};
use operandi_core::weight_map_values::WeightMapEdit;

/// One Math source's fields.
#[derive(Clone, Default)]
pub(crate) struct SourceDraft {
    /// The map picked; `None` until the form has offered one.
    pub map: Option<(MapKind, String)>,
    /// Percent.
    pub scale: f64,
    pub offset: f64,
    pub mode: SourceMode,
}

/// The forms' fields (view state, not saved). Percent where shown so.
pub(crate) struct WeightMapDrafts {
    pub clamp: f64,
    pub quantize: f64,
    pub jitter: f64,
    pub cull: f64,
    pub hollow: bool,
    pub min: f64,
    pub max: f64,
    pub smooth: f64,
    pub count: u32,
    /// Unify's Cutoff (colour maps only, color_map_forms.rs).
    pub unify: f64,
    pub operation: MathOperation,
    /// Math's Amount, in percent.
    pub amount: f64,
    pub a: SourceDraft,
    pub b: SourceDraft,
    /// Falloff Weight's Radius, in metres.
    pub radius: f64,
    /// Falloff Weight's Use Connectivity.
    pub connectivity: bool,
}
impl Default for WeightMapDrafts {
    fn default() -> Self {
        let source = SourceDraft {
            scale: 100.,
            ..Default::default()
        };
        Self {
            clamp: 1.,
            quantize: 0.,
            jitter: 0.,
            cull: 0.01,
            hollow: false,
            min: -100.,
            max: 100.,
            smooth: 0.,
            count: 3,
            unify: 1.,
            operation: MathOperation::Add,
            amount: 100.,
            a: source.clone(),
            b: source,
            radius: 0.1,
            connectivity: true,
        }
    }
}

/// One submenu with a form in it; `form` returns the command when OK is
/// clicked.
pub(crate) struct Item {
    pub label: &'static str,
    pub tip: &'static str,
    pub form: fn(&mut Ui, &mut WeightMapDrafts) -> WeightMapEdit,
}

pub(crate) const ITEMS: [Item; 6] = [
    Item {
        label: "Clamp…",
        tip: "operandi.weightMap.clamp · lower every value above Cutoff to it",
        form: |ui, d| {
            number(ui, "Cutoff", &mut d.clamp);
            WeightMapEdit::Clamp { cutoff: d.clamp }
        },
    },
    Item {
        label: "Quantize…",
        tip: "operandi.weightMap.quantize · round every value to a multiple of Amount",
        form: |ui, d| {
            number(ui, "Amount", &mut d.quantize);
            WeightMapEdit::Quantize { amount: d.quantize }
        },
    },
    Item {
        label: "Jitter…",
        tip: "operandi.weightMap.jitter · add a random offset, up to Amount either way, to every value",
        form: |ui, d| {
            number(ui, "Amount", &mut d.jitter);
            // The seed is drawn when OK runs it (`run_weight_edit`).
            WeightMapEdit::Jitter {
                amount: d.jitter,
                seed: 0,
            }
        },
    },
    Item {
        label: "Cull…",
        tip: "operandi.weightMap.cull · remove every value below Cutoff",
        form: |ui, d| {
            number(ui, "Cutoff", &mut d.cull);
            ui.checkbox(&mut d.hollow, "Hollow Area")
                .on_hover_text("Keep a one-point ring of low values around the kept ones");
            WeightMapEdit::Cull {
                cutoff: d.cull,
                hollow: d.hollow,
            }
        },
    },
    Item {
        label: "Normalize…",
        tip: "operandi.weightMap.normalize · spread the values so they run from Min to Max",
        form: |ui, d| {
            percent(ui, "Min", &mut d.min);
            percent(ui, "Max", &mut d.max);
            WeightMapEdit::Normalize {
                min: d.min / 100.,
                max: d.max / 100.,
            }
        },
    },
    Item {
        label: "Smooth…",
        tip: "operandi.weightMap.smooth · blend each value with the points next to it, Count times",
        form: |ui, d| {
            percent(ui, "Amount", &mut d.smooth);
            ui.horizontal(|ui| {
                crate::option_row::label(ui, "Count");
                ui.add(crate::numeric_tab::DragValue::new(&mut d.count).speed(0.1));
            });
            WeightMapEdit::Smooth {
                amount: d.smooth / 100.,
                count: d.count,
            }
        },
    },
];

pub(crate) fn number(ui: &mut Ui, label: &str, value: &mut f64) {
    ui.horizontal(|ui| {
        crate::option_row::label(ui, label);
        ui.add(crate::numeric_tab::DragValue::new(value).speed(0.01));
    });
}

pub(crate) fn percent(ui: &mut Ui, label: &str, value: &mut f64) {
    ui.horizontal(|ui| {
        crate::option_row::label(ui, label);
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(1.)
                .suffix(" %"),
        );
    });
}

/// The Modes a morph source offers (WX-63), as the menu names them.
const MODES: [(SourceMode, &str); 7] = [
    (SourceMode::Direct, "Direct"),
    (SourceMode::Component(0), "Component X"),
    (SourceMode::Component(1), "Component Y"),
    (SourceMode::Component(2), "Component Z"),
    (SourceMode::Magnitude, "Magnitude"),
    (SourceMode::Maximum, "Maximum"),
    (SourceMode::Minimum, "Minimum"),
];

/// The fields of one Math source.
fn source_form(ui: &mut Ui, title: &str, draft: &mut SourceDraft, maps: &[(MapKind, String)]) {
    ui.push_id(title, |ui| {
        ui.horizontal(|ui| {
            crate::option_row::label(ui, title);
            let shown = draft.map.as_ref().map_or("", |(_, n)| n.as_str());
            crate::controls::dropdown::ComboBox::from_id_salt("map")
                .selected_text(shown.to_owned())
                .show_ui(ui, |ui| {
                    for map in maps {
                        let on = draft.map.as_ref() == Some(map);
                        if ui.add(egui::Button::selectable(on, &map.1)).clicked() {
                            draft.map = Some(map.clone());
                        }
                    }
                });
        });
        let Some((kind, _)) = &draft.map else {
            return;
        };
        if *kind == MapKind::Morph {
            ui.horizontal(|ui| {
                crate::option_row::label(ui, "Mode");
                let shown = MODES.iter().find(|(m, _)| *m == draft.mode);
                crate::controls::dropdown::ComboBox::from_id_salt("mode")
                    .selected_text(shown.map_or("", |(_, label)| label))
                    .show_ui(ui, |ui| {
                        for (mode, label) in MODES {
                            let on = draft.mode == mode;
                            if ui.add(egui::Button::selectable(on, label)).clicked() {
                                draft.mode = mode;
                            }
                        }
                    });
            });
        }
        percent(ui, "Scale", &mut draft.scale);
        number(ui, "Offset", &mut draft.offset);
    });
}

/// Falloff Weight's fields; returns what OK runs.
pub(crate) fn falloff_form(ui: &mut Ui, name: &str, d: &mut WeightMapDrafts) -> FalloffWeight {
    ui.horizontal(|ui| {
        crate::option_row::label(ui, "Radius");
        ui.add(
            crate::numeric_tab::DragValue::new(&mut d.radius)
                .speed(0.01)
                .distance(),
        );
    });
    ui.checkbox(&mut d.connectivity, "Use Connectivity")
        .on_hover_text("Measure along the mesh's edges; off, measure in a straight line");
    FalloffWeight {
        name: name.to_owned(),
        radius: d.radius,
        connectivity: d.connectivity,
    }
}

impl SourceDraft {
    fn source(&self) -> Option<MathSource> {
        let (kind, name) = self.map.clone()?;
        Some(MathSource {
            map: if kind == MapKind::Morph {
                SourceMap::Morph(name, self.mode)
            } else {
                SourceMap::Weight(name)
            },
            scale: self.scale / 100.,
            offset: self.offset,
        })
    }
}

impl Operandi {
    /// A weight map row's Edit Values submenu.
    pub(crate) fn weight_map_values_menu(&mut self, ui: &mut Ui, name: &str) {
        let r = ui.menu_button("Edit Values", |ui| {
            self.menu_owned_input = true;
            for item in &ITEMS {
                let (r, _) = egui::containers::menu::SubMenuButton::new(item.label)
                    .config(form_config())
                    .ui(ui, |ui| {
                        self.menu_owned_input = true;
                        let edit = (item.form)(ui, &mut self.vertex_maps.drafts.weight);
                        if ui.button("OK").clicked() && self.run_weight_edit(name, edit) {
                            ui.close();
                        }
                    });
                r.on_hover_text(item.tip);
            }
            self.weight_map_math_menu(ui, name);
            self.falloff_weight_menu(ui, name);
        });
        r.response
            .on_hover_text("Change this weight map's values on the selected points, or on every point when nothing is selected");
    }

    /// Runs `edit` on weight map `name`, which becomes the selected one.
    pub(crate) fn run_weight_edit(&mut self, name: &str, edit: WeightMapEdit) -> bool {
        let edit = match edit {
            WeightMapEdit::Jitter { amount, .. } => WeightMapEdit::Jitter {
                amount,
                seed: fresh_seed(),
            },
            edit => edit,
        };
        self.run_ok(Command::SelectWeightMap(Some(name.to_owned())))
            && self.run_ok(Command::EditWeightMap(edit))
    }

    /// Math… into weight map `destination` (WX-60..64).
    fn weight_map_math_menu(&mut self, ui: &mut Ui, destination: &str) {
        let (r, _) = egui::containers::menu::SubMenuButton::new("Math…")
            .config(form_config())
            .ui(ui, |ui| {
                self.menu_owned_input = true;
                let maps = self.math_source_maps();
                let mut drafts = std::mem::take(&mut self.vertex_maps.drafts.weight);
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Operation");
                    crate::controls::dropdown::ComboBox::from_id_salt("math-operation")
                        .selected_text(drafts.operation.label())
                        .show_ui(ui, |ui| {
                            for op in MathOperation::ALL {
                                let on = drafts.operation == op;
                                if ui.add(egui::Button::selectable(on, op.label())).clicked() {
                                    drafts.operation = op;
                                }
                            }
                        });
                });
                percent(ui, "Amount", &mut drafts.amount);
                for (title, d) in [("Source A", &mut drafts.a), ("Source B", &mut drafts.b)] {
                    // WX-67: the first map to begin with, and when the one
                    // picked before isn't on this mesh.
                    if !d.map.as_ref().is_some_and(|m| maps.contains(m)) {
                        d.map = maps.first().cloned();
                    }
                    source_form(ui, title, d, &maps);
                }
                let math = drafts.a.source().map(|a| WeightMapMath {
                    destination: destination.to_owned(),
                    operation: drafts.operation,
                    amount: drafts.amount / 100.,
                    a,
                    b: drafts.b.source(),
                });
                self.vertex_maps.drafts.weight = drafts;
                if ui.button("OK").clicked()
                    && let Some(math) = math
                    && self.run_ok(Command::WeightMapMath(Box::new(math)))
                {
                    ui.close();
                }
            });
        r.on_hover_text(format!(
            "operandi.weightMap.math · combine two maps into {destination}"
        ));
    }

    /// Falloff Weight… into weight map `name` (WX-130, WX-131).
    fn falloff_weight_menu(&mut self, ui: &mut Ui, name: &str) {
        let (r, _) = egui::containers::menu::SubMenuButton::new("Falloff Weight…")
            .config(form_config())
            .ui(ui, |ui| {
                self.menu_owned_input = true;
                let falloff = falloff_form(ui, name, &mut self.vertex_maps.drafts.weight);
                if ui.button("OK").clicked() && self.run_ok(Command::FalloffWeight(falloff)) {
                    ui.close();
                }
            });
        r.on_hover_text(format!(
            "operandi.weightMap.falloff · fill {name} from the selected points outwards"
        ));
    }

    /// The active mesh's maps Math can read: weight maps and relative
    /// morphs, in list order.
    pub(crate) fn math_source_maps(&self) -> Vec<(MapKind, String)> {
        let Some(item) = self.editor.scene.active().filter(|i| i.is_mesh()) else {
            return Vec::new();
        };
        let absolute = &item.mesh.attributes.absolute_morphs;
        operandi_core::vertex_map_order::ordered_map_names(&item.mesh)
            .into_iter()
            .filter(|(kind, name)| match kind {
                MapKind::Weight => true,
                MapKind::Morph => !absolute.contains(name),
                _ => false,
            })
            .collect()
    }
}
