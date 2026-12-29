//! Point operators in Properties (point_op.rs, Particles & Replicator
//! concept step 3): the Point Transform and Point Shade tabs,
//! and the Operators stack an Instancer's tab shows under its own rows.
//! Each change is one undo step (`Command::SetPointOp` and the stack
//! commands); a field drag ends as one step too. Rows use the option-row
//! layout of the other item tabs (UIC-87, UIC-100).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::duplication::point_op::{
    self, OpKind, PointOp, ShadeBy, ShadeMode, ShadeOp, TransformOp,
};

/// The Operators section's title in an Instancer's tab.
pub(crate) const OPERATORS_SECTION: &str = "Operators";

impl Operandi {
    pub(crate) fn point_op_properties(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let Some(current) = item.point_op.as_deref().cloned() else {
            return;
        };
        let mut next = current.clone();
        let scene = &self.editor.scene;
        let inputs = input_choices(scene, item.id);
        let count = operandi_core::duplication::point_set::of_item(
            scene,
            item.id,
            operandi_core::replicator::MAX_COPIES,
        )
        .map_or(0, |s| s.len());
        let mut freeze = false;
        let section = ui.scope(|ui| {
            crate::form::rows::section(ui, current.kind.name(), false, |ui| {
                ui.gated_ui(None, |ui| {
                    common_rows(ui, &mut next, &inputs);
                    match &mut next.kind {
                        OpKind::Transform(t) => transform_rows(ui, t),
                        OpKind::Shade(s) => shade_rows(ui, s),
                    }
                    let group = operandi_core::polygon_subdivide::group_thousands;
                    crate::form::rows::note(ui, &format!("{} points.", group(count as u64)));
                    freeze = ui
                        .button("Freeze Points")
                        .on_hover_text(
                            "A points-only mesh of these points, with their values as vertex \
                             maps; whatever read this operator reads the mesh instead",
                        )
                        .clicked();
                });
            });
        });
        self.help_region(
            section.response.rect.intersect(ui.clip_rect()),
            "operandi.pointOp.set",
        );
        if freeze {
            let line = format!("operandi.generator.freeze item:{}", item.id);
            self.run_command_line(&line);
            return;
        }
        self.commit_point_op(ui, item.id, &current, &next);
    }

    /// Sends `next` as one undo step; a field drag folds into the step the
    /// press started.
    fn commit_point_op(&mut self, ui: &mut Ui, item: u64, current: &PointOp, next: &PointOp) {
        if ui.input(|i| i.pointer.primary_pressed()) {
            self.fold_serial = self.fold_serial.wrapping_add(1);
        }
        if next != current && next.validate().is_ok() {
            let held = ui.input(|i| i.pointer.primary_down());
            let gesture = 0x7C0F_0000_0000_0000 ^ self.fold_serial;
            let previous = if held {
                self.editor.history.undo_fold.replace(gesture)
            } else {
                self.editor.history.undo_fold
            };
            self.execute_instancer_settings("operandi.pointOp.set", item, next);
            self.editor.history.undo_fold = previous;
        }
    }

    /// The Operators stack under an Instancer's own rows: its chain of
    /// operators from the Instancer (top) to the source (bottom), with
    /// Add, Move Up, Move Down and Remove.
    pub(crate) fn instancer_operator_stack(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let scene = &self.editor.scene;
        let (chain, root) = point_op::operator_chain(scene, item.id);
        let name = |id: u64| {
            scene
                .item(id)
                .map_or_else(|| "(gone)".into(), |i| i.name.clone())
        };
        let rows: Vec<(u64, String, bool)> = chain
            .iter()
            .map(|&id| (id, name(id), point_op::is_shared(scene, id)))
            .collect();
        let source = root.map(name);
        let mut action: Option<String> = None;
        let section = ui.scope(|ui| {
            crate::form::rows::section(ui, OPERATORS_SECTION, false, |ui| {
                ui.horizontal(|ui| {
                    for (label, kind) in [("Add Transform", "transform"), ("Add Shade", "shade")] {
                        if ui
                            .button(label)
                            .on_hover_text("A new operator just below the Instancer")
                            .clicked()
                        {
                            action = Some(format!(
                                "operandi.replicator.addOperator item:{} type:{kind}",
                                item.id
                            ));
                        }
                    }
                });
                for (n, (id, label, shared)) in rows.iter().enumerate() {
                    if let Some(a) = stack_row(ui, item.id, *id, label, *shared, n, rows.len()) {
                        action = Some(a);
                    }
                }
                match &source {
                    Some(s) => ui.weak(format!("Points from {s}.")),
                    None => ui.weak("Pick a Point Source to add operators."),
                };
            });
        });
        self.help_region(
            section.response.rect.intersect(ui.clip_rect()),
            "operandi.replicator.addOperator",
        );
        if let Some(line) = action {
            self.run_command_line(&line);
        }
    }
}

/// One stack row: the operator's name (a click selects it) and its Up,
/// Down and Remove buttons. Returns the command line a button asks for.
fn stack_row(
    ui: &mut Ui,
    rep: u64,
    id: u64,
    label: &str,
    shared: bool,
    n: usize,
    len: usize,
) -> Option<String> {
    let mut out = None;
    ui.horizontal(|ui| {
        let text = if shared {
            format!("{label} (shared)")
        } else {
            label.to_string()
        };
        if ui.selectable_label(false, text).clicked() {
            out = Some(format!("select.item item:{id}"));
        }
        if n > 0
            && ui
                .small_button("Up")
                .on_hover_text("Towards the Instancer")
                .clicked()
        {
            out = Some(format!(
                "operandi.pointOp.move item:{id} instancer:{rep} direction:up"
            ));
        }
        if n + 1 < len
            && ui
                .small_button("Down")
                .on_hover_text("Towards the source")
                .clicked()
        {
            out = Some(format!(
                "operandi.pointOp.move item:{id} instancer:{rep} direction:down"
            ));
        }
        if ui
            .small_button("Remove")
            .on_hover_text("Delete the operator; what read it reads its input")
            .clicked()
        {
            out = Some(format!("operandi.pointOp.remove item:{id}"));
        }
    });
    out
}

/// Inputs an operator can read: meshes, generators and operators that
/// don't read it; "(none)" (id 0) first.
fn input_choices(scene: &operandi_core::Scene, item: u64) -> Vec<(u64, String)> {
    std::iter::once((0, "(none)".to_string()))
        .chain(
            scene
                .items
                .iter()
                .filter(|i| {
                    i.id != item
                        && i.environment.is_none()
                        && operandi_core::duplication::push_apart::can_feed(scene, item, i.id)
                })
                .map(|i| (i.id, i.name.clone())),
        )
        .collect()
}

fn common_rows(ui: &mut Ui, next: &mut PointOp, inputs: &[(u64, String)]) {
    let names: Vec<(u64, &str)> = inputs.iter().map(|(id, n)| (*id, n.as_str())).collect();
    crate::option_row::choice(ui, "point-op-input", "Input", &mut next.input, &names)
        .response
        .on_hover_text("The mesh, generator or operator whose points come in");
    crate::option_row::check(ui, "Enable", &mut next.enabled)
        .on_hover_text("Off: points pass through unchanged");
    number_row(
        ui,
        "Strength",
        &mut next.strength,
        " %",
        "How much of the effect applies; above 100 % carries on",
    );
    ui.horizontal(|ui| {
        crate::option_row::label(ui, "Seed");
        crate::option_row::fill(ui, |ui| {
            ui.add(crate::numeric_tab::DragValue::new(&mut next.seed).speed(1.))
                .on_hover_text("Drives the random values, so they repeat");
        });
    });
}

fn number_row(ui: &mut Ui, label: &str, v: &mut f64, suffix: &str, hint: &str) {
    ui.horizontal(|ui| {
        crate::option_row::label(ui, label);
        crate::option_row::fill(ui, |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(v)
                    .speed(0.1)
                    .suffix(suffix),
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

fn transform_rows(ui: &mut Ui, t: &mut TransformOp) {
    vector_rows(
        ui,
        "Position",
        &mut t.position,
        " m",
        "Every point moves by this much along its own axes",
    );
    vector_rows(
        ui,
        "Rotation",
        &mut t.rotation,
        "°",
        "Every point turns about its own position: Z, then Y, then X",
    );
    vector_rows(
        ui,
        "Scale",
        &mut t.scale,
        " %",
        "Every point's size; 100 % leaves it",
    );
    vector_rows(
        ui,
        "Random Position",
        &mut t.random_position,
        " m",
        "Each point moves by up to this much either way",
    );
    vector_rows(
        ui,
        "Random Rotation",
        &mut t.random_rotation,
        "°",
        "Each point turns by up to this much either way",
    );
    vector_rows(
        ui,
        "Random Scale",
        &mut t.random_scale,
        " %",
        "Each point's size varies by up to this much either way",
    );
    crate::option_row::check(ui, "Uniform Scale", &mut t.uniform_scale)
        .on_hover_text("One random scale for all three axes");
}

fn shade_rows(ui: &mut Ui, s: &mut ShadeOp) {
    let modes: Vec<(ShadeMode, &str)> = ShadeMode::ALL.iter().map(|m| (*m, m.label())).collect();
    crate::option_row::choice(ui, "point-shade-mode", "Mode", &mut s.mode, &modes)
        .response
        .on_hover_text(
            "How the gradient goes over the colour the points bring; Off changes nothing",
        );
    let by: Vec<(ShadeBy, &str)> = ShadeBy::ALL.iter().map(|m| (*m, m.label())).collect();
    crate::option_row::choice(ui, "point-shade-by", "Color By", &mut s.by, &by)
        .response
        .on_hover_text("What picks each point's place on the gradient: its place in the list, its random number or a value it carries");
    colour_row(ui, "Start Color", &mut s.start);
    colour_row(ui, "End Color", &mut s.end);
    if s.by == ShadeBy::Attribute {
        ui.horizontal(|ui| {
            crate::option_row::label(ui, "Attribute");
            crate::option_row::fill(ui, |ui| {
                let r = ui.add(crate::controls::field_edit::singleline(&mut s.attribute));
                crate::numeric_tab::register(ui, &r, Some(s.attribute.as_str()));
                r.on_hover_text("A number the points carry, e.g. age or a vertex map's name");
            });
        });
        number_row(
            ui,
            "Low",
            &mut s.low,
            "",
            "This value gets the start colour",
        );
        number_row(
            ui,
            "High",
            &mut s.high,
            "",
            "This value gets the end colour",
        );
    }
}

fn colour_row(ui: &mut Ui, label: &str, c: &mut glam::DVec3) {
    ui.horizontal(|ui| {
        crate::option_row::label(ui, label);
        crate::option_row::fill(ui, |ui| {
            let mut rgb = [c.x as f32, c.y as f32, c.z as f32];
            if ui.color_edit_button_rgb(&mut rgb).changed() {
                *c = glam::DVec3::new(f64::from(rgb[0]), f64::from(rgb[1]), f64::from(rgb[2]));
            }
        });
    });
}
