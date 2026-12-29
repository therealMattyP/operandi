//! The six axes of a Custom Dynamics Constraint in its Properties tab
//! (physics building block 2): one section per axis (Move X ... Turn Z)
//! with Mode, its limits, Drive and the motor's or spring's values.
//! Every row is a channel (`constraint<Axis><Field>`) and its edit is the
//! same `ConstraintEdit::Axis` that `operandi.physics.constraint.set
//! attr:<axis>.<field>` runs (UIC-225). Labels are provisional (PHYS-Q57).
use crate::physics_force_ui::RowLights;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_constraint_axes::{
    AXIS_COUNT, AXIS_LABELS, AxisDrive, AxisEdit, AxisMode, AxisSettings,
};
use operandi_core::physics_constraints::{ConstraintEdit, PhysicsConstraint};

const LOCKED: &str = "A locked axis doesn't move";
const NOT_LIMITED: &str = "Set Mode to Limited first";
const NOT_MOTOR: &str = "Set Drive to Motor first";
const NOT_SPRING: &str = "Set Drive to Spring first";
/// The channel name part of each axis (`constraint<Part><Field>`).
const CHANNEL_PARTS: [&str; AXIS_COUNT] = ["MoveX", "MoveY", "MoveZ", "TurnX", "TurnY", "TurnZ"];

/// One section per axis.
pub(crate) fn axes_sections(ui: &mut Ui, id: u64, next: &mut PhysicsConstraint, light: RowLights) {
    for (k, label) in AXIS_LABELS.iter().enumerate() {
        let title = format!("Axis: {label}");
        crate::form::rows::section(ui, &title, k != 3, |ui| {
            axis_rows(ui, id, k, &mut next.axes[k], light);
        });
    }
}

/// Mode, Lower, Upper, Drive, then the motor's and the spring's rows.
fn axis_rows(ui: &mut Ui, id: u64, k: usize, a: &mut AxisSettings, light: RowLights) {
    let new = AxisSettings::for_axis(k);
    let turn = k >= 3;
    let name = |field: &str| format!("constraint{}{field}", CHANNEL_PARTS[k]);
    let modes: Vec<(AxisMode, &str)> = AxisMode::ALL.iter().map(|m| (*m, m.label())).collect();
    light(&[&name("Mode")], a.mode != new.mode);
    crate::option_row::choice(ui, &format!("constraint-{id}-axis-{k}-mode"), "Mode", &mut a.mode, &modes)
        .response
        .on_hover_text("Free moves or turns freely; Locked holds it where it starts; Limited lets it go between Lower and Upper");
    ui.gated_ui((a.mode != AxisMode::Limited).then_some(NOT_LIMITED), |ui| {
        light(&[&name("Lower")], a.lower != new.lower);
        position(ui, "Lower", &mut a.lower, turn);
        light(&[&name("Upper")], a.upper != new.upper);
        position(ui, "Upper", &mut a.upper, turn);
    });
    ui.gated_ui((a.mode == AxisMode::Locked).then_some(LOCKED), |ui| {
        let drives: Vec<(AxisDrive, &str)> =
            AxisDrive::ALL.iter().map(|d| (*d, d.label())).collect();
        light(&[&name("Drive")], a.drive != new.drive);
        crate::option_row::choice(
            ui,
            &format!("constraint-{id}-axis-{k}-drive"),
            "Drive",
            &mut a.drive,
            &drives,
        )
        .response
        .on_hover_text("Motor drives the axis at a speed; Spring pulls it towards Target");
        ui.gated_ui((a.drive != AxisDrive::Motor).then_some(NOT_MOTOR), |ui| {
            light(&[&name("Velocity")], a.velocity != new.velocity);
            speed(ui, &mut a.velocity, turn);
            light(&[&name("MaxForce")], a.max_force != new.max_force);
            amount(
                ui,
                "Motor Strength",
                &mut a.max_force,
                if turn { " N·m" } else { " N" },
            );
        });
        ui.gated_ui((a.drive != AxisDrive::Spring).then_some(NOT_SPRING), |ui| {
            light(&[&name("Target")], a.target != new.target);
            position(ui, "Target", &mut a.target, turn);
            light(&[&name("Stiffness")], a.stiffness != new.stiffness);
            amount(
                ui,
                "Stiffness",
                &mut a.stiffness,
                if turn { " N·m/rad" } else { " N/m" },
            );
            light(&[&name("Damping")], a.damping != new.damping);
            amount(
                ui,
                "Damping",
                &mut a.damping,
                if turn { " N·m·s/rad" } else { " N·s/m" },
            );
        });
    });
}

/// A turn in degrees, or a move as a distance.
fn position(ui: &mut Ui, label: &str, value: &mut f64, turn: bool) {
    crate::option_row::field_row(ui, label, |ui| {
        if turn {
            let mut deg = value.to_degrees();
            let was = deg;
            ui.add(
                crate::numeric_tab::DragValue::new(&mut deg)
                    .speed(0.5)
                    .range(-36000.0..=36000.0)
                    .max_decimals(2)
                    .suffix("°"),
            );
            if deg != was {
                *value = deg.to_radians();
            }
        } else {
            ui.add(
                crate::numeric_tab::DragValue::new(value)
                    .speed(0.01)
                    .range(-1.0e4..=1.0e4)
                    .distance(),
            );
        }
    });
}

/// Motor Speed: °/s for a turn, m/s for a move.
fn speed(ui: &mut Ui, value: &mut f64, turn: bool) {
    crate::option_row::field_row(ui, "Motor Speed", |ui| {
        if turn {
            let mut deg = value.to_degrees();
            let was = deg;
            ui.add(
                crate::numeric_tab::DragValue::new(&mut deg)
                    .speed(1.0)
                    .max_decimals(2)
                    .suffix("°/s"),
            );
            if deg != was {
                *value = deg.to_radians();
            }
        } else {
            ui.add(
                crate::numeric_tab::DragValue::new(value)
                    .speed(0.01)
                    .max_decimals(3)
                    .suffix(" m/s"),
            );
        }
    });
}

/// A force-like amount, 0 or more.
fn amount(ui: &mut Ui, label: &str, value: &mut f64, unit: &'static str) {
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(10.0)
                .range(0.0..=1.0e9)
                .max_decimals(2)
                .suffix(unit),
        );
    });
}

/// The one axis setting the panel changed this frame, as an edit.
pub(crate) fn axes_change(
    old: &PhysicsConstraint,
    new: &PhysicsConstraint,
) -> Option<ConstraintEdit> {
    (0..AXIS_COUNT).find_map(|k| {
        let (o, n) = (&old.axes[k], &new.axes[k]);
        let edits = [
            (o.mode != n.mode).then_some(AxisEdit::Mode(n.mode)),
            (o.lower != n.lower).then_some(AxisEdit::Lower(n.lower)),
            (o.upper != n.upper).then_some(AxisEdit::Upper(n.upper)),
            (o.drive != n.drive).then_some(AxisEdit::Drive(n.drive)),
            (o.velocity != n.velocity).then_some(AxisEdit::Velocity(n.velocity)),
            (o.max_force != n.max_force).then_some(AxisEdit::MaxForce(n.max_force)),
            (o.target != n.target).then_some(AxisEdit::Target(n.target)),
            (o.stiffness != n.stiffness).then_some(AxisEdit::Stiffness(n.stiffness)),
            (o.damping != n.damping).then_some(AxisEdit::Damping(n.damping)),
        ];
        edits
            .into_iter()
            .flatten()
            .next()
            .map(|e| ConstraintEdit::Axis(k, e))
    })
}
