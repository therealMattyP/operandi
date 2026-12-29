//! The Values section of the Particle Emitter and Material Body tabs
//! (operandi-core physics_values.rs): one row per simulation value every
//! new particle or point starts with, a ✕ to take it away, Add Value for
//! the names the solver reads, and New Value for a name of the user's own.
//! Labels are provisional (PHYS-Q29).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_values::GivenValues;

/// The most a value's field goes either way.
const LIMIT: f64 = 1.0e9;
/// Width of the New Value name field, points.
const NAME_WIDTH: f32 = 120.;

/// A change the section asks for: a value's name and its new number, or
/// `None` to take it away.
pub(crate) type ValueChange = (String, Option<f64>);

/// Names and what they do, for the Add Value list.
pub(crate) type Known = [(&'static str, &'static str)];

/// What `name` does, for a row's hover text.
fn meaning(known: &Known, name: &str) -> &'static str {
    (known.iter()).find(|(k, _)| *k == name).map_or(
        "A value of your own; rules and other solvers can read it",
        |(_, says)| *says,
    )
}

impl Operandi {
    /// The Values section's rows for `values` of item `item`, with the
    /// names its solver reads in `known`; `why_not` greys them with the
    /// reason (a liquid can't take them yet).
    pub(crate) fn sim_value_rows(
        &mut self,
        ui: &mut Ui,
        item: u64,
        values: &GivenValues,
        known: &Known,
        why_not: Option<&str>,
    ) -> Option<ValueChange> {
        let why = crate::unavailable::unless(why_not.is_none(), why_not.unwrap_or(""));
        let mut change = None;
        ui.gated_ui(why, |ui| {
            for (name, value) in values {
                let mut v = *value;
                crate::option_row::field_row(ui, name, |ui| {
                    let r = ui.add(
                        crate::numeric_tab::DragValue::new(&mut v)
                            .speed(0.01)
                            .range(-LIMIT..=LIMIT)
                            .max_decimals(3),
                    );
                    if r.changed() && v != *value {
                        change = Some((name.clone(), Some(v)));
                    }
                    if ui
                        .small_button("✕")
                        .on_hover_text("Take this value away")
                        .clicked()
                    {
                        change = Some((name.clone(), None));
                    }
                })
                .response
                .on_hover_text(meaning(known, name));
            }
            let missing: Vec<&(&str, &str)> = (known.iter())
                .filter(|(n, _)| !values.contains_key(*n))
                .collect();
            let picked = crate::option_row::dropdown(
                ui,
                &format!("sim-value-add-{item}"),
                "Add Value",
                "Pick…",
                |ui| {
                    let mut picked = None;
                    for (name, says) in &missing {
                        if ui
                            .selectable_label(false, *name)
                            .on_hover_text(*says)
                            .clicked()
                        {
                            picked = Some(name.to_string());
                        }
                    }
                    picked
                },
            )
            .inner;
            if let Some(name) = picked {
                let start = operandi_core::physics_values::start_of(&name);
                change = Some((name, Some(start)));
            }
            if let Some(name) = self.new_value_row(ui, item) {
                change = Some((name, Some(0.0)));
            }
        });
        change
    }

    /// New Value: a name typed and committed with Enter adds it at 0.
    fn new_value_row(&mut self, ui: &mut Ui, item: u64) -> Option<String> {
        let key = egui::Id::new(("sim-value-new", item));
        let mut text: String = ui.data_mut(|d| d.get_temp(key).unwrap_or_default());
        let mut added = None;
        crate::option_row::row(ui, "New Value", |ui| {
            let r = ui.add(
                crate::controls::field_edit::singleline(&mut text)
                    .desired_width(NAME_WIDTH)
                    .hint_text("name"),
            );
            self.text_editors.insert(r.id);
            crate::numeric_tab::register(ui, &r, Some(&text));
            if r.changed() {
                ui.data_mut(|d| d.insert_temp(key, text.clone()));
            }
            if r.lost_focus() {
                ui.data_mut(|d| d.remove::<String>(key));
                let name = text.trim();
                if crate::numeric_tab::accepted(&r)
                    && operandi_core::physics_values::check(name, None).is_ok()
                {
                    added = Some(name.to_owned());
                }
            }
        })
        .response
        .on_hover_text("Type a name of your own (letters, digits and _) and press Enter");
        added
    }
}
