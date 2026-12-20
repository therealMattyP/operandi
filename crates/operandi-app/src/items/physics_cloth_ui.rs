//! Cloth in the app (physics stage 6, app side): the Cloth tab of a cloth
//! mesh. The simulated shape shows through the evaluated scene, like any
//! mesh, so there is nothing extra to draw.
//!
//! Every edit goes through `Command::Physics(PhysicsCommand::Cloth)`, the
//! same operations `operandi.physics.cloth.*` run (UIC-225). Labels and
//! defaults are provisional (PHYS-Q15).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_cloth::{
    ClothEdit, ClothMethod, ClothSettings, MAX_PASSES, MAX_SUBSTEPS, pinned_points,
};
use operandi_core::physics_cloth_commands::ClothCommand;
use operandi_core::physics_commands::PhysicsCommand;

/// The Properties tab of a cloth mesh.
pub(crate) const CLOTH_TAB: &str = "Cloth";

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
        let mut next = old.clone();
        crate::form::rows::section(ui, "Cloth", false, |ui| {
            cloth_rows(ui, item.id, &mut next, &solvers);
        });
        crate::form::rows::section(ui, "Shape", false, |ui| {
            shape_rows(ui, &mut next);
        });
        crate::form::rows::section(ui, "Air", false, |ui| {
            air_rows(ui, &mut next);
        });
        crate::form::rows::section(ui, "Collisions", false, |ui| {
            collision_rows(ui, &mut next);
        });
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
        if crate::option_row::button(ui, "Freeze Simulation")
            .on_hover_text(
                "Write the simulated shape at this frame into the mesh and stop simulating it",
            )
            .clicked()
        {
            self.run(Command::Physics(PhysicsCommand::Cloth(
                ClothCommand::Freeze {
                    items: self.editor.scene.picked_items(),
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
        if let Some(edit) = cloth_change(&old, &next) {
            self.run(Command::Physics(PhysicsCommand::Cloth(
                ClothCommand::Edit {
                    items: self.editor.scene.picked_items(),
                    edit,
                },
            )));
        }
        self.cloth_problems(ui, &item);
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

/// Enable, Solver, Mass, Gravity Scale, Damping, Substeps, Method,
/// Passes.
fn cloth_rows(ui: &mut Ui, id: u64, next: &mut ClothSettings, solvers: &[(Option<u64>, String)]) {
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
    number(
        ui,
        "Mass",
        &mut next.mass_per_area,
        0.01,
        (1.0e-6, 1.0e4),
        " kg/m²",
    );
    number(
        ui,
        "Gravity Scale",
        &mut next.gravity_scale,
        0.01,
        (-1.0e3, 1.0e3),
        "",
    );
    number(ui, "Damping", &mut next.damping, 0.01, (0.0, 1.0e3), " 1/s");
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
    method_rows(ui, id, next);
}

/// Method, and Passes (greyed with XPBD, UIC-92).
fn method_rows(ui: &mut Ui, id: u64, next: &mut ClothSettings) {
    let methods: Vec<(ClothMethod, &str)> = ClothMethod::ALL
        .into_iter()
        .map(|m| (m, m.label()))
        .collect();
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
fn shape_rows(ui: &mut Ui, next: &mut ClothSettings) {
    number(
        ui,
        "Stretch",
        &mut next.stretch,
        0.0001,
        (0.0, 1.0e3),
        " m/N",
    );
    number(ui, "Bend", &mut next.bend, 0.001, (0.0, 1.0e3), " m/N");
    number(
        ui,
        "Strain Limit",
        &mut next.strain_limit,
        0.01,
        (0.0, 10.0),
        "",
    );
    crate::option_row::check(ui, "Tethers", &mut next.tethers)
        .on_hover_text("Points never get further from their nearest pin than along the cloth");
    number(ui, "Pressure", &mut next.pressure, 0.01, (0.0, 100.0), "");
    crate::option_row::field_row(ui, "Keep Shape", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.shape)
                .speed(0.01)
                .range(0.0..=1.0)
                .max_decimals(3),
        )
        .on_hover_text("Above 0 it is a soft body: it pulls back toward its start shape");
    });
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
fn air_rows(ui: &mut Ui, next: &mut ClothSettings) {
    number(ui, "Drag", &mut next.drag, 0.01, (0.0, 1.0e4), " N·s/m³");
    number(
        ui,
        "Drag Along",
        &mut next.drag_along,
        0.01,
        (0.0, 1.0e4),
        " N·s/m³",
    );
}

/// Collide, Thickness, Friction, Self Collision.
fn collision_rows(ui: &mut Ui, next: &mut ClothSettings) {
    crate::option_row::check(ui, "Collide", &mut next.collide)
        .on_hover_text("Rest on the physics bodies; off, the cloth passes through them");
    ui.gated_ui((!next.collide).then_some(COLLIDE_OFF), |ui| {
        number(ui, "Friction", &mut next.friction, 0.01, (0.0, 1.0e3), "");
    });
    crate::option_row::field_row(ui, "Thickness", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.thickness)
                .speed(0.001)
                .range(0.0..=10.0)
                .distance(),
        )
        .on_hover_text("How far the cloth keeps from bodies and from itself");
    });
    crate::option_row::check(ui, "Self Collision", &mut next.self_collide)
        .on_hover_text("The cloth keeps Thickness apart from itself");
}

/// The one setting the Cloth tab changed this frame, as an edit.
fn cloth_change(old: &ClothSettings, new: &ClothSettings) -> Option<ClothEdit> {
    let edits = [
        (old.enabled != new.enabled).then_some(ClothEdit::Enabled(new.enabled)),
        (old.solver != new.solver).then_some(ClothEdit::Solver(new.solver)),
        (old.mass_per_area != new.mass_per_area)
            .then_some(ClothEdit::MassPerArea(new.mass_per_area)),
        (old.gravity_scale != new.gravity_scale)
            .then_some(ClothEdit::GravityScale(new.gravity_scale)),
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
    ];
    edits.into_iter().flatten().next()
}
