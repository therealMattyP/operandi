//! The Surface / Curve Generator tab in Properties (generator.rs, RP-Q3):
//! Source, Spacing, Seed (surfaces only), Align and Max Points (#1168). Each change is one undo step
//! (`Command::SetGenerator`); a field drag ends as one step too.
//! Rows use the option-row layout of the other item tabs (UIC-87, UIC-100).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::duplication::generator;

impl Operandi {
    pub(crate) fn generator_properties(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let Some(current) = item.generator.as_deref().cloned() else {
            return;
        };
        if current.kind == generator::GeneratorKind::Array {
            return self.array_generator_properties(ui, item);
        }
        if current.stitch.is_some() {
            return self.stitch_rows(ui, item);
        }
        let mut next = current.clone();
        let kind = current.kind;
        let curve = kind == generator::GeneratorKind::Curve;
        let scene = &self.editor.scene;
        let count = generator::generated_count(scene, item.id);
        let wanted = generator::uncapped_count(scene, item.id);
        // Source: any real mesh, "(none)" (id 0) first.
        let meshes: Vec<(u64, String)> = std::iter::once((0, "(none)".to_string()))
            .chain(
                scene
                    .items
                    .iter()
                    .filter(|i| i.is_mesh() && i.environment.is_none() && i.id != item.id)
                    .map(|i| (i.id, i.name.clone())),
            )
            .collect();
        let users: Vec<String> = scene
            .items
            .iter()
            .filter(|i| {
                i.replicator
                    .as_ref()
                    .is_some_and(|r| r.point_source == item.id)
            })
            .map(|i| i.name.clone())
            .collect();
        let mut freeze = false;
        let section =
            ui.scope(|ui| {
                crate::form::rows::section(ui, kind.name(), false, |ui| {
                    ui.gated_ui(None, |ui| {
                let source: Vec<(u64, &str)> =
                    meshes.iter().map(|(id, n)| (*id, n.as_str())).collect();
                crate::option_row::choice(
                    ui,
                    "surface-generator-source",
                    "Source",
                    &mut next.source,
                    &source,
                )
                .response
                .on_hover_text(if curve {
                    "The mesh whose curves the points run along"
                } else {
                    "The mesh whose polygons the points spread over"
                });
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Spacing");
                    crate::option_row::fill(ui, |ui| {
                        ui.add(
                            crate::numeric_tab::DragValue::new(&mut next.spacing)
                                .range(generator::MIN_SPACING..=1e6)
                                .speed(0.01)
                                .suffix(" m"),
                        )
                        .on_hover_text(if curve {
                            "Distance between points along each curve, from its start"
                        } else {
                            "Average distance between points; smaller adds points and keeps \
                             the ones already there"
                        });
                    });
                });
                // Curves are spaced evenly; Seed only places surface points.
                if !curve {
                    ui.horizontal(|ui| {
                        crate::option_row::label(ui, "Seed");
                        crate::option_row::fill(ui, |ui| {
                            ui.add(crate::numeric_tab::DragValue::new(&mut next.seed).speed(1.))
                                .on_hover_text("Where the points land; the same Seed repeats them");
                        });
                    });
                }
                crate::option_row::check(ui, kind.align_label(), &mut next.align).on_hover_text(
                    if curve {
                        "Each point's X axis follows the curve, Y stays upright"
                    } else {
                        "Each point's Y axis follows its polygon's normal"
                    },
                );
                max_points_row(ui, &mut next.max_points);
                crate::form::rows::note(ui, &count_note(count, wanted));
                if users.is_empty() {
                    ui.weak("Pick this generator as an Instancer's Point Source to place copies.");
                } else {
                    ui.weak(format!("Used by {}.", users.join(", ")));
                }
                freeze = ui
                    .button("Freeze Points")
                    .on_hover_text(
                        "A points-only mesh of these points; whatever read the generator reads                          the mesh instead",
                    )
                    .clicked();
            });
                });
            });
        // UIC-301: the Properties rows open their command’s guide page.
        self.help_region(
            section.response.rect.intersect(ui.clip_rect()),
            "operandi.generator.set",
        );
        if freeze {
            self.run_command_line(&format!("operandi.generator.freeze item:{}", item.id));
            return;
        }
        self.commit_generator(ui, item.id, &current, &next);
    }

    /// Generator `item`'s settings became `next` in this frame's rows.
    pub(crate) fn commit_generator(
        &mut self,
        ui: &Ui,
        item: u64,
        current: &generator::Generator,
        next: &generator::Generator,
    ) {
        // A field drag is one undo step: every change while the button is
        // held folds into the step the press started.
        if ui.input(|i| i.pointer.primary_pressed()) {
            self.fold_serial = self.fold_serial.wrapping_add(1);
        }
        if next != current && next.validate().is_ok() {
            let held = ui.input(|i| i.pointer.primary_down());
            let gesture = 0x5F6E_0000_0000_0000 ^ self.fold_serial;
            let previous = if held {
                self.editor.history.undo_fold.replace(gesture)
            } else {
                self.editor.history.undo_fold
            };
            self.execute_instancer_settings("operandi.generator.set", item, next);
            self.editor.history.undo_fold = previous;
        }
    }
}

/// Max Points (#1168): a safety limit so a small Spacing can't make
/// millions of copies. 0 turns it off. Option-row layout as the rows
/// above (UIC-87, UIC-100).
fn max_points_row(ui: &mut Ui, max_points: &mut u64) {
    ui.horizontal(|ui| {
        crate::option_row::label(ui, "Max Points");
        crate::option_row::fill(ui, |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(max_points)
                    .range(0..=operandi_core::replicator::MAX_COPIES as u64)
                    .speed(10.),
            )
            .on_hover_text(
                "The most points this generator makes; past it the points spread \
                 wider to stay under it. 0 means no limit",
            );
        });
    });
}

/// "1,000 points." or, when Max Points holds them back,
/// "1,000 points (Max Points; Spacing alone makes 52,000)."
fn count_note(count: u64, wanted: u64) -> String {
    let group = operandi_core::polygon_subdivide::group_thousands;
    if wanted > count {
        format!(
            "{} points (Max Points; Spacing alone makes {}).",
            group(count),
            group(wanted)
        )
    } else {
        format!("{} points.", group(count))
    }
}
