//! The Array Generator tab in Properties (array_generator.rs, Particles &
//! Replicator concept step 2): Layout (Grid, Circle, Line), counts, size,
//! radius, angles and offset, rotation, step rotation and scale, Start
//! At, ids, Max Points and Freeze Points. Each change is one undo step
//! (`Command::SetGenerator`); a field drag ends as one step too. Rows use
//! the option-row layout of the other item tabs (UIC-87, UIC-100).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::duplication::array_generator::{ArrayLayout, ArrayShape, MAX_COUNT};
use operandi_core::duplication::generator::{self, Generator};

impl Operandi {
    pub(crate) fn array_generator_properties(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let Some(current) = item.generator.as_deref().cloned() else {
            return;
        };
        let mut next = current.clone();
        let count = generator::generated_count(&self.editor.scene, item.id);
        let mut freeze = false;
        let section = ui.scope(|ui| {
            crate::form::rows::section(ui, current.kind.name(), false, |ui| {
                ui.gated_ui(None, |ui| {
                    if let Some(layout) = next.array.as_mut() {
                        layout_rows(ui, layout, &mut next.align);
                    }
                    ui.horizontal(|ui| {
                        crate::option_row::label(ui, "Seed");
                        crate::option_row::fill(ui, |ui| {
                            ui.add(crate::numeric_tab::DragValue::new(&mut next.seed).speed(1.))
                                .on_hover_text("Scrambles the ids when Random Ids is on");
                        });
                    });
                    max_points_row(ui, &mut next);
                    let group = operandi_core::polygon_subdivide::group_thousands;
                    crate::form::rows::note(ui, &format!("{} points.", group(count)));
                    ui.weak("The generator's own transform places the points.");
                    freeze = ui
                        .button("Freeze Points")
                        .on_hover_text(
                            "A points-only mesh of these points; whatever read the generator \
                             reads the mesh instead",
                        )
                        .clicked();
                });
            });
        });
        self.help_region(
            section.response.rect.intersect(ui.clip_rect()),
            "operandi.generator.set",
        );
        if freeze {
            self.run_command_line(&format!("operandi.generator.freeze item:{}", item.id));
            return;
        }
        if ui.input(|i| i.pointer.primary_pressed()) {
            self.fold_serial = self.fold_serial.wrapping_add(1);
        }
        if next != current && next.validate().is_ok() {
            let held = ui.input(|i| i.pointer.primary_down());
            let gesture = 0xA7A0_0000_0000_0000 ^ self.fold_serial;
            let previous = if held {
                self.editor.history.undo_fold.replace(gesture)
            } else {
                self.editor.history.undo_fold
            };
            self.execute_instancer_settings("operandi.generator.set", item.id, &next);
            self.editor.history.undo_fold = previous;
        }
    }
}

fn number_row(ui: &mut Ui, label: &str, v: &mut f64, suffix: &str, hint: &str) {
    ui.horizontal(|ui| {
        crate::option_row::label(ui, label);
        crate::option_row::fill(ui, |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(v)
                    .speed(0.05)
                    .suffix(suffix),
            )
            .on_hover_text(hint);
        });
    });
}

fn count_row(ui: &mut Ui, label: &str, v: &mut u32, hint: &str) {
    ui.horizontal(|ui| {
        crate::option_row::label(ui, label);
        crate::option_row::fill(ui, |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(v)
                    .range(0..=MAX_COUNT)
                    .speed(0.2),
            )
            .on_hover_text(hint);
        });
    });
}

fn vector_rows(ui: &mut Ui, label: &str, v: &mut glam::DVec3, suffix: &str, hint: &str) {
    for (axis, value) in [("X", &mut v.x), ("Y", &mut v.y), ("Z", &mut v.z)] {
        number_row(ui, &format!("{label} {axis}"), value, suffix, hint);
    }
}

fn layout_rows(ui: &mut Ui, layout: &mut ArrayLayout, align: &mut bool) {
    let shapes: Vec<(ArrayShape, &str)> = ArrayShape::ALL.iter().map(|s| (*s, s.label())).collect();
    crate::option_row::choice(
        ui,
        "array-generator-shape",
        "Layout",
        &mut layout.shape,
        &shapes,
    )
    .response
    .on_hover_text("A grid, a circle or a line of points");
    match layout.shape {
        ArrayShape::Grid => grid_rows(ui, layout),
        ArrayShape::Circle => circle_rows(ui, layout, align),
        ArrayShape::Line => line_rows(ui, layout),
    }
    crate::option_row::check(ui, "Centered", &mut layout.centered).on_hover_text(
        match layout.shape {
            ArrayShape::Circle => "Off: the ring moves by its radius along X",
            _ => "Centred on the generator instead of starting at it",
        },
    );
    crate::option_row::check(ui, "Random Ids", &mut layout.random_ids)
        .on_hover_text("Ids scrambled from the Seed instead of 0, 1, 2…; places and order stay");
}

fn grid_rows(ui: &mut Ui, layout: &mut ArrayLayout) {
    for (n, axis) in ["X", "Y", "Z"].iter().enumerate() {
        count_row(
            ui,
            &format!("Count {axis}"),
            &mut layout.count[n],
            "Points along this axis; Z fills first, then Y, then X",
        );
    }
    vector_rows(
        ui,
        "Size",
        &mut layout.size,
        " m",
        "From the first point to the last",
    );
}

fn circle_rows(ui: &mut Ui, layout: &mut ArrayLayout, align: &mut bool) {
    count_row(ui, "Count", &mut layout.count[0], "Points on the circle");
    number_row(
        ui,
        "Radius",
        &mut layout.radius,
        " m",
        "The circle's radius",
    );
    number_row(
        ui,
        "Start Angle",
        &mut layout.start_angle,
        "°",
        "Where the first point sits, about Y from +X",
    );
    number_row(
        ui,
        "End Angle",
        &mut layout.end_angle,
        "°",
        "The points end one step before this",
    );
    number_row(
        ui,
        "Offset",
        &mut layout.offset,
        "°",
        "Turns every point along the circle",
    );
    crate::option_row::check(ui, "Align to Circle", align)
        .on_hover_text("Each point's X points outward, its Z against the way round");
}

fn line_rows(ui: &mut Ui, layout: &mut ArrayLayout) {
    count_row(ui, "Count", &mut layout.count[0], "Points on the line");
    count_row(
        ui,
        "Start At",
        &mut layout.start_at,
        "The line's first point shown",
    );
    vector_rows(
        ui,
        "Length",
        &mut layout.size,
        " m",
        "From one point to the next",
    );
    vector_rows(
        ui,
        "Rotation",
        &mut layout.rotation,
        "°",
        "Each point turns in place this much more than the one before",
    );
    vector_rows(
        ui,
        "Step Rotation",
        &mut layout.step_rotation,
        "°",
        "Bends the line at each point",
    );
    vector_rows(
        ui,
        "Step Scale",
        &mut layout.step_scale,
        " %",
        "Each point adds this minus 100 % to the size of the one before",
    );
}

fn max_points_row(ui: &mut Ui, g: &mut Generator) {
    ui.horizontal(|ui| {
        crate::option_row::label(ui, "Max Points");
        crate::option_row::fill(ui, |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut g.max_points)
                    .range(0..=operandi_core::replicator::MAX_COPIES as u64)
                    .speed(10.),
            )
            .on_hover_text("The most points this generator makes; 0 means no limit");
        });
    });
}
