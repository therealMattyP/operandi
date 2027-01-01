//! Cloth in the app (physics stage 6, app side): the Cloth tab of a cloth
//! mesh. The simulated shape shows through the evaluated scene, like any
//! mesh, so there is nothing extra to draw.
//!
//! Every edit goes through `Command::Physics(PhysicsCommand::Cloth)`, the
//! same operations `operandi.physics.cloth.*` run (UIC-225). Labels and
//! defaults are provisional (PHYS-Q15).
use crate::physics_force_ui::RowLights;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_cloth::{
    ClothEdit, ClothMethod, ClothSettings, MAX_PASSES, MAX_SUBSTEPS, pinned_points, weighted_points,
};
use operandi_core::physics_cloth_commands::ClothCommand;
use operandi_core::physics_commands::PhysicsCommand;

/// The Properties tab of a cloth mesh.
pub(crate) const CLOTH_TAB: &str = "Cloth";

/// The freeze button, and what it reads with Option (Alt) held.
const FREEZE: &str = "Freeze Simulation";
const DUPLICATE_AND_FREEZE: &str = "Duplicate and Freeze";

const COLLIDE_OFF: &str = "Switch Collide on first";
const XPBD_HAS_NO_PASSES: &str = "Only VBD sweeps more than once per substep";

impl Operandi {
    /// The Cloth tab (UIC-100..124 rows).
    pub(crate) fn physics_cloth_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        let Some(old) = item.cloth().cloned() else {
            return;
        };
        let solvers: Vec<(Option<u64>, String)> = std::iter::once((None, "First Solver".into()))
            .chain(
                self.editor
                    .scene
                    .dynamics_solvers()
                    .map(|s| (Some(s.id), s.name.clone())),
            )
            .collect();
        let surfaces: Vec<(Option<u64>, String)> = std::iter::once((None, "Its Own Item".into()))
            .chain(
                (self.editor.scene.items.iter())
                    .filter(|i| i.is_mesh() && i.id != item.id)
                    .map(|i| (Some(i.id), i.name.clone())),
            )
            .collect();
        let mut next = old.clone();
        // UIC-112: each row that is a channel shows its key light
        // (physics/*_channels.rs).
        let light = |names: &[&str], changed: bool| self.physics_row_light(names, changed);
        crate::form::rows::section(ui, "Cloth", false, |ui| {
            cloth_rows(ui, item.id, &mut next, &solvers, &light);
            ride_on_row(ui, item.id, &mut next.ride_on, &surfaces);
        });
        crate::form::rows::section(ui, "Shape", false, |ui| {
            shape_rows(ui, &mut next, &light);
        });
        crate::form::rows::section(ui, "Solid", false, |ui| {
            crate::physics_cloth_solid_ui::solid_rows(ui, &mut next, &light);
        });
        crate::form::rows::section(ui, "Strands", false, |ui| {
            crate::physics_strand_ui::strand_rows(ui, &mut next.strands, &light);
        });
        crate::form::rows::section(ui, "Air", false, |ui| {
            air_rows(ui, &mut next, &light);
        });
        crate::form::rows::section(ui, "Collisions", false, |ui| {
            collision_rows(ui, &mut next, &light);
        });
        let mut value = None;
        crate::form::rows::section(ui, "Values", false, |ui| {
            value = self.sim_value_rows(
                ui,
                item.id,
                &old.values,
                &operandi_core::physics_values::CLOTH_KNOWN,
                None,
            );
        });
        let mut attach = None;
        crate::form::rows::section(ui, "Attachments", false, |ui| {
            attach = self.cloth_attachment_rows(ui, &item, &old);
        });
        if let Some(line) = attach {
            self.run_command_line(&line);
            return;
        }
        let pins = pinned_points(&item.mesh).len();
        ui.weak(format!("{pins} pinned points (weight map \"Pin\")"));
        if crate::option_row::button(ui, "Pin Selected Points")
            .on_hover_text("The selected points follow the item instead of the simulation")
            .clicked()
        {
            self.run_command_line(&format!("operandi.physics.cloth.pin item:{}", item.id));
            return;
        }
        if crate::option_row::button(ui, "Unpin Selected Points").clicked() {
            self.run_command_line(&format!(
                "operandi.physics.cloth.pin item:{} pinned:false",
                item.id
            ));
            return;
        }
        if let Some(duplicate) = self.cloth_freeze_button(ui) {
            self.run(Command::Physics(PhysicsCommand::Cloth(
                ClothCommand::Freeze {
                    items: self.editor.scene.picked_items(),
                    duplicate,
                },
            )));
            return;
        }
        if crate::option_row::button(ui, "Remove Cloth").clicked() {
            self.run(Command::Physics(PhysicsCommand::Cloth(
                ClothCommand::Remove {
                    items: self.editor.scene.picked_items(),
                },
            )));
            return;
        }
        if let Some(edit) = value
            .map(|(name, v)| ClothEdit::Value(name, v))
            .or_else(|| cloth_change(&old, &next))
            .or_else(|| {
                crate::physics_strand_ui::strand_change(&old.strands, &next.strands)
                    .map(ClothEdit::Strand)
            })
        {
            self.run(Command::Physics(PhysicsCommand::Cloth(
                ClothCommand::Edit {
                    items: self.editor.scene.picked_items(),
                    edit,
                },
            )));
        }
        self.cloth_problems(ui, &item);
    }

    /// Freeze Simulation; while Option (Alt) is held it reads Duplicate and
    /// Freeze and does that (UIC-27). A click gives whether to duplicate.
    fn cloth_freeze_button(&self, ui: &mut Ui) -> Option<bool> {
        let label = if self.option_shown() {
            DUPLICATE_AND_FREEZE
        } else {
            FREEZE
        };
        // One key for both labels, so letting go of Option between press
        // and release keeps the click.
        let response =
            crate::form::rows::button_with_key(ui, FREEZE, label).on_hover_text(format!(
                "Write the simulated shape at this frame into the mesh and stop simulating it\n\
                 {}: {DUPLICATE_AND_FREEZE}, a new mesh item with that shape; the cloth stays as \
                 it is",
                crate::button_variants::Mods::ALT.label()
            ));
        self.option_click(ui, "Cloth Freeze", &response)
    }

    /// The solver problems that name `item`, in the error colour.
    fn cloth_problems(&self, ui: &mut Ui, item: &operandi_core::Item) {
        let name = format!("{}:", item.name);
        let solvers: Vec<u64> = self.editor.scene.dynamics_solvers().map(|s| s.id).collect();
        for solver in solvers {
            for problem in self.editor.physics_problems(solver) {
                if problem.starts_with(&name) {
                    ui.colored_label(ui.visuals().error_fg_color, problem);
                }
            }
        }
    }
}

/// A number row with a unit.
fn number(ui: &mut Ui, label: &str, value: &mut f64, speed: f64, range: (f64, f64), unit: &str) {
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(speed)
                .range(range.0..=range.1)
                .max_decimals(4)
                .suffix(unit),
        );
    });
}

/// Enable, Solver, Mass, Gravity Scale, Start Velocity, Damping,
/// Substeps, Method, Passes.
fn cloth_rows(
    ui: &mut Ui,
    id: u64,
    next: &mut ClothSettings,
    solvers: &[(Option<u64>, String)],
    light: RowLights,
) {
    let new = ClothSettings::default();
    light(&["clothEnable"], next.enabled != new.enabled);
    crate::option_row::check(ui, "Enable", &mut next.enabled)
        .on_hover_text("Off leaves the mesh as it is without simulating it");
    let choices: Vec<(Option<u64>, &str)> = solvers.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(
        ui,
        &format!("cloth-solver-{id}"),
        "Solver",
        &mut next.solver,
        &choices,
    )
    .response
    .on_hover_text("The Dynamics Solver that simulates this cloth");
    let solid = next
        .solid
        .on
        .then_some(crate::physics_cloth_solid_ui::SOLID_ON);
    ui.gated_ui(solid, |ui| {
        light(
            &["clothMassPerArea"],
            next.mass_per_area != new.mass_per_area,
        );
        number(
            ui,
            "Mass",
            &mut next.mass_per_area,
            0.01,
            (1.0e-6, 1.0e4),
            " kg/m²",
        );
    });
    light(
        &["clothGravityScale"],
        next.gravity_scale != new.gravity_scale,
    );
    number(
        ui,
        "Gravity Scale",
        &mut next.gravity_scale,
        0.01,
        (-1.0e3, 1.0e3),
        "",
    );
    light(
        &["clothVelocityX", "clothVelocityY", "clothVelocityZ"],
        next.velocity != new.velocity,
    );
    crate::option_row::vector(
        ui,
        "Start Velocity",
        &["X", "Y", "Z"],
        "m/s the cloth or soft body starts with, world space; pinned and attached points stay put",
        |ui, k| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.velocity[k])
                    .speed(0.01)
                    .max_decimals(3)
                    .suffix(" m/s"),
            );
        },
    );
    light(&["clothDamping"], next.damping != new.damping);
    number(ui, "Damping", &mut next.damping, 0.01, (0.0, 1.0e3), " 1/s");
    light(&["clothSubsteps"], next.substeps != new.substeps);
    let mut steps = f64::from(next.substeps);
    number(
        ui,
        "Substeps",
        &mut steps,
        1.0,
        (1.0, f64::from(MAX_SUBSTEPS)),
        "",
    );
    next.substeps = steps.round() as u32;
    method_rows(ui, id, next, light);
}

/// Method, and Passes (greyed with XPBD, UIC-92).
fn method_rows(ui: &mut Ui, id: u64, next: &mut ClothSettings, light: RowLights) {
    let new = ClothSettings::default();
    let methods: Vec<(ClothMethod, &str)> = ClothMethod::ALL
        .into_iter()
        .map(|m| (m, m.label()))
        .collect();
    light(&["clothMethod"], next.method != new.method);
    crate::option_row::choice(
        ui,
        &format!("cloth-method-{id}"),
        "Method",
        &mut next.method,
        &methods,
    )
    .response
    .on_hover_text(
        "XPBD: fast; stiff cloth needs many substeps. VBD: a few sweeps per substep keep \
         stiff cloth stiff at fewer substeps",
    );
    ui.gated_ui(
        (next.method != ClothMethod::Vbd).then_some(XPBD_HAS_NO_PASSES),
        |ui| {
            light(&["clothPasses"], next.passes != new.passes);
            let mut passes = f64::from(next.passes);
            number(
                ui,
                "Passes",
                &mut passes,
                0.2,
                (1.0, f64::from(MAX_PASSES)),
                "",
            );
            next.passes = passes.round() as u32;
        },
    );
}

/// Stretch, Bend, Strain Limit, Tethers, Pressure, Keep Shape, Mass per
/// Length.
fn shape_rows(ui: &mut Ui, next: &mut ClothSettings, light: RowLights) {
    let new = ClothSettings::default();
    let solid = next
        .solid
        .on
        .then_some(crate::physics_cloth_solid_ui::SOLID_ON);
    ui.gated_ui(solid, |ui| {
        light(&["clothStretch"], next.stretch != new.stretch);
        number(
            ui,
            "Stretch",
            &mut next.stretch,
            0.0001,
            (0.0, 1.0e3),
            " m/N",
        );
        light(&["clothBend"], next.bend != new.bend);
        number(ui, "Bend", &mut next.bend, 0.001, (0.0, 1.0e3), " m/N");
    });
    light(&["clothStrainLimit"], next.strain_limit != new.strain_limit);
    number(
        ui,
        "Strain Limit",
        &mut next.strain_limit,
        0.01,
        (0.0, 10.0),
        "",
    );
    light(&["clothTethers"], next.tethers != new.tethers);
    crate::option_row::check(ui, "Tethers", &mut next.tethers)
        .on_hover_text("Points never get further from their nearest pin than along the cloth");
    light(&["clothPressure"], next.pressure != new.pressure);
    number(ui, "Pressure", &mut next.pressure, 0.01, (0.0, 100.0), "");
    light(&["clothKeepShape"], next.shape != new.shape);
    crate::option_row::field_row(ui, "Keep Shape", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.shape)
                .speed(0.01)
                .range(0.0..=1.0)
                .max_decimals(3),
        )
        .on_hover_text("Above 0 it is a soft body: it pulls back toward its start shape");
    });
    light(
        &["clothMassPerLength"],
        next.mass_per_length != new.mass_per_length,
    );
    crate::option_row::field_row(ui, "Mass per Length", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.mass_per_length)
                .speed(0.001)
                .range(1.0e-6..=1.0e4)
                .max_decimals(4)
                .suffix(" kg/m"),
        )
        .on_hover_text("The weight of the mesh's lines (polylines), which hang as ropes");
    });
}

/// Drag, Drag Along.
fn air_rows(ui: &mut Ui, next: &mut ClothSettings, light: RowLights) {
    let new = ClothSettings::default();
    light(&["clothDrag"], next.drag != new.drag);
    number(ui, "Drag", &mut next.drag, 0.01, (0.0, 1.0e4), " N·s/m³");
    light(&["clothDragAlong"], next.drag_along != new.drag_along);
    number(
        ui,
        "Drag Along",
        &mut next.drag_along,
        0.01,
        (0.0, 1.0e4),
        " N·s/m³",
    );
}

/// Collide, Push Bodies, Meet Cloths, Friction, Thickness, Self Collision.
fn collision_rows(ui: &mut Ui, next: &mut ClothSettings, light: RowLights) {
    let new = ClothSettings::default();
    light(&["clothCollide"], next.collide != new.collide);
    crate::option_row::check(ui, "Collide", &mut next.collide)
        .on_hover_text("Rest on the physics bodies; off, the cloth passes through them");
    ui.gated_ui((!next.collide).then_some(COLLIDE_OFF), |ui| {
        light(&["clothPushBodies"], next.push_bodies != new.push_bodies);
        crate::option_row::check(ui, "Push Bodies", &mut next.push_bodies).on_hover_text(
            "The cloth pushes the Dynamic bodies it touches: a falling sheet nudges them, \
             a soft body knocks them over",
        );
        light(&["clothMeetCloths"], next.meet_cloths != new.meet_cloths);
        crate::option_row::check(ui, "Meet Cloths", &mut next.meet_cloths).on_hover_text(
            "The cloth meets other cloths that have this on: a sheet lies on a hammock, \
             soft bodies bounce off each other",
        );
        light(&["clothFriction"], next.friction != new.friction);
        number(ui, "Friction", &mut next.friction, 0.01, (0.0, 1.0e3), "");
    });
    light(&["clothThickness"], next.thickness != new.thickness);
    crate::option_row::field_row(ui, "Thickness", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.thickness)
                .speed(0.001)
                .range(0.0..=10.0)
                .distance(),
        )
        .on_hover_text("How far the cloth keeps from bodies and from itself");
    });
    light(&["clothSelfCollide"], next.self_collide != new.self_collide);
    crate::option_row::check(ui, "Self Collision", &mut next.self_collide)
        .on_hover_text("The cloth keeps Thickness apart from itself");
}

/// The one setting the Cloth tab changed this frame, as an edit.
/// Ride On: the mesh whose surface the pinned points ride on as it
/// changes shape (`ClothEdit::RideOn`).
fn ride_on_row(
    ui: &mut Ui,
    id: u64,
    ride_on: &mut Option<u64>,
    surfaces: &[(Option<u64>, String)],
) {
    let choices: Vec<(Option<u64>, &str)> =
        surfaces.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(
        ui,
        &format!("cloth-ride-on-{id}"),
        "Ride On",
        ride_on,
        &choices,
    )
    .response
    .on_hover_text(
        "Pinned points ride on this mesh's surface as it bends, skins or morphs (hair on a head)",
    );
}

fn cloth_change(old: &ClothSettings, new: &ClothSettings) -> Option<ClothEdit> {
    let edits = [
        (old.ride_on != new.ride_on).then_some(ClothEdit::RideOn(new.ride_on)),
        (old.enabled != new.enabled).then_some(ClothEdit::Enabled(new.enabled)),
        (old.solver != new.solver).then_some(ClothEdit::Solver(new.solver)),
        (old.mass_per_area != new.mass_per_area)
            .then_some(ClothEdit::MassPerArea(new.mass_per_area)),
        (old.gravity_scale != new.gravity_scale)
            .then_some(ClothEdit::GravityScale(new.gravity_scale)),
        (old.velocity != new.velocity).then_some(ClothEdit::Velocity(new.velocity)),
        (old.damping != new.damping).then_some(ClothEdit::Damping(new.damping)),
        (old.substeps != new.substeps).then_some(ClothEdit::Substeps(new.substeps)),
        (old.method != new.method).then_some(ClothEdit::Method(new.method)),
        (old.passes != new.passes).then_some(ClothEdit::Passes(new.passes)),
        (old.stretch != new.stretch).then_some(ClothEdit::Stretch(new.stretch)),
        (old.bend != new.bend).then_some(ClothEdit::Bend(new.bend)),
        (old.strain_limit != new.strain_limit).then_some(ClothEdit::StrainLimit(new.strain_limit)),
        (old.tethers != new.tethers).then_some(ClothEdit::Tethers(new.tethers)),
        (old.pressure != new.pressure).then_some(ClothEdit::Pressure(new.pressure)),
        (old.shape != new.shape).then_some(ClothEdit::Shape(new.shape)),
        (old.mass_per_length != new.mass_per_length)
            .then_some(ClothEdit::MassPerLength(new.mass_per_length)),
        (old.drag != new.drag).then_some(ClothEdit::Drag(new.drag)),
        (old.drag_along != new.drag_along).then_some(ClothEdit::DragAlong(new.drag_along)),
        (old.collide != new.collide).then_some(ClothEdit::Collide(new.collide)),
        (old.thickness != new.thickness).then_some(ClothEdit::Thickness(new.thickness)),
        (old.friction != new.friction).then_some(ClothEdit::Friction(new.friction)),
        (old.self_collide != new.self_collide).then_some(ClothEdit::SelfCollide(new.self_collide)),
        (old.push_bodies != new.push_bodies).then_some(ClothEdit::PushBodies(new.push_bodies)),
        (old.meet_cloths != new.meet_cloths).then_some(ClothEdit::MeetCloths(new.meet_cloths)),
    ];
    (edits.into_iter().flatten().next())
        .or_else(|| crate::physics_cloth_solid_ui::solid_change(&old.solid, &new.solid))
}

impl Operandi {
    /// The Attachments rows: each body the cloth hangs on with its point
    /// count and Detach, then a rigid body to attach the selected points
    /// to. The command line to run, when one is asked for.
    fn cloth_attachment_rows(
        &self,
        ui: &mut Ui,
        item: &operandi_core::Item,
        c: &ClothSettings,
    ) -> Option<String> {
        let scene = &self.editor.scene;
        let name = |id: u64| {
            scene
                .item(id)
                .map_or_else(|| "(gone)".into(), |i| i.name.clone())
        };
        let mut line = None;
        for a in &c.attachments {
            ui.horizontal(|ui| {
                let n = weighted_points(&item.mesh, &a.map).len();
                ui.label(format!("{}: {n} points", name(a.body)))
                    .on_hover_text(format!("Weight map \"{}\"", a.map));
                if ui.small_button("Detach").clicked() {
                    line = Some(format!(
                        "operandi.physics.cloth.attach item:{} body:{} attached:false",
                        item.id, a.body
                    ));
                }
            });
        }
        let bodies: Vec<(u64, String)> = (scene.items.iter())
            .filter(|i| i.physics_body().is_some())
            .map(|i| (i.id, i.name.clone()))
            .collect();
        if bodies.is_empty() {
            ui.weak("Make a rigid body to attach points to");
            return line;
        }
        let key = ui.id().with(("cloth-attach-body", item.id));
        let mut body: u64 = ui.data(|d| d.get_temp(key)).unwrap_or(bodies[0].0);
        if !bodies.iter().any(|b| b.0 == body) {
            body = bodies[0].0;
        }
        ui.horizontal(|ui| {
            ComboBox::from_id_salt(("cloth-attach-body", item.id))
                .selected_text(name(body))
                .width(120.)
                .show_ui(ui, |ui| {
                    for (id, label) in &bodies {
                        ui.selectable_value(&mut body, *id, label);
                    }
                });
            if ui
                .button("Attach Selected Points")
                .on_hover_text("The selected points move with this body, and pull a dynamic one")
                .clicked()
            {
                line = Some(format!(
                    "operandi.physics.cloth.attach item:{} body:{body}",
                    item.id
                ));
            }
        });
        ui.data_mut(|d| d.insert_temp(key, body));
        line
    }
}
